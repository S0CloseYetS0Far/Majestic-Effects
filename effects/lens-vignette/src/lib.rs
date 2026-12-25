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
//! ## Shape and other uses
//!
//! *Width* and *Height* stretch the ellipse, *Rotate* turns it and *Squareness* bends it towards
//! a rectangle. *Edge Blur* softens the picture where the vignette falls, *Source Brightness*
//! scales the picture first, and *Combine* lays the vignette's colour over it in other ways or
//! shows the vignette itself (white where the picture is untouched, or the reverse).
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
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider,
};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, pyramid};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount", 50.0, -100.0, 100.0, -100.0, 100.0, 1),
    // Percent of the centre-to-corner distance.
    slider("size", "Size", 75.0, 1.0, 300.0, 10.0, 150.0, 1),
    slider("feather", "Feather", 60.0, 0.0, 300.0, 0.0, 150.0, 1),
    slider("roundness", "Roundness", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    point("center", "Center", [0.5, 0.5]),
    popup("falloff", "Falloff", &["Smooth", "Natural Lens"], 0),
    color("color", "Color", [0.0, 0.0, 0.0, 1.0]),
    slider("width", "Width %", 100.0, 5.0, 1000.0, 20.0, 300.0, 1),
    slider("height", "Height %", 100.0, 5.0, 1000.0, 20.0, 300.0, 1),
    angle("rotate", "Rotate", 0.0),
    slider("squareness", "Squareness %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("edgeBlur", "Edge Blur", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("sourceBright", "Source Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    popup("combine", "Combine", &["Composite", "Vignette Only", "Vignette Only Inverted", "Add", "Screen", "Multiply", "Subtract Inverted"], 0),
    checkbox("blurInside", "Blur Inside", false),
    // 100 = an S-shaped edge, 0 = a straight ramp.
    slider("smoothCurve", "Smooth Curve %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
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

/// `pixels` blurred by `sigma` px, on a half or quarter size copy when the blur is wide.
fn blurred(pixels: &[majestic_core::Px], w: usize, h: usize, sigma: f32) -> Image {
    // Edge pixels repeat, so the frame's border doesn't turn transparent.
    let gauss = |img: Image, s: f32| majestic_core::blur::gaussian_edges(&img, f64::from(s), f64::from(s), majestic_core::sample::Edge::Repeat);
    if sigma <= 2.0 || w < 4 || h < 4 {
        return gauss(Image::from_pixels(w, h, pixels), sigma);
    }
    let half = pyramid::down2_map(pixels, w, h, |p| p);
    if sigma <= 8.0 {
        return pyramid::up2(&gauss(half, sigma / 2.0), w, h);
    }
    let quarter = gauss(pyramid::down2_smooth(&half), sigma / 4.0);
    pyramid::up2(&pyramid::up2(&quarter, half.width, half.height), w, h)
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("amount") / 100.0) as f32;
    let num = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        (if v.is_finite() { v.clamp(lo, hi) } else { fb }) as f32
    };
    let (sw, sh) = (num("width", 100.0, 5.0, 1000.0) / 100.0, num("height", 100.0, 5.0, 1000.0) / 100.0);
    let turn = num("rotate", 0.0, -1e6, 1e6);
    let square = num("squareness", 0.0, 0.0, 100.0) / 100.0;
    let scale = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let blur = num("edgeBlur", 0.0, 0.0, 500.0) * scale;
    let bright = num("sourceBright", 100.0, 0.0, 1000.0) / 100.0;
    let combine = p.e("combine");
    let inside = p.b("blurInside");
    let smooth = num("smoothCurve", 100.0, 0.0, 100.0) / 100.0;
    let idle = amount == 0.0 && blur <= 0.05 && bright == 1.0 && combine == 0;
    if idle || w == 0 || h == 0 {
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
    if sw != 1.0 || sh != 1.0 || turn % 360.0 != 0.0 || square != 0.0 || blur > 0.05 || bright != 1.0 || combine != 0 || smooth != 1.0 {
        let (sn, cs) = turn.to_radians().sin_cos();
        let soft = (blur > 0.05).then(|| blurred(frame.pixels, w, h, blur));
        let (ix, iy) = (inv_x / sw, inv_y / sh);
        majestic_core::par::each(frame.pixels, |i, o| {
            let dx = ((i % w) as f64 + 0.5 - c[0]) as f32;
            let dy = ((i / w) as f64 + 0.5 - c[1]) as f32;
            let (x, y) = ((dx * cs + dy * sn) * ix, (dy * cs - dx * sn) * iy);
            let mut e = (x * x + y * y).sqrt();
            if square > 0.0 {
                // The rectangle through the same corners.
                e += (x.abs().max(y.abs()) * std::f32::consts::SQRT_2 - e) * square;
            }
            let mut v = curve.at(e);
            if smooth != 1.0
                && let Falloff::Smooth { lo, hi } = curve
            {
                let ramp = fast::clamp((e - lo) / (hi - lo), 0.0, 1.0);
                v = ramp + (v - ramp) * smooth;
            }
            let mut q = *o;
            if let Some(b) = soft.as_ref().and_then(|b| b.data.get(i)) {
                for k in 0..4 {
                    q[k] += (b[k] - q[k]) * if inside { 1.0 - v } else { v };
                }
            }
            let a = q[3];
            if a <= 0.0 {
                *o = q;
                return;
            }
            let s = unpremultiply(q).map(|v| v * bright);
            let t = amount.abs() * v;
            let out: [f32; 3] = std::array::from_fn(|k| match combine {
                1 => (1.0 - t).max(0.0),
                2 => t,
                3 => s[k] + tint[k] * t,
                4 => s[k] + tint[k] * t * (1.0 - s[k]).max(0.0),
                5 => s[k] * (1.0 - t * (1.0 - tint[k])),
                6 => (s[k] - t).max(0.0),
                _ if amount > 0.0 => s[k] + (tint[k] - s[k]) * t,
                _ => s[k] * (1.0 + t),
            });
            *o = [out[0] * a, out[1] * a, out[2] * a, a];
        });
        return Ok(());
    }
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
