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
use majestic_core::blur::{extended_box, gaussian, gaussian_edges};
use majestic_core::color::LUMA_709;
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, join, popup, slider};
use majestic_core::sample::Edge;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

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
];
/// The shared picture controls but *Offset Darks*, which the table above already has: it acts on
/// the soft layer in Soft Focus and on the result in the other modes.
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + 3 }>(&[OWN, &[FILTER[0], FILTER[2], FILTER[3]]]);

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

/// Where in `0..n` position `i − margin` of the padded line reads: the edge pixel, or mirrored.
fn source_of(i: usize, margin: usize, n: usize, mirror: bool) -> usize {
    let v = i as i64 - margin as i64;
    let n = n as i64;
    if !mirror {
        return v.clamp(0, n - 1) as usize;
    }
    let u = v.rem_euclid(2 * n);
    (if u >= n { 2 * n - 1 - u } else { u }) as usize
}

/// One extended box of `variance` over every line (`len` long) of `lines`, transparent past the
/// ends.
fn box_lines(lines: &mut [Px], len: usize, variance: f64) {
    let (r, alpha) = extended_box(variance);
    if len == 0 || (r == 0 && alpha <= 0.0) {
        return;
    }
    let norm = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * alpha);
    let r = r.min(len) as i64;
    let mut from = vec![[0.0f32; 4]; len];
    for row in lines.chunks_exact_mut(len) {
        from.copy_from_slice(row);
        let at = |i: i64| usize::try_from(i).ok().and_then(|i| from.get(i)).copied().unwrap_or([0.0; 4]);
        let mut sum = [0.0f64; 4];
        for i in 0..=r {
            let q = at(i);
            for c in 0..4 {
                sum[c] += f64::from(q[c]);
            }
        }
        for (i, o) in row.iter_mut().enumerate() {
            let i = i as i64;
            let (before, after, leaving) = (at(i - r - 1), at(i + r + 1), at(i - r));
            for c in 0..4 {
                o[c] = ((sum[c] + alpha * f64::from(before[c] + after[c])) * norm) as f32;
                sum[c] += f64::from(after[c]) - f64::from(leaving[c]);
            }
        }
    }
}

/// `src` softened by `sx` / `sy` (σ, buffer px) with filter `kind` (0 Gaussian, 1 Triangle,
/// 2 Box) and edges `edge` (0 transparent, 1 repeated, 2 mirrored).
fn soften(src: &Image, sx: f64, sy: f64, edge: usize, kind: usize) -> Image {
    if kind == 0 && edge < 2 {
        return gaussian_edges(src, sx, sy, if edge == 1 { Edge::Repeat } else { Edge::Transparent });
    }
    let (w, h) = (src.width, src.height);
    // Boxes end where their widest tap does: under 3σ for one, two or three passes.
    let reach = |s: f64| if edge > 0 && s > 0.0 { ((3.0 * s).ceil() as usize).min(4096) } else { 0 };
    let (mx, my) = (reach(sx), reach(sy));
    let (pw, ph) = (w + 2 * mx, h + 2 * my);
    let mut big = Image::new(pw, ph);
    par::rows(&mut big.data, pw, |y0, band| {
        for (j, row) in band.chunks_exact_mut(pw).enumerate() {
            let y = source_of(y0 + j, my, h, edge == 2);
            let Some(line) = src.data.get(y * w..y * w + w) else { continue };
            for (x, o) in row.iter_mut().enumerate() {
                if let Some(v) = line.get(source_of(x, mx, w, edge == 2)) {
                    *o = *v;
                }
            }
        }
    });
    if kind == 0 {
        gaussian(&mut big, sx, sy);
    } else {
        let passes = if kind == 1 { 2 } else { 1 };
        let (vx, vy) = (sx * sx / passes as f64, sy * sy / passes as f64);
        for _ in 0..passes {
            par::rows(&mut big.data, pw, |_, band| box_lines(band, pw, vx));
            par::columns(&mut big.data, pw, |lines| box_lines(lines, ph, vy));
        }
    }
    let mut out = Image::new(w, h);
    for (y, row) in out.data.chunks_exact_mut(w).enumerate() {
        let at = (y + my) * pw + mx;
        if let Some(line) = big.data.get(at..at + w) {
            row.copy_from_slice(line);
        }
    }
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("mode") != 3 {
        return majestic_core::finish::filter(frame, p, time, draw);
    }
    let flat = p.flat_with("offsetDarks", 0.0);
    majestic_core::finish::filter(frame, &p.with_flat(&flat), time, |f, _, t| draw(f, p, t))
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
            if sz.iter().all(|v| *v <= 0.0) || (wx <= 0.0 && wy <= 0.0) {
                return Ok(());
            }
            let mut out = Image { width: w, height: h, data: par::to_vec(&src.data) };
            let widest = sz.iter().copied().fold(0.0, f64::max);
            for (c, &sg) in sz.iter().enumerate() {
                if sg > 0.0 {
                    let b = soft(&src, sg, sg);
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
            let (sg, sl) = (sigma(p.f("size"), s), sigma(p.f("lumaSize"), s));
            if (sg <= 0.0 && sl <= 0.0) || (wx <= 0.0 && wy <= 0.0) {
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
