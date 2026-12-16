//! # M_EdgeBlur
//!
//! * **Edge-Aware Blur**: smooths flat areas and keeps edges sharp, with the **guided filter**
//!   (He, Sun and Tang, 2010) guided by the picture's own brightness `I`: in every window of
//!   radius *Radius* each channel is modelled as `a·I + b`, with
//!   `a = cov(I, p) / (var(I) + ε)` and `b = mean(p) − a·mean(I)`; the per-window `a` and `b`
//!   are averaged and applied. Where `var(I) ≫ ε` (an edge) `a ≈ 1` and the detail stays;
//!   where `var(I) ≪ ε` (flat) `a ≈ 0` and the pixel becomes the window mean. *Edge Keeping*
//!   sets `ε` (as a brightness difference: 10 % means steps below about 0.1 get smoothed).
//!   Every mean is a box mean from running sums, so the radius costs nothing extra. Good for
//!   skin, noise and compression mush (a beauty pass).
//! * **Edge Blur**: the opposite: only the edges are blurred (by *Radius*), found with a Sobel
//!   filter, to soften harsh outlines, aliasing and over-sharpened footage.
//! * **Deband**: a gentle edge-aware smoothing tuned to the tiny steps of banded gradients
//!   (skies, vignettes), followed by a ±½-level triangular dither (*Dither* %) so the bands
//!   don't come back when the result is saved at 8 bits.
//!
//! *Amount* blends with the original. Alpha is kept.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::LUMA_709;
use majestic_core::fill::{LSB_8, tpdf};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const MODES: &[&str] = &["Edge-Aware Blur", "Edge Blur", "Deband"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Filter", MODES, 0),
    slider("radius", "Radius", 8.0, 1.0, 200.0, 1.0, 40.0, 1),
    slider("keep", "Edge Keeping %", 10.0, 0.1, 100.0, 0.5, 40.0, 1),
    slider("dither", "Dither %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.edgeblur",
    name: "M_EdgeBlur",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Edge-aware blur (guided filter) for smoothing skin and noise, blur of the edges only, and debanding with dither.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Mean over the `(2r + 1)²` window centred on each value (edges repeated), separable running
/// sums.
pub fn box_mean<const N: usize>(v: &[[f32; N]], w: usize, h: usize, r: usize) -> Vec<[f32; N]> {
    let n = (2 * r + 1) as f64;
    let at = |src: &[[f32; N]], x: isize, y: isize| -> [f32; N] {
        let (x, y) = (x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize);
        src.get(y * w + x).copied().unwrap_or([0.0; N])
    };
    let ri = r as isize;
    let mut rows = vec![[0.0f32; N]; w * h];
    for y in 0..h as isize {
        let mut acc = [0.0f64; N];
        for x in -ri..=ri {
            let q = at(v, x, y);
            for c in 0..N {
                acc[c] += f64::from(q[c]);
            }
        }
        for x in 0..w as isize {
            if let Some(o) = rows.get_mut(y as usize * w + x as usize) {
                *o = acc.map(|a| (a / n) as f32);
            }
            let (add, sub) = (at(v, x + ri + 1, y), at(v, x - ri, y));
            for c in 0..N {
                acc[c] += f64::from(add[c]) - f64::from(sub[c]);
            }
        }
    }
    let mut out = vec![[0.0f32; N]; w * h];
    for x in 0..w as isize {
        let mut acc = [0.0f64; N];
        for y in -ri..=ri {
            let q = at(&rows, x, y);
            for c in 0..N {
                acc[c] += f64::from(q[c]);
            }
        }
        for y in 0..h as isize {
            if let Some(o) = out.get_mut(y as usize * w + x as usize) {
                *o = acc.map(|a| (a / n) as f32);
            }
            let (add, sub) = (at(&rows, x, y + ri + 1), at(&rows, x, y - ri));
            for c in 0..N {
                acc[c] += f64::from(add[c]) - f64::from(sub[c]);
            }
        }
    }
    out
}

/// The guided filter of straight colours `c` guided by their luma, radius `r`, `eps`.
pub fn guided(c: &[[f32; 3]], w: usize, h: usize, r: usize, eps: f32) -> Vec<[f32; 3]> {
    let lum = |p: &[f32; 3]| LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2];
    // I, I², p0..2, I·p0..2
    let stats: Vec<[f32; 8]> = c.iter().map(|p| {
        let i = lum(p);
        [i, i * i, p[0], p[1], p[2], i * p[0], i * p[1], i * p[2]]
    }).collect();
    let m = box_mean(&stats, w, h, r);
    let ab: Vec<[f32; 6]> = m.iter().map(|s| {
        let var = (s[1] - s[0] * s[0]).max(0.0);
        let mut o = [0.0f32; 6];
        for k in 0..3 {
            let cov = s[5 + k] - s[0] * s[2 + k];
            let a = cov / (var + eps);
            o[k] = a;
            o[3 + k] = s[2 + k] - a * s[0];
        }
        o
    }).collect();
    let mab = box_mean(&ab, w, h, r);
    c.iter().zip(&mab).map(|(p, q)| {
        let i = lum(p);
        [0, 1, 2].map(|k| q[k] * i + q[3 + k])
    }).collect()
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || amount <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let r = (fin(p.f("radius"), 8.0).clamp(1.0, 200.0) * s).round().max(1.0) as usize;
    let keep = (fin(p.f("keep"), 10.0).clamp(0.1, 100.0) / 100.0) as f32;
    let col: Vec<[f32; 3]> = frame.pixels.iter().map(|p| if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }).collect();
    let out: Vec<[f32; 3]> = match p.e("mode") {
        1 => {
            let lum: Vec<f32> = col.iter().map(|p| LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]).collect();
            let blurred = box_mean(&box_mean(&col, w, h, (r / 2).max(1)), w, h, (r / 2).max(1));
            let l = |x: isize, y: isize| lum.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
            (0..w * h).map(|i| {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                let gx = l(x + 1, y) - l(x - 1, y);
                let gy = l(x, y + 1) - l(x, y - 1);
                let edge = ((gx * gx + gy * gy).sqrt() / (keep + 0.02)).clamp(0.0, 1.0);
                let (a, b) = (col[i], blurred[i]);
                [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * edge)
            }).collect()
        }
        2 => {
            // Steps of a few 8-bit levels are smoothed; real edges are kept.
            let g = guided(&col, w, h, r, (keep * 0.1).powi(2));
            let d = (fin(p.f("dither"), 100.0).clamp(0.0, 400.0) / 100.0) as f32 * LSB_8;
            g.iter().enumerate().map(|(i, c)| {
                let n = tpdf((i % w) as u32, (i / w) as u32, 0x0deb) * d;
                c.map(|v| v + n)
            }).collect()
        }
        _ => guided(&col, w, h, r, keep * keep),
    };
    for ((px, o), c) in frame.pixels.iter_mut().zip(&out).zip(&col) {
        let a = px[3];
        for k in 0..3 {
            let v = c[k] + (o[k] - c[k]) * amount;
            px[k] = if v.is_finite() { v.max(0.0) * a } else { 0.0 };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
