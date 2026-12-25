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
//! In Channels each colour can also be moved on its own (*Shift Red X* …) and have its darks
//! lifted or lowered (*Offset Red* …, *Offset Alpha*).
//!
//! *Width X* and *Width Y* scale the blur across and up and down (every mode). *Filter* picks
//! the shape of the softening: Gaussian, Triangle or Box (same spread, harder-edged). In Chroma
//! Only, *Luma Size* also softens the brightness, by its own amount.
//!
//! *Edges* picks what lies outside the frame: transparent, the edge pixels repeated (so a
//! full-frame picture keeps its borders) or the picture mirrored. *Mix* blends with the original.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::blur::{PASSES, Past, boxes};
use majestic_core::color::LUMA_709;
use majestic_core::par;
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, join, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Blur", "Channels", "Chroma Only", "Soft Focus"];

const OWN: &[ParamDef] = &[
    popup("mode", "Blur", MODES, 0),
    slider("size", "Size", 10.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("aspect", "Aspect", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("red", "Red Size", 10.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("green", "Green Size", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("blue", "Blue Size", 20.0, 0.0, 2000.0, 0.0, 100.0, 1),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Reflect"], 1),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Soft Focus (1.19.0).
    slider("softAmount", "Soft Amount %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softBright", "Soft Brightness %", 110.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("offsetDarks", "Offset Darks %", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
    slider("widthX", "Width X %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("widthY", "Width Y %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    popup("filter", "Filter", &["Gaussian", "Triangle", "Box"], 0),
    slider("lumaSize", "Luma Size", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    // Channels: 0 = alpha follows the widest colour.
    slider("alphaSize", "Alpha Size (0 = widest)", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("scaleRed", "Scale Red %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("scaleGreen", "Scale Green %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("scaleBlue", "Scale Blue %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("scaleAlpha", "Scale Alpha %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    // Chroma Only.
    slider("scaleChroma", "Scale Color %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("scaleLuma", "Scale Brightness %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    popup("output", "Output", &["Colour", "Black And White"], 0),
];
const MORE: &[ParamDef] = &[
    // Added in 1.24. Channels: each colour moved on its own (layer px) and its darks lifted.
    slider("shiftRedX", "Shift Red X", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("shiftRedY", "Shift Red Y", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("shiftGreenX", "Shift Green X", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("shiftGreenY", "Shift Green Y", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("shiftBlueX", "Shift Blue X", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("shiftBlueY", "Shift Blue Y", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("offsetRed", "Offset Red %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("offsetGreen", "Offset Green %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("offsetBlue", "Offset Blue %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("offsetAlpha", "Offset Alpha %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
];
/// The shared picture controls but *Offset Darks*, which the table above already has: it acts on
/// the soft layer in Soft Focus and on the result in the other modes.
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + 3 + MORE.len() }>(&[OWN, &[FILTER[0], FILTER[2], FILTER[3]], MORE]);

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

/// `src` softened by `sx` / `sy` (σ, buffer px) with filter `kind` (0 Gaussian, 1 Triangle,
/// 2 Box) and edges `edge` (0 transparent, 1 repeated, 2 mirrored).
fn soften(src: &Image, sx: f64, sy: f64, edge: usize, kind: usize) -> Image {
    let mut out = Image { width: src.width, height: src.height, data: par::to_vec(&src.data) };
    boxes(&mut out, sx, sy, [Past::Nothing, Past::Edge, Past::Mirror][edge.min(2)], [PASSES, 2, 1][kind.min(2)]);
    out
}

/// `img` with red, green and blue each read from `by[c]` pixels back; alpha covers all four places.
fn shifted(img: &Image, by: [[f32; 2]; 3], edge: usize) -> Image {
    let (w, h) = (img.width, img.height);
    let src = Padded::new(img, if edge == 0 { Edge::Transparent } else { Edge::Repeat });
    let wrap = if edge == 2 { Wrap::Reflect } else { Wrap::No };
    let mut out = Image { width: w, height: h, data: par::to_vec(&img.data) };
    par::tiles(&mut out.data, w, |x, y, o| {
        for (c, d) in by.iter().enumerate() {
            if *d != [0.0; 2] {
                let q = src.at(wrap.fold(x as f32 + 0.5 - d[0], w as f32), wrap.fold(y as f32 + 0.5 - d[1], h as f32));
                o[c] = q[c];
                o[3] = o[3].max(q[3]);
            }
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    styled(frame, p, time)?;
    if p.e("output") == 1 {
        par::each(frame.pixels, |_, px| {
            let l = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
            *px = [l, l, l, px[3]];
        });
    }
    Ok(())
}

fn styled(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("mode") != 3 {
        return majestic_core::finish::filter(frame, p, time, draw);
    }
    let flat = p.flat_with("offsetDarks", 0.0);
    majestic_core::finish::filter(frame, &p.with_flat(&flat), time, |f, _, t| draw(f, p, t))
}

/// A *Scale* control as a factor.
fn scale(p: &Params, id: &str) -> f32 {
    let v = p.f(id);
    (if v.is_finite() { v.clamp(0.0, 800.0) } else { 100.0 } / 100.0) as f32
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let (edge, kind) = (p.e("edges"), p.e("filter"));
    let wide = |id: &str| {
        let v = p.f(id);
        (if v.is_finite() { v } else { 100.0 }).clamp(0.0, 1000.0) / 100.0
    };
    let (wx, wy) = (wide("widthX"), wide("widthY"));
    let soft = |img: &Image, sx: f64, sy: f64| soften(img, sx * wx, sy * wy, edge, kind);
    let src = Image::from_pixels(w, h, frame.pixels);
    let out: Image = match p.e("mode") {
        1 => {
            let sz = [sigma(p.f("red"), s), sigma(p.f("green"), s), sigma(p.f("blue"), s)];
            let alpha = sigma(p.f("alphaSize"), s);
            let gain = ["scaleRed", "scaleGreen", "scaleBlue", "scaleAlpha"].map(|id| scale(p, id));
            let px = |id: &str| {
                let v = (p.f(id) * s) as f32;
                if v.is_finite() { v.clamp(-1e5, 1e5) } else { 0.0 }
            };
            let by = [["shiftRedX", "shiftRedY"], ["shiftGreenX", "shiftGreenY"], ["shiftBlueX", "shiftBlueY"]].map(|c| c.map(px));
            let lift = ["offsetRed", "offsetGreen", "offsetBlue", "offsetAlpha"].map(|id| {
                let v = p.f(id);
                (if v.is_finite() { v.clamp(-800.0, 200.0) / 100.0 } else { 0.0 }) as f32
            });
            let moved = by != [[0.0; 2]; 3];
            if !moved && lift == [0.0; 4] && gain == [1.0; 4] && alpha <= 0.0 && (sz.iter().all(|v| *v <= 0.0) || (wx <= 0.0 && wy <= 0.0)) {
                return Ok(());
            }
            let mut out = Image { width: w, height: h, data: par::to_vec(&src.data) };
            let widest = sz.iter().copied().fold(0.0, f64::max);
            for (c, &sg) in sz.iter().enumerate() {
                if sg > 0.0 {
                    let b = soft(&src, sg, sg);
                    par::each(&mut out.data, |i, o| {
                        o[c] = b.data[i][c];
                        if sg == widest && alpha <= 0.0 {
                            o[3] = b.data[i][3];
                        }
                    });
                }
            }
            if alpha > 0.0 {
                let b = soft(&src, alpha, alpha);
                par::each(&mut out.data, |i, o| o[3] = b.data[i][3]);
            }
            if moved {
                out = shifted(&out, by, edge);
            }
            if gain != [1.0; 4] {
                par::each(&mut out.data, |_, o| {
                    for c in 0..4 {
                        o[c] *= gain[c];
                    }
                    o[3] = o[3].min(1.0);
                });
            }
            // Darks move, white stays.
            if lift != [0.0; 4] {
                par::each(&mut out.data, |_, o| {
                    let a = (o[3] + lift[3] * (1.0 - o[3]).max(0.0)).clamp(0.0, 1.0);
                    for c in 0..3 {
                        o[c] = (o[c] + lift[c] * (a - o[c]).max(0.0)).max(0.0);
                    }
                    o[3] = a;
                });
            }
            out
        }
        2 => {
            let (sg, sl) = (sigma(p.f("size"), s), sigma(p.f("lumaSize"), s));
            let (chroma, luma) = (scale(p, "scaleChroma"), scale(p, "scaleLuma"));
            if chroma == 1.0 && luma == 1.0 && ((sg <= 0.0 && sl <= 0.0) || (wx <= 0.0 && wy <= 0.0)) {
                return Ok(());
            }
            // Colour difference (RGB − Y), blurred; Y stays.
            let mut diff = Image { width: w, height: h, data: par::to_vec(&src.data) };
            par::each(&mut diff.data, |_, px| {
                let y = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
                *px = [px[0] - y, px[1] - y, px[2] - y, px[3]];
            });
            let b = soft(&diff, sg, sg);
            // The brightness, softened by its own amount when asked.
            let light = (sl > 0.0).then(|| {
                let mut y = Image { width: w, height: h, data: par::to_vec(&src.data) };
                par::each(&mut y.data, |_, px| {
                    let l = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
                    *px = [l, l, l, px[3]];
                });
                soft(&y, sl, sl)
            });
            let mut out = Image { width: w, height: h, data: par::to_vec(&src.data) };
            par::each(&mut out.data, |i, o| {
                let q = &b.data[i];
                let y = LUMA_709[0] * o[0] + LUMA_709[1] * o[1] + LUMA_709[2] * o[2];
                // The blurred difference is per the blurred coverage: rescale it to this pixel's.
                let k = if q[3] > 1e-6 { o[3] / q[3] } else { 0.0 };
                let y = match light.as_ref().and_then(|l| l.data.get(i)) {
                    Some(l) if l[3] > 1e-6 => l[0] * o[3] / l[3],
                    _ => y,
                };
                for c in 0..3 {
                    o[c] = (y * luma + q[c] * k * chroma).max(0.0);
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
            let mut b = soft(&src, sg * (1.0 - a.max(0.0)), sg * (1.0 + a.min(0.0)));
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
