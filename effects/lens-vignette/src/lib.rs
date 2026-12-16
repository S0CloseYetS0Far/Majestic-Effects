//! # M_LensVignette
//!
//! A vignette: the picture darkens (or fades to a colour, or brightens) towards its edges, as
//! with a real lens, which lets less light reach the corners of the frame.
//!
//! ## How it works
//!
//! 1. **Distance from the centre.** Each pixel's offset from *Center* is measured on an
//!    ellipse scaled so that the frame's corners are at distance 1:
//!
//!    ```text
//!    e = sqrt((dx / sx)² + (dy / sy)²)
//!    ```
//!
//!    With *Roundness* 0 the ellipse has the frame's proportions (`sx = √2 · W/2`,
//!    `sy = √2 · H/2`, so the edge midpoints are all at the same distance); with 100 % it is a
//!    circle (`sx = sy` = half the frame's diagonal). Roundness blends the two.
//! 2. **Falloff.** How strongly the pixel is vignetted, `v` from 0 (untouched) to 1:
//!    * **Smooth**: `v = smoothstep(Size − Feather/2, Size + Feather/2, e)`, the standard
//!      `3t² − 2t³` ease between the two radii, so *Size* is where the vignette is half
//!      strength and *Feather* how wide the transition is.
//!    * **Natural Lens**: the "cosine-fourth law" of optics. Light reaching the sensor at an
//!      angle θ off the lens axis is dimmed by `cos⁴ θ` (the light spreads over a larger,
//!      tilted area that is also farther away). With `tan θ = k·e`, `cos⁴ θ = 1 / (1 + k²e²)²`,
//!      and `k` is chosen so that it is ½ at *Size*: `k = sqrt(√2 − 1) / Size`. This falloff
//!      has no hard edge and starts gently right from the centre, like real lenses.
//! 3. **Apply.** With a positive *Amount* `a`, the straight colour moves towards *Color* by
//!    `a·v`: `c' = c + (Color − c)·a·v`. With black (the default) that is the same as dimming
//!    the light by `1 − a·v`, as a lens does. A negative Amount brightens the edges instead,
//!    `c' = c·(1 + |a|·v)` (an exposure lift that keeps over-range values in 32 bpc). Alpha
//!    is unchanged, so transparent areas stay transparent.
//!
//! ## Bounds
//!
//! The vignette only changes existing pixels. Apply it to footage, or to an **adjustment
//! layer** above everything to vignette the whole composition.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::unpremultiply;
use majestic_core::fast;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider,
};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount", 50.0, -100.0, 100.0, -100.0, 100.0, 1),
    // Percent of the centre-to-corner distance.
    slider("size", "Size", 75.0, 1.0, 300.0, 10.0, 150.0, 1),
    slider("feather", "Feather", 60.0, 0.0, 300.0, 0.0, 150.0, 1),
    slider("roundness", "Roundness", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    point("center", "Center", [0.5, 0.5]),
    popup("falloff", "Falloff", &["Smooth", "Natural Lens"], 0),
    color("color", "Color", [0.0, 0.0, 0.0, 1.0]),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lensvignette",
    name: "M_LensVignette",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Lens-style vignette: darken, tint or brighten towards the edges, with size, feather, roundness and a natural cos⁴ falloff.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The ellipse half-axes `(sx, sy)` for a `w × h` frame and Roundness 0–1 (see the module
/// docs).
pub fn axes(w: f64, h: f64, roundness: f64) -> (f64, f64) {
    let r = roundness.clamp(0.0, 1.0);
    let half_diag = 0.5 * (w * w + h * h).sqrt();
    let s2 = std::f64::consts::SQRT_2;
    let sx = s2 * w / 2.0 + (half_diag - s2 * w / 2.0) * r;
    let sy = s2 * h / 2.0 + (half_diag - s2 * h / 2.0) * r;
    (sx.max(1e-9), sy.max(1e-9))
}

/// The falloff curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Falloff {
    /// Smoothstep from `lo` to `hi`.
    Smooth { lo: f32, hi: f32 },
    /// `1 − 1 / (1 + k²e²)²`; holds `k²`.
    Natural { k2: f32 },
}

impl Falloff {
    pub fn new(natural: bool, size: f64, feather: f64) -> Falloff {
        let size = size.max(1e-3);
        if natural {
            // cos⁴θ = 1/(1 + t²)² = ½ at t² = √2 − 1.
            let k = (std::f64::consts::SQRT_2 - 1.0).sqrt() / size;
            Falloff::Natural { k2: (k * k) as f32 }
        } else {
            let half = (feather.max(0.0) / 2.0).max(1e-4);
            Falloff::Smooth {
                lo: (size - half) as f32,
                hi: (size + half) as f32,
            }
        }
    }

    /// How strongly a pixel at ellipse distance `e` is vignetted, 0–1.
    #[inline(always)]
    pub fn at(self, e: f32) -> f32 {
        match self {
            Falloff::Smooth { lo, hi } => {
                let t = fast::clamp((e - lo) / (hi - lo), 0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            }
            Falloff::Natural { k2 } => {
                let q = 1.0 + k2 * e * e;
                1.0 - 1.0 / (q * q)
            }
        }
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("amount") / 100.0) as f32;
    if amount == 0.0 || w == 0 || h == 0 {
        return Ok(());
    }
    let (wf, hf) = (w as f64, h as f64);
    let c = p.point("center", [wf, hf]);
    if !(c[0].is_finite() && c[1].is_finite()) {
        return Ok(());
    }
    let (sx, sy) = axes(wf, hf, p.f("roundness") / 100.0);
    let curve = Falloff::new(
        p.e("falloff") == 1,
        p.f("size") / 100.0,
        p.f("feather") / 100.0,
    );
    let tint = p.color("color");
    let (inv_x, inv_y) = ((1.0 / sx) as f32, (1.0 / sy) as f32);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let ny = ((y as f64 + 0.5 - c[1]) as f32) * inv_y;
            let ny2 = ny * ny;
            for (x, o) in row.iter_mut().enumerate() {
                let a = o[3];
                if a <= 0.0 {
                    continue;
                }
                let nx = ((x as f64 + 0.5 - c[0]) as f32) * inv_x;
                let v = curve.at((nx * nx + ny2).sqrt());
                let s = unpremultiply(*o);
                let out = if amount > 0.0 {
                    let t = amount * v;
                    [
                        s[0] + (tint[0] - s[0]) * t,
                        s[1] + (tint[1] - s[1]) * t,
                        s[2] + (tint[2] - s[2]) * t,
                    ]
                } else {
                    let g = 1.0 - amount * v;
                    [s[0] * g, s[1] * g, s[2] * g]
                };
                *o = [out[0] * a, out[1] * a, out[2] * a, a];
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
