//! # M_NoiseWarp
//!
//! Turbulent displacement: the picture is pushed around by a smooth, fractal noise field, as
//! seen through heat haze, rippling water or a flag in the wind. The field evolves over time.
//!
//! ## How it works
//!
//! 1. **The noise field.** [`majestic_core::noise::Gradient`] is smooth gradient noise (Perlin's
//!    published method). Layered in octaves, each twice as fine as the last and *Roughness*
//!    times as strong, it gives large, slow swells with finer turbulence on top. *Size* is the
//!    largest octave's cell size, *Complexity* the number of octaves (fractions fade the last
//!    one in). The noise has a third dimension, time: *Evolution* (one full turn = one cell of
//!    change) plus *Evolution Speed* × layer time moves through it, so the field changes
//!    shape smoothly instead of sliding.
//! 2. **Displacement.** Each output pixel `p` reads the picture at `p + D(p)`:
//!    * **Turbulent**: `D = (n₁(p), n₂(p))`, two independent noise fields, one per axis.
//!    * **Swirling**: `D = (∂ψ/∂y, −∂ψ/∂x)` for one noise field `ψ`: the *curl* of the noise.
//!      Displacements then run along the field's contour lines, never towards or away from a
//!      point, so the picture swirls like a stirred liquid instead of bunching up and
//!      stretching.
//!
//!    Both are scaled so that *Amount* is a typical peak displacement (twice the standard
//!    deviation per axis), whatever the Complexity and Roughness.
//! 3. **Sampling.** The displaced point is read with bilinear filtering; outside the frame is
//!    transparent, or the edge pixels repeated (*Repeat Edge Pixels*, for footage).
//!
//! **Speed.** Noise is the expensive part in EffectCraft's plug-in interpreter. Each octave is
//! smooth at the scale of its cells, so it is computed on a grid of 8 (Swirling: 12) points
//! per cell (at least one pixel apart) and interpolated: the finest octaves are computed
//! nearly per pixel, the large ones on coarse grids almost for free.
//!
//! **Double Bubble** (1.20.0): two Turbulent fields (seeds apart) drifting past each other at
//! *Drift* px/s in opposite directions, added (*Balance* weighs the first against the second):
//! the restless, overlapping bubbling of water or heat. **Chroma Spread** (any style) moves red
//! (1 + spread)× and blue (1 − spread)× as far as green, so the warp splits colour at its edges.
//!
//! ## Bounds
//!
//! The warp moves pixels within the layer's buffer. On footage that fills the frame, use
//! *Repeat Edge Pixels* so the borders don't pull in transparency.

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

use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider,
};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup("style", "Warp Style", &["Turbulent", "Swirling", "Double Bubble"], 0),
    // Layer pixels: a typical peak displacement.
    slider("amount", "Amount", 25.0, 0.0, 2000.0, 0.0, 200.0, 1),
    // Layer pixels: the largest octave's cell size.
    slider("size", "Size", 120.0, 2.0, 4000.0, 10.0, 600.0, 1),
    slider("complexity", "Complexity", 4.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("roughness", "Roughness", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    angle("evolution", "Evolution", 0.0),
    // Turns of Evolution per second of layer time.
    slider("speed", "Evolution Speed", 0.3, -20.0, 20.0, -2.0, 2.0, 2),
    point("offset", "Offset", [0.0, 0.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 0),
    // 1.20.0
    slider("drift", "Drift (Double Bubble)", 40.0, -5000.0, 5000.0, -300.0, 300.0, 1),
    slider("balance", "Balance % (Double Bubble)", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("chroma", "Chroma Spread %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.noisewarp",
    name: "M_NoiseWarp",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Turbulent or swirling displacement by evolving fractal noise: heat haze, water, liquid warps.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Most octaves (Complexity's maximum).
pub const MAX_OCTAVES: usize = 8;

/// The noise settings of one frame.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub swirl: bool,
    /// Buffer pixels of the largest octave's cell.
    pub size: f64,
    pub octaves: f64,
    pub roughness: f64,
    /// Position in the noise's time dimension.
    pub z: f64,
    /// Buffer pixels subtracted from positions before they become noise coordinates.
    pub offset: [f64; 2],
}

/// The weight of each octave: `roughness^o`, the last one faded by Complexity's fraction,
/// and octaves too fine for the pixel grid faded out.
///
/// An octave whose cells are only a pixel or two across can't be drawn: sampled once per
/// pixel it turns into random per-pixel jitter (aliasing) instead of smooth turbulence. So
/// octaves fade out as their cells shrink from `2 · min_cell` to `min_cell` pixels (`size` is
/// the largest octave's cell). The first octave always stays.
pub fn octave_weights(octaves: f64, roughness: f64, size: f64, min_cell: f64) -> Vec<f64> {
    let octaves = if octaves.is_finite() {
        octaves.clamp(1.0, MAX_OCTAVES as f64)
    } else {
        1.0
    };
    let roughness = if roughness.is_finite() {
        roughness.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let n = octaves.ceil() as usize;
    let mut amp = 1.0;
    (0..n)
        .map(|o| {
            let part = if o + 1 == n { octaves - o as f64 } else { 1.0 };
            let cell = size / f64::from(1u32 << o);
            let fine = if o == 0 {
                1.0
            } else {
                ((cell - min_cell) / min_cell).clamp(0.0, 1.0)
            };
            let a = amp * part * fine;
            amp *= roughness;
            a
        })
        .collect()
}

/// The smallest cell (pixels) an octave keeps: Swirling takes slopes between grid points, so it
/// needs larger cells than Turbulent.
pub const MIN_CELL: [f64; 2] = [1.5, 3.0];

/// Grid points per noise cell for Turbulent and Swirling (see [`grid_step`]): enough for
/// interpolation errors of about 2 % (Swirling's slopes vary faster than the noise itself, so
/// it needs a finer grid; it only computes one noise value per point).
pub const DETAIL: [f64; 2] = [8.0, 12.0];

/// The grid step (buffer pixels) octave cells of `cell` pixels are computed on: `cell /
/// detail`, between 1 and 64 pixels.
pub fn grid_step(cell: f64, detail: f64) -> usize {
    if !(cell.is_finite() && detail.is_finite() && detail > 0.0) {
        return 1;
    }
    (cell / detail).floor().clamp(1.0, 64.0) as usize
}

/// The displacement field (buffer pixels, before scaling by Amount) of a `w × h` frame, per
/// pixel: `[dx, dy]` with a standard deviation of about 1/2 per axis.
pub fn displacement(field: &Field, w: usize, h: usize, seed: u32) -> Vec<[f32; 2]> {
    displacement_with(field, w, h, seed, DETAIL[usize::from(field.swirl)])
}

/// [`displacement`] with `detail` grid points per noise cell.
pub fn displacement_with(
    field: &Field,
    w: usize,
    h: usize,
    seed: u32,
    detail: f64,
) -> Vec<[f32; 2]> {
    let mut d = vec![[0.0f32; 2]; w * h];
    if w == 0 || h == 0 || !(field.size.is_finite() && field.size > 0.0) {
        return d;
    }
    let n1 = Gradient::new(seed);
    let n2 = Gradient::new(seed ^ 0x5bd1_e995);
    let weights = octave_weights(
        field.octaves,
        field.roughness,
        field.size,
        MIN_CELL[usize::from(field.swirl)],
    );
    // Normalisation (see `Gradient::fbm`): independent octaves add variances.
    let norm = if field.swirl {
        // Octave o's slope is 2^o times steeper (per unit of the largest cell).
        weights
            .iter()
            .enumerate()
            .map(|(o, a)| (a * f64::from(1u32 << o)).powi(2))
            .sum::<f64>()
            .sqrt()
            * f64::from(Gradient::SLOPE_STD)
    } else {
        weights.iter().map(|a| a * a).sum::<f64>().sqrt() * f64::from(Gradient::STD)
    };
    if norm <= 0.0 {
        return d;
    }
    // Standard deviation 1/2: Amount is then about two standard deviations.
    let k = 0.5 / norm;
    let inv_size = 1.0 / field.size;
    for (o, a) in weights.iter().enumerate() {
        if *a <= 0.0 {
            continue;
        }
        let freq = f64::from(1u32 << o);
        let cell = field.size / freq;
        let shift = o as f64 * 17.31;
        let amp = (a * k) as f32;
        let g = grid_step(cell, detail);
        let gf = g as f64;
        // Grid point (i, j) sits at the pixel centre ((i − 1)·g + 0.5, (j − 1)·g + 0.5), one
        // point beyond the frame on each side, so every pixel has 2 × 2 points around it.
        // Swirling takes one more ring of points for its differences.
        let ring = usize::from(field.swirl);
        let (gw, gh) = ((w - 1) / g + 3, (h - 1) / g + 3);
        let (pw, ph) = (gw + 2 * ring, gh + 2 * ring);
        // Noise coordinates of padded grid point (i, j): x0 + i·step, y0 + j·step.
        let step = gf * freq * inv_size;
        let first = -(1.0 + ring as f64) * gf + 0.5;
        let x0 = (first - field.offset[0]) * freq * inv_size + shift;
        let y0 = (first - field.offset[1]) * freq * inv_size - shift;
        let zz = field.z * freq + shift * 0.5;
        let noise = |n: &Gradient| {
            let mut v = vec![0.0f32; pw * ph];
            majestic_core::par::rows(&mut v, pw, |j0, band| {
                for (j, row) in band
                    .chunks_exact_mut(pw)
                    .enumerate()
                    .map(|(i, r)| (j0 + i, r))
                {
                    n.row(x0, step, y0 + j as f64 * step, zz, row);
                }
            });
            v
        };
        let grid: Vec<[f32; 2]> = if field.swirl {
            // The curl by central differences between grid neighbours:
            // ∂ψ/∂x ≈ (ψ[i+1] − ψ[i−1]) / 2g, which per unit of the largest cell is
            // (size / 2g) times the difference.
            let psi = noise(&n1);
            let slope = (field.size / (2.0 * gf)) as f32 * amp;
            let q = |i: usize, j: usize| psi.get(j * pw + i).copied().unwrap_or(0.0);
            (0..gw * gh)
                .map(|k| {
                    let (i, j) = (k % gw + 1, k / gw + 1);
                    let (dx, dy) = (q(i + 1, j) - q(i - 1, j), q(i, j + 1) - q(i, j - 1));
                    [dy * slope, -dx * slope]
                })
                .collect()
        } else {
            let (u, v) = (noise(&n1), noise(&n2));
            u.iter().zip(&v).map(|(a, b)| [a * amp, b * amp]).collect()
        };
        add_upsampled(&mut d, w, h, &grid, gw, g);
    }
    d
}

/// Add `grid` (points `g` pixels apart, see [`displacement`]) to `d`, bilinearly interpolated.
fn add_upsampled(d: &mut [[f32; 2]], w: usize, h: usize, grid: &[[f32; 2]], gw: usize, g: usize) {
    if g == 1 {
        // One point per pixel: nothing to interpolate.
        majestic_core::par::rows(d.get_mut(..w * h).unwrap_or_default(), w, |y0, band| {
            for (y, row) in band
                .chunks_exact_mut(w)
                .enumerate()
                .map(|(i, r)| (y0 + i, r))
            {
                let Some(src) = grid.get((y + 1) * gw + 1..(y + 1) * gw + 1 + w) else {
                    continue;
                };
                for (o, s) in row.iter_mut().zip(src) {
                    o[0] += s[0];
                    o[1] += s[1];
                }
            }
        });
        return;
    }
    let inv = 1.0 / g as f32;
    // Per column: the grid column to its left and the weight of the one to its right.
    let cols: Vec<(usize, f32)> = (0..w)
        .map(|x| ((x / g) + 1, (x % g) as f32 * inv))
        .collect();
    majestic_core::par::rows(d.get_mut(..w * h).unwrap_or_default(), w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let (j, fy) = ((y / g) + 1, (y % g) as f32 * inv);
            let (Some(top), Some(bottom)) = (
                grid.get(j * gw..j * gw + gw),
                grid.get((j + 1) * gw..(j + 1) * gw + gw),
            ) else {
                continue;
            };
            for (o, &(i, fx)) in row.iter_mut().zip(&cols) {
                let (Some(a), Some(b), Some(c), Some(e)) =
                    (top.get(i), top.get(i + 1), bottom.get(i), bottom.get(i + 1))
                else {
                    continue;
                };
                for ch in 0..2 {
                    let t = a[ch] + (b[ch] - a[ch]) * fx;
                    let u = c[ch] + (e[ch] - c[ch]) * fx;
                    o[ch] += t + (u - t) * fy;
                }
            }
        }
    });
}

/// This frame's noise settings.
pub fn field(p: &Params, scale: f64, time: f64) -> Field {
    Field {
        swirl: p.e("style") == 1,
        size: p.f("size") * scale,
        octaves: p.f("complexity"),
        roughness: p.f("roughness") / 100.0,
        z: p.f("evolution") / 360.0 + p.f("speed") * time,
        offset: p.point("offset", [0.0, 0.0]),
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = p.f("amount") * frame.scale;
    if !(amount.is_finite() && amount > 0.0) || w == 0 || h == 0 {
        return Ok(());
    }
    let f = field(p, frame.scale, time);
    if !(f.z.is_finite() && f.offset.iter().all(|v| v.is_finite())) {
        return Ok(());
    }
    let seed = p.f("seed").round() as u32;
    let mut d = displacement(&f, w, h, seed);
    if p.e("style") == 2 {
        // Two fields drifting past each other.
        let drift = p.f("drift") * frame.scale * time;
        let bal = (p.f("balance") / 100.0).clamp(0.0, 1.0) as f32;
        let bal = if bal.is_finite() { bal } else { 0.5 };
        let fa = Field { offset: [f.offset[0] + drift, f.offset[1]], ..f };
        let fb = Field { offset: [f.offset[0] - drift, f.offset[1] + f.size * 0.37], ..f };
        let da = displacement(&fa, w, h, seed);
        let db = displacement(&fb, w, h, seed.wrapping_add(0x9e37));
        for ((o, x), y) in d.iter_mut().zip(&da).zip(&db) {
            let (ka, kb) = (bal * 2.0_f32.sqrt(), (1.0 - bal) * 2.0_f32.sqrt());
            *o = [x[0] * ka + y[0] * kb, x[1] * ka + y[1] * kb];
        }
    }
    let chroma = (p.f("chroma") / 100.0).clamp(0.0, 1.0) as f32;
    let chroma = if chroma.is_finite() { chroma } else { 0.0 };
    let edge = if p.e("edges") == 1 {
        Edge::Repeat
    } else {
        Edge::Transparent
    };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
    let a = amount as f32;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let Some(drow) = d.get(y * w..y * w + w) else {
                continue;
            };
            let yc = y as f32 + 0.5;
            let mut xc = 0.5f32;
            for (o, dd) in row.iter_mut().zip(drow) {
                if chroma > 0.0 {
                    let (ar, ab) = (a * (1.0 + chroma), a * (1.0 - chroma));
                    let r = src.at(xc + dd[0] * ar, yc + dd[1] * ar);
                    let g = src.at(xc + dd[0] * a, yc + dd[1] * a);
                    let b = src.at(xc + dd[0] * ab, yc + dd[1] * ab);
                    *o = [r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0];
                } else {
                    *o = src.at(xc + dd[0] * a, yc + dd[1] * a);
                }
                xc += 1.0;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
