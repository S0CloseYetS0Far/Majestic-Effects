//! # M_PixelSort
//!
//! The glitch-art pixel sort: along each row (or column), the runs of pixels whose brightness
//! lies between *Lower* and *Upper* are sorted by a key, so they melt into streaks of smooth
//! gradients while everything outside the range stays put.
//!
//! * **Direction**: rows left to right or right to left, columns top to bottom or bottom to
//!   top (where the sorted run ends with its largest key).
//! * **Sort By**: brightness (Rec. 709 luma), hue or saturation of the straight colour.
//! * **Max Length** cuts runs into pieces no longer than that (0 = no limit), for shorter,
//!   choppier streaks.
//!
//! The sort is stable, so equal keys keep their order and the result is repeatable.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const PARAMS: &[ParamDef] = &[
    popup("direction", "Direction", &["Left to Right", "Right to Left", "Top to Bottom", "Bottom to Top"], 0),
    popup("key", "Sort By", &["Brightness", "Hue", "Saturation"], 0),
    slider("lower", "Lower %", 25.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("upper", "Upper %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("maxLength", "Max Length (0 = any)", 0.0, 0.0, 10_000.0, 0.0, 1000.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.pixelsort",
    name: "M_PixelSort",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Glitch pixel sorting: runs of pixels within a brightness range sorted by brightness, hue or saturation, along rows or columns.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub use majestic_core::stylize::{brightness, key, sort_line};

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let (a, b) = ((fin(p.f("lower"), 25.0) / 100.0) as f32, (fin(p.f("upper"), 80.0) / 100.0) as f32);
    let (lo, hi) = (a.min(b), a.max(b));
    let which = p.e("key").min(2);
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let max_len = (fin(p.f("maxLength"), 0.0).max(0.0) * s).round() as usize;
    let dir = p.e("direction").min(3);
    let orig: Vec<Px> = majestic_core::par::to_vec(frame.pixels);
    if dir < 2 {
        majestic_core::par::rows(frame.pixels, w, |_, band| {
            for row in band.chunks_exact_mut(w) {
                sort_line(row, lo, hi, which, max_len, dir == 1);
            }
        });
    } else {
        // Columns as rows of a transposed copy, sorted at once, then transposed back.
        let mut cols = vec![[0.0f32; 4]; w * h];
        majestic_core::par::rows(&mut cols, h, |x0, band| {
            for (i, col) in band.chunks_exact_mut(h).enumerate() {
                for (y, c) in col.iter_mut().enumerate() {
                    *c = orig[y * w + x0 + i];
                }
                sort_line(col, lo, hi, which, max_len, dir == 3);
            }
        });
        majestic_core::par::each(frame.pixels, |i, px| *px = cols[(i % w) * h + i / w]);
    }
    if mix < 1.0 {
        majestic_core::par::each(frame.pixels, |i, px| {
            for c in 0..4 {
                px[c] = orig[i][c] + (px[c] - orig[i][c]) * mix;
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
