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
//! **Shape.** *Size X* stretches the noise cells sideways; *Flow Speed* slides the whole field.
//!
//! **Color Smear** (style): no noise; *Smear Steps* copies of the picture from the *From*
//! transform to the picture transform, tinted *Color 1* → *2* → *3* along the way: colour
//! fringes that grow away from the centre.
//!
//! **Adjustments** (see [`adjust`]): amount per axis and per colour, a turn of the warp's
//! direction and a zoom, turn and shift of the picture that is read. *Edges* can tile or
//! reflect the picture.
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
    self, AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point,
    popup, slider,
};
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

use majestic_core::adjust::{self, Adjust};

pub const PARAMS: &[ParamDef] = &params::join::<{ OWN.len() + adjust::ADJUST.len() + MORE.len() }>(&[OWN, adjust::ADJUST, MORE]);

const OWN: &[ParamDef] = &[
    popup("style", "Warp Style", &["Turbulent", "Swirling", "Double Bubble", "Color Smear"], 0),
    // Layer pixels: a typical peak displacement.
    slider("amount", "Amount", 25.0, 0.0, 2000.0, 0.0, 200.0, 1),
    // Layer pixels: the largest octave's cell size.
    slider("size", "Size", 120.0, 2.0, 4000.0, 10.0, 600.0, 1),
    slider("complexity", "Complexity", 1.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("roughness", "Roughness", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    angle("evolution", "Evolution", 0.0),
    // Turns of Evolution per second of layer time.
    slider("speed", "Evolution Speed", 0.3, -20.0, 20.0, -2.0, 2.0, 2),
    point("offset", "Offset", [0.0, 0.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 3),
    // 1.20.0
    slider("drift", "Drift (Double Bubble)", 190.0, -5000.0, 5000.0, -300.0, 300.0, 1),
    slider("balance", "Balance % (Double Bubble)", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("chroma", "Chroma Spread %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
];

/// Added after [`adjust::ADJUST`].
const MORE: &[ParamDef] = &[
    slider("sizeX", "Size X %", 100.0, 1.0, 10_000.0, 10.0, 400.0, 0),
    slider("flowX", "Flow Speed X", 0.0, -10_000.0, 10_000.0, -500.0, 500.0, 1),
    slider("flowY", "Flow Speed Y", 0.0, -10_000.0, 10_000.0, -500.0, 500.0, 1),
    slider("sizeB", "Second Size % (Double Bubble)", 100.0, 5.0, 2000.0, 10.0, 400.0, 0),
    // Color Smear: copies of the picture from one transform (From) to the picture transform.
    slider("smearSteps", "Smear Steps", 15.0, 3.0, 100.0, 3.0, 40.0, 0),
    slider("smearAmount", "Smear Amount %", 50.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("fromZoom", "Smear From Zoom %", 118.0, 1.0, 10_000.0, 50.0, 200.0, 1),
    angle("fromRotate", "Smear From Rotate", 0.0),
    slider("fromShiftX", "Smear From Shift X", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    slider("fromShiftY", "Smear From Shift Y", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    color("color1", "Smear Color 1", [1.0, 0.0, 0.0, 1.0]),
    color("color2", "Smear Color 2", [0.0, 1.0, 0.0, 1.0]),
    color("color3", "Smear Color 3", [0.0, 0.0, 1.0, 1.0]),
    point("smearCenter", "Smear Center", [0.5, 0.5]),
    slider("smearBrightness", "Smear Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    checkbox("whiteBalance", "Smear White Balance", true),
    slider("complexityB", "Second Complexity (0 = same)", 0.0, 0.0, 8.0, 0.0, 8.0, 1),
    slider("seedB", "Second Seed (0 = automatic)", 0.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    // Added in 1.24.
    popup("edgesY", "Vertical Edges", &["Same as Edges", "Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 0),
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
            majestic_core::par::map(gw * gh, |k| {
                let (i, j) = (k % gw + 1, k / gw + 1);
                let (dx, dy) = (q(i + 1, j) - q(i - 1, j), q(i, j + 1) - q(i, j - 1));
                [dy * slope, -dx * slope]
            })
        } else {
            let (u, v) = (noise(&n1), noise(&n2));
            majestic_core::par::map(u.len(), |i| [u[i] * amp, v[i] * amp])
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
    if w == 0 || h == 0 {
        return Ok(());
    }
    if p.e("style") == 3 {
        smear(frame, p);
        return Ok(());
    }
    let edges = p.e("edges");
    let split = split_edges(p);
    // With edges of their own the wrap happens here, not in `Adjust`.
    let adj = Adjust::new(p, w, h, frame.scale, if split.is_some() { 0 } else { edges });
    let mut amount = p.f("amount") * frame.scale;
    if !(amount.is_finite() && amount > 0.0) {
        if !adj.moves_picture() {
            return Ok(());
        }
        amount = 0.0;
    }
    let mut f = field(p, frame.scale, time);
    let finite = |id: &str, fb: f64| {
        let v = p.f(id);
        if v.is_finite() { v } else { fb }
    };
    // The field slides across the picture.
    let t = if time.is_finite() { time } else { 0.0 };
    f.offset[0] += finite("flowX", 0.0).clamp(-10_000.0, 10_000.0) * frame.scale * t;
    f.offset[1] += finite("flowY", 0.0).clamp(-10_000.0, 10_000.0) * frame.scale * t;
    if !(f.z.is_finite() && f.offset.iter().all(|v| v.is_finite())) {
        return Ok(());
    }
    let seed = p.f("seed").round() as u32;
    let stretch = finite("sizeX", 100.0).clamp(1.0, 10_000.0) / 100.0;
    let double = p.e("style") == 2;
    // Double Bubble builds its own two fields below.
    let mut d = if double { vec![[0.0; 2]; w * h] } else { stretched(&f, w, h, seed, stretch) };
    if double {
        // Two fields drifting past each other.
        let drift = p.f("drift") * frame.scale * time;
        let bal = (p.f("balance") / 100.0).clamp(0.0, 1.0) as f32;
        let bal = if bal.is_finite() { bal } else { 0.5 };
        let size_b = finite("sizeB", 100.0).clamp(5.0, 2000.0) / 100.0;
        let fa = Field { offset: [f.offset[0] + drift, f.offset[1]], ..f };
        let own = finite("complexityB", 0.0).clamp(0.0, 8.0);
        let fb = Field { offset: [f.offset[0] - drift, f.offset[1] + f.size * 0.37], size: f.size * size_b, octaves: if own >= 1.0 { own } else { f.octaves }, ..f };
        let da = stretched(&fa, w, h, seed, stretch);
        let own = finite("seedB", 0.0).clamp(0.0, 100_000.0).round() as u32;
        let db = stretched(&fb, w, h, if own > 0 { own } else { seed.wrapping_add(0x9e37) }, stretch);
        majestic_core::par::each(&mut d, |i, o| {
            let (x, y) = (da[i], db[i]);
            let (ka, kb) = (bal * 2.0_f32.sqrt(), (1.0 - bal) * 2.0_f32.sqrt());
            *o = [x[0] * ka + y[0] * kb, x[1] * ka + y[1] * kb];
        });
    }
    let chroma = (p.f("chroma") / 100.0).clamp(0.0, 1.0) as f32;
    let chroma = if chroma.is_finite() { chroma } else { 0.0 };
    let src = Padded::of(w, h, frame.pixels, edge_of(edges, split));
    let a = amount as f32;
    let plain = adj.plain() && chroma == 0.0;
    let wraps = edges >= 2;
    let spread = [1.0 + chroma, 1.0, 1.0 - chroma];
    // Vertical Edges of its own: a loop apart, so the usual one stays as it was.
    if let Some(m) = split {
        let size = [w as f32, h as f32];
        majestic_core::par::each(frame.pixels, |i, o| {
            let at = [(i % w) as f32 + 0.5, (i / w) as f32 + 0.5];
            let dd = d.get(i).copied().unwrap_or([0.0; 2]);
            let [r, g, b] = [0, 1, 2].map(|c| {
                let q = per_axis(adj.point(at, [dd[0] * a, dd[1] * a], adj.rgb[c] * spread[c]), size, m);
                src.at(q[0], q[1])
            });
            *o = [r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0];
        });
        return Ok(());
    }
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
                if plain {
                    let mut q = [xc + dd[0] * a, yc + dd[1] * a];
                    if wraps {
                        q = adj.fold(q);
                    }
                    *o = src.at(q[0], q[1]);
                } else {
                    *o = adj.sample(&src, [xc, yc], [dd[0] * a, dd[1] * a], spread);
                }
                xc += 1.0;
            }
        }
    });
    Ok(())
}

/// The two edge popups when *Vertical Edges* differs from *Edges* (which goes for both then).
fn split_edges(p: &Params) -> Option<[usize; 2]> {
    let (edges, vertical) = (p.e("edges"), p.e("edgesY").min(4));
    (vertical > 0 && vertical - 1 != edges).then(|| [edges, vertical - 1])
}

/// What lies outside: transparent when either axis is.
fn edge_of(edges: usize, split: Option<[usize; 2]>) -> Edge {
    match split {
        Some(m) if m.contains(&0) => Edge::Transparent,
        Some(_) => Edge::Repeat,
        None => Adjust::edge(edges),
    }
}

/// A read point folded and held axis by axis (`modes`: the two edge popups).
fn per_axis(q: [f32; 2], size: [f32; 2], modes: [usize; 2]) -> [f32; 2] {
    [0, 1].map(|i| match modes[i] {
        0 => q[i],
        m => {
            let wrap = [Wrap::No, Wrap::Tile, Wrap::Reflect][(m - 1).min(2)];
            wrap.fold(q[i], size[i]).clamp(0.5, (size[i] - 0.5).max(0.5))
        }
    })
}

/// [`displacement`] with the noise cells `stretch` times as wide as they are high.
fn stretched(f: &Field, w: usize, h: usize, seed: u32, stretch: f64) -> Vec<[f32; 2]> {
    if stretch == 1.0 {
        return displacement(f, w, h, seed);
    }
    // Computed narrower (or wider), then read back stretched.
    let nw = ((w as f64 / stretch).ceil() as usize).clamp(2, 4 * w.max(2));
    let kx = nw as f64 / w as f64;
    let narrow = Field { offset: [f.offset[0] * kx, f.offset[1]], ..*f };
    let d = displacement(&narrow, nw, h, seed);
    let kx = kx as f32;
    majestic_core::par::map(w * h, |i| {
        let x = ((i % w) as f32 + 0.5) * kx - 0.5;
        let x0 = (x.max(0.0) as usize).min(nw - 2);
        let t = (x - x0 as f32).clamp(0.0, 1.0);
        let row = i / w * nw + x0;
        match (d.get(row), d.get(row + 1)) {
            (Some(a), Some(b)) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
            _ => [0.0; 2],
        }
    })
}

/// Color Smear beyond this many steps is drawn at every other pixel: the host stops a plug-in
/// that works too long on one frame.
const FULL_STEPS: usize = 20;
/// Copies drawn at most: more lie under a pixel apart and can't be told apart.
const MOST_COPIES: usize = 56;

/// One copy of the picture: sine and cosine over the zoom, shift and colour.
type Pose = (f32, f32, [f32; 2], [f32; 3]);

/// Color Smear: *Smear Steps* copies of the picture between the *From* transform and the picture
/// transform, tinted from *Color 1* through *Color 2* to *Color 3* along the way.
fn smear(frame: &mut Frame, p: &Params) {
    let (w, h) = (frame.width, frame.height);
    let finite = |id: &str, fb: f64| {
        let v = p.f(id);
        if v.is_finite() { v } else { fb }
    };
    let steps = finite("smearSteps", 15.0).clamp(3.0, 100.0).round() as usize;
    let amount = (finite("smearAmount", 50.0).clamp(0.0, 400.0) / 100.0) as f32;
    let edges = p.e("edges");
    let split = split_edges(p);
    let adj = Adjust::new(p, w, h, frame.scale, if split.is_some() { 0 } else { edges });
    let size = [w as f32, h as f32];
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let zoom = (finite("fromZoom", 118.0).clamp(1.0, 10_000.0) / 100.0) as f32;
    let turn = finite("fromRotate", 0.0).clamp(-1e7, 1e7).to_radians() as f32;
    let shift = [finite("fromShiftX", 0.0), finite("fromShiftY", 0.0)].map(|v| (v.clamp(-1e5, 1e5) * sc) as f32);
    let c = p.point("smearCenter", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let colors = ["color1", "color2", "color3"].map(|id| p.color(id));
    let gain = (finite("smearBrightness", 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let balanced = p.b("whiteBalance");
    // `n` copies and what their colour sums are divided by.
    let build = |n: usize| -> (Vec<Pose>, [f32; 4]) {
        let mut total = [0.0f32; 3];
        let poses = (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                let part = (1.0 - t) * amount;
                let u = t * 2.0;
                let (a, b, u) = if u <= 1.0 { (colors[0], colors[1], u) } else { (colors[1], colors[2], u - 1.0) };
                let col = [0, 1, 2].map(|c| (a[c] + (b[c] - a[c]) * u).max(0.0));
                for c in 0..3 {
                    total[c] += col[c];
                }
                let (s, co) = (turn * part).sin_cos();
                let near = 1.0 / zoom.powf(part);
                (s * near, co * near, [shift[0] * part, shift[1] * part], col)
            })
            .collect();
        // Without White Balance the three colours keep their own strength.
        let most = total[0].max(total[1]).max(total[2]);
        let inv = total.map(|v| {
            let v = if balanced { v } else { most };
            if v > 1e-6 { gain / v } else { 0.0 }
        });
        (poses, [inv[0], inv[1], inv[2], 1.0 / n as f32])
    };
    let src = Padded::of(w, h, frame.pixels, edge_of(edges, split));
    let read = |s: f32, c: f32, d: [f32; 2], x: f32, y: f32| {
        let (dx, dy) = (x - cx - d[0], y - cy - d[1]);
        [cx + (dx * c + dy * s), cy + (-dx * s + dy * c)]
    };
    let moved = adj.moves_picture();
    let mix = |(poses, inv): &(Vec<Pose>, [f32; 4]), x: f32, y: f32| -> Px {
        let mut acc: Px = [0.0; 4];
        for &(s, c, d, col) in poses {
            let q = read(s, c, d, x, y);
            let mut q = if moved { adj.picture(q) } else { adj.fold(q) };
            if let Some(m) = split {
                q = per_axis(q, size, m);
            }
            let v = src.at(q[0], q[1]);
            for ch in 0..3 {
                acc[ch] += v[ch] * col[ch];
            }
            acc[3] += v[3];
        }
        [0, 1, 2, 3].map(|ch| acc[ch] * inv[ch])
    };
    let full = build(steps.min(MOST_COPIES));
    if steps <= FULL_STEPS {
        majestic_core::par::tiles(frame.pixels, w, |x, y, o| *o = mix(&full, x as f32 + 0.5, y as f32 + 0.5));
        return;
    }
    // Where the smear is only a few pixels long (around the centre of a zoom) the picture stays
    // sharp: a few copies are enough there, at full resolution.
    let short = build(9);
    let ends = (full.0.first().copied(), full.0.last().copied());
    // A large turn can bring the first and last copy together with a long way between them.
    let can_be_short = turn.abs() * amount < 1.5;
    let span = |x: f32, y: f32| match ends {
        (Some(a), Some(b)) if can_be_short => {
            let (p, q) = (read(a.0, a.1, a.2, x, y), read(b.0, b.1, b.2, x, y));
            (p[0] - q[0]).abs() + (p[1] - q[1]).abs()
        }
        _ => f32::MAX,
    };
    // Grid points well inside the sharp area are never read.
    let half = majestic_core::fill::coarse_field(w, h, 2, |x, y| if span(x, y) < 4.0 { [0.0; 4] } else { mix(&full, x, y) });
    majestic_core::par::tiles(frame.pixels, w, |x, y, o| {
        let i = y * w + x;
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        *o = if span(x, y) < 8.0 { mix(&short, x, y) } else { half.get(i).copied().unwrap_or([0.0; 4]) };
    });
}

#[cfg(test)]
mod tests;
