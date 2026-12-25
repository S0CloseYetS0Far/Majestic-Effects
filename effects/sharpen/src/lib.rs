//! # M_Sharpen
//!
//! * **Unsharp Mask**: the darkroom and print-shop sharpener. The picture minus a blurred copy
//!   (σ = *Radius* / 2) is the fine detail; *Amount* of it is added back:
//!   `out = in + Amount · (in − blur(in))`. *Threshold* leaves differences in brightness smaller
//!   than it alone (with a soft knee), so flat areas and grain aren't sharpened.
//! * **Median**: each pixel becomes the pixel of median brightness in its 3 × 3 neighbourhood
//!   (5 × 5: a median of 5 along the row, then of 5 down the column, the usual fast separable
//!   approximation) (a "luma-guided" median: the whole pixel of the middle brightness is taken,
//!   so colours stay real colours). It removes specks, dust and salt-and-pepper noise while
//!   keeping edges sharp, unlike a blur.
//! * **Band Pass**: the difference of two blurs (σ = *Fine* / 2 and *Coarse* / 2) keeps only
//!   the detail between those two sizes, shown as relief on mid grey (`½ + Gain · band`): for
//!   texture, frequency separation and pattern finding.
//!
//! Edges repeat past the frame; alpha is kept (except where Median moves pixels). *Mix* blends.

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
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const MODES: &[&str] = &["Unsharp Mask", "Median", "Band Pass"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Filter", MODES, 0),
    slider("amount", "Amount %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("radius", "Radius", 2.0, 0.1, 500.0, 0.2, 20.0, 1),
    slider("threshold", "Threshold %", 0.0, 0.0, 100.0, 0.0, 20.0, 1),
    popup("window", "Median Size", &["3 x 3", "5 x 5"], 0),
    slider("fine", "Band: Fine", 2.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("coarse", "Band: Coarse", 20.0, 0.1, 2000.0, 1.0, 200.0, 1),
    slider("gain", "Band: Gain %", 400.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.sharpen",
    name: "M_Sharpen",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Unsharp-mask sharpening with threshold, a luma-guided median that removes specks, and a band-pass detail filter.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(p: &Px) -> f32 {
    LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]
}

/// The pixel of median brightness among (`x`, `y`)'s neighbours within `r` (edges repeated),
/// with `lum` the picture's brightness, worked out once.
pub fn median_at(img: &Image, lum: &[f32], x: usize, y: usize, r: usize) -> Px {
    let (w, h) = (img.width, img.height);
    let mut win: [(f32, u32); 25] = [(0.0, 0); 25];
    let mut n = 0;
    for dy in 0..=2 * r {
        let yy = (y + dy).saturating_sub(r).min(h - 1);
        for dx in 0..=2 * r {
            let xx = (x + dx).saturating_sub(r).min(w - 1);
            let i = yy * w + xx;
            if let (Some(l), Some(slot)) = (lum.get(i), win.get_mut(n)) {
                *slot = (*l, i as u32);
                n += 1;
            }
        }
    }
    if n == 0 {
        return [0.0; 4];
    }
    // Linear-time selection of the middle element.
    let used = &mut win[..n];
    let (_, mid, _) = used.select_nth_unstable_by(n / 2, |a, b| a.0.total_cmp(&b.0));
    img.data.get(mid.1 as usize).copied().unwrap_or([0.0; 4])
}

/// Each pixel replaced by the pixel of median brightness among the 5 around it along the row
/// (`along_rows`) or the column (edges repeated).
pub fn separable_median(img: &Image, lum: &[f32], along_rows: bool) -> Image {
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(w, h);
    majestic_core::par::rows(&mut out.data, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let mut win = [(0.0f32, 0usize); 5];
            for (k, slot) in win.iter_mut().enumerate() {
                let j = if along_rows {
                    y * w + (x + k).saturating_sub(2).min(w - 1)
                } else {
                    (y + k).saturating_sub(2).min(h - 1) * w + x
                };
                *slot = (lum.get(j).copied().unwrap_or(0.0), j);
            }
            // Sort 5 by insertion (10 comparisons at most).
            for a in 1..5 {
                let mut b = a;
                while b > 0 && win[b - 1].0 > win[b].0 {
                    win.swap(b - 1, b);
                    b -= 1;
                }
            }
            *o = img.data.get(win[2].1).copied().unwrap_or([0.0; 4]);
        }
    });
    out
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
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let src = Image::from_pixels(w, h, frame.pixels);
    let mode = p.e("mode");
    match mode {
        1 => {
            let lum: Vec<f32> = par::map(w * h, |i| luma(&src.data[i]));
            if p.e("window") == 1 {
                // 5 × 5 as a separable median: 5 along the row, then 5 down the column (a
                // well-known close approximation, at a fraction of the cost).
                let rows = separable_median(&src, &lum, true);
                let rl: Vec<f32> = par::map(w * h, |i| luma(&rows.data[i]));
                let both = separable_median(&rows, &rl, false);
                par::each(frame.pixels, |i, px| {
                    for c in 0..4 {
                        px[c] += (both.data[i][c] - px[c]) * mix;
                    }
                });
                return Ok(());
            }
            par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let m = median_at(&src, &lum, i % w, y0 + i / w, 1);
                    for c in 0..4 {
                        px[c] += (m[c] - px[c]) * mix;
                    }
                }
            });
        }
        2 => {
            let fine = fin(p.f("fine"), 2.0).max(0.0) * s / 2.0;
            let coarse = fin(p.f("coarse"), 20.0).max(0.1) * s / 2.0;
            let gain = (fin(p.f("gain"), 400.0).max(0.0) / 100.0) as f32;
            let a = if fine > 0.0 { gaussian_edges(&src, fine, fine, Edge::Repeat) } else { src.clone() };
            let b = gaussian_edges(&src, coarse, coarse, Edge::Repeat);
            par::each(frame.pixels, |i, px| {
                let band = luma(&a.data[i]) - luma(&b.data[i]);
                let v = (0.5 + band * gain).clamp(0.0, 1.0) * px[3];
                for q in px.iter_mut().take(3) {
                    *q += (v - *q) * mix;
                }
            });
        }
        _ => {
            let amount = (fin(p.f("amount"), 100.0).max(0.0) / 100.0) as f32;
            let sigma = fin(p.f("radius"), 2.0).max(0.1) * s / 2.0;
            if amount <= 0.0 {
                return Ok(());
            }
            let thr = (fin(p.f("threshold"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
            let b = gaussian_edges(&src, sigma, sigma, Edge::Repeat);
            par::each(frame.pixels, |i, px| {
                let q = &b.data[i];
                let d = luma(px) - luma(q);
                // Soft threshold: full strength from twice the threshold up.
                let k = if thr > 0.0 { ((d.abs() - thr) / thr).clamp(0.0, 1.0) } else { 1.0 };
                for c in 0..3 {
                    let sharp = (px[c] + amount * k * (px[c] - q[c])).max(0.0);
                    let v = px[c] + (sharp - px[c]) * mix;
                    px[c] = if v.is_finite() { v } else { 0.0 };
                }
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
