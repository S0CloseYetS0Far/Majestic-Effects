//! # M_Blur
//!
//! Gaussian blurs (three extended-box passes per axis, see `majestic_core::blur`):
//!
//! * **Blur**: the whole picture by *Size*, stretched by *Aspect* (−100 % only across,
//!   +100 % only up and down).
//! * **Channels**: red, green and blue each by its own size (alpha by the largest), for colour
//!   fringes and soft separations.
//! * **Chroma Only**: the colour is blurred and the brightness kept sharp. Each premultiplied
//!   pixel is split into its Rec. 709 luma `Y` and the colour difference `RGB − Y`; only the
//!   difference is blurred, then `Y` is added back: the way video codecs and analogue video smear
//!   colour while detail stays crisp.
//! * **Soft Focus**: the picture blurred by *Size* (and *Aspect*), brightened by *Soft
//!   Brightness*, lifted by *Offset Darks*, and mixed into the sharp picture by *Soft Amount*:
//!   the dreamy halo of a soft-focus lens or a diffusion filter with the detail still there.
//!
//! *Edges* picks what lies outside the frame: transparent, or the edge pixels repeated (so a
//! full-frame picture keeps its borders). *Mix* blends with the original.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::blur::gaussian_edges;
use majestic_core::color::LUMA_709;
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::sample::Edge;
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Blur", "Channels", "Chroma Only", "Soft Focus"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Blur", MODES, 0),
    slider("size", "Size", 10.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("aspect", "Aspect", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("red", "Red Size", 10.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("green", "Green Size", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("blue", "Blue Size", 20.0, 0.0, 2000.0, 0.0, 100.0, 1),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 1),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Soft Focus (1.19.0).
    slider("softAmount", "Soft Amount %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softBright", "Soft Brightness %", 110.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("offsetDarks", "Offset Darks %", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.blur",
    name: "M_Blur",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Gaussian blur with aspect, per-channel blur (red, green, blue sizes) or a colour-only blur that keeps the detail sharp.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Size (layer px) to Gaussian σ (buffer px): σ = Size / 2, so Size reads as the blur's radius.
pub fn sigma(size: f64, scale: f64) -> f64 {
    if size.is_finite() && size > 0.0 { size * scale / 2.0 } else { 0.0 }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let edge = if p.e("edges") == 1 { Edge::Repeat } else { Edge::Transparent };
    let src = Image::from_pixels(w, h, frame.pixels);
    let out: Image = match p.e("mode") {
        1 => {
            let sz = [sigma(p.f("red"), s), sigma(p.f("green"), s), sigma(p.f("blue"), s)];
            if sz.iter().all(|v| *v <= 0.0) {
                return Ok(());
            }
            let mut out = Image { width: w, height: h, data: par::to_vec(&src.data) };
            let widest = sz.iter().copied().fold(0.0, f64::max);
            for (c, &sg) in sz.iter().enumerate() {
                if sg > 0.0 {
                    let b = gaussian_edges(&src, sg, sg, edge);
                    par::each(&mut out.data, |i, o| {
                        o[c] = b.data[i][c];
                        if sg == widest {
                            o[3] = b.data[i][3];
                        }
                    });
                }
            }
            out
        }
        2 => {
            let sg = sigma(p.f("size"), s);
            if sg <= 0.0 {
                return Ok(());
            }
            // Colour difference (RGB − Y), blurred; Y stays.
            let mut diff = Image { width: w, height: h, data: par::to_vec(&src.data) };
            par::each(&mut diff.data, |_, px| {
                let y = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
                *px = [px[0] - y, px[1] - y, px[2] - y, px[3]];
            });
            let b = gaussian_edges(&diff, sg, sg, edge);
            let mut out = Image { width: w, height: h, data: par::to_vec(&src.data) };
            par::each(&mut out.data, |i, o| {
                let q = &b.data[i];
                let y = LUMA_709[0] * o[0] + LUMA_709[1] * o[1] + LUMA_709[2] * o[2];
                // The blurred difference is per the blurred coverage: rescale it to this pixel's.
                let k = if q[3] > 1e-6 { o[3] / q[3] } else { 0.0 };
                for c in 0..3 {
                    o[c] = (y + q[c] * k).max(0.0);
                }
            });
            out
        }
        mode => {
            let sg = sigma(p.f("size"), s);
            if sg <= 0.0 {
                return Ok(());
            }
            let a = (p.f("aspect") / 100.0).clamp(-1.0, 1.0);
            let a = if a.is_finite() { a } else { 0.0 };
            let mut b = gaussian_edges(&src, sg * (1.0 - a.max(0.0)), sg * (1.0 + a.min(0.0)), edge);
            if mode == 3 {
                let pc = |id: &str, fb: f64| {
                    let v = p.f(id);
                    (if v.is_finite() { v } else { fb } / 100.0) as f32
                };
                let (amt, br, off) = (pc("softAmount", 50.0).clamp(0.0, 1.0), pc("softBright", 110.0).clamp(0.0, 4.0), pc("offsetDarks", 0.0).clamp(-1.0, 1.0));
                par::each(&mut b.data, |i, o| {
                    let q = &src.data[i];
                    for c in 0..3 {
                        let soft = (o[c] * br + off * o[3]).max(0.0);
                        o[c] = q[c] + (soft - q[c]) * amt;
                    }
                    o[3] = q[3] + (o[3] - q[3]) * amt;
                });
            }
            b
        }
    };
    par::each(frame.pixels, |i, o| {
        let q = &out.data[i];
        for c in 0..4 {
            let v = o[c] + (q[c] - o[c]) * mix;
            o[c] = if v.is_finite() { v } else { 0.0 };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
