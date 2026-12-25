//! # M_Textures
//!
//! Thirteen procedural textures, all measured from *Center* in units of *Size* (pan with
//! Center, zoom with Size), animated by *Evolution Speed*, toned from *Low Color* to *High
//! Color* (or along a spectrum with *Colorful*) and laid over the layer with the shared
//! composite modes (`majestic_core::fill`):
//!
//! * **Plasma**: a sum of four moving sine waves (horizontal, vertical, diagonal, radial).
//! * **Moire**: the interference of two sets of fine rings whose centres drift apart.
//! * **Loops**: rings around jittered points, overlapping into chain-mail loops.
//! * **Spots**: round spots at jittered points (cellular F1 noise, smoothstepped).
//! * **Tiles**: tiles of random shades with grout lines between them.
//! * **Weave**: threads going over and under, shaded across each thread.
//! * **Chroma Spiral**: a spectrum wound into a spiral (*Complexity* arms), turning over time.
//! * **Micro**: fine, high-contrast ridged noise (brushed metal, rough stone).
//! * **Neurons**: glowing filaments along cell walls (cellular F2 − F1 near 0).
//! * **Folded**: domain-warped fractal noise, `fbm(p + 2·fbm(p))`: folds like cloth or marble.
//! * **Flux**: flowing streaks, sine bands bent by fractal noise.
//! * **Noise Emboss**: fractal noise lit from the top left (its slope): hammered relief.
//! * **Noise Paint**: warped noise cut into flat bands, like loose paint strokes.
//! * **Psyko Blobs**: wandering metaballs whose field is cut into repeating bands.
//! * **Psyko Stripes**: stripes bent and flowing with fractal noise.
//!
//! *Complexity* sets the octaves (detail) of the noise-based textures; *Random Seed* gives
//! another texture. The smooth ones (Plasma, Folded, Flux, Noise Emboss, Noise Paint's noise
//! before it is banded) are worked out every
//! few pixels, as fine as their finest octave needs, and interpolated.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::fill::{COMPOSITE_OPTIONS, Composite, composite};
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const KINDS: &[&str] = &[
    "Plasma", "Moire", "Loops", "Spots", "Tiles", "Weave", "Chroma Spiral", "Micro", "Neurons", "Folded", "Flux", "Noise Emboss",
    "Noise Paint", "Psyko Blobs", "Psyko Stripes",
];

pub const PARAMS: &[ParamDef] = &[
    popup("kind", "Texture", KINDS, 0),
    slider("size", "Size", 120.0, 2.0, 10_000.0, 10.0, 800.0, 1),
    point("center", "Center", [0.5, 0.5]),
    slider("complexity", "Complexity", 3.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("speed", "Evolution Speed", 0.3, -20.0, 20.0, -2.0, 2.0, 2),
    color("low", "Low Color", [0.04, 0.02, 0.1, 1.0]),
    color("high", "High Color", [1.0, 0.75, 0.35, 1.0]),
    checkbox("colorful", "Colorful", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("composite", "Composite", COMPOSITE_OPTIONS, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.textures",
    name: "M_Textures",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Thirteen animated procedural textures: plasma, moire, loops, spots, tiles, weave, chroma spiral, micro, neurons, folded, flux, noise emboss, noise paint.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Cellular noise: distances to the nearest and second-nearest jittered point (cell units),
/// and the nearest point's hash.
pub fn worley(u: f32, v: f32, seed: u32) -> (f32, f32, u32) {
    let (cx, cy) = (u.floor(), v.floor());
    let (mut f1, mut f2, mut id) = (f32::INFINITY, f32::INFINITY, 0u32);
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + i as f32, cy + j as f32);
            let h = hash2(gx as i32 as u32, gy as i32 as u32, seed);
            let (px, py) = (gx + unit(h), gy + unit(hash32(h)));
            let d = ((u - px).powi(2) + (v - py).powi(2)).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = h;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A spectrum colour around the wheel.
pub fn spectrum(t: f32) -> [f32; 3] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|o| 0.5 + 0.5 * sin_turns(t + o + 0.25))
}

/// The texture value (0–1) of kind `k` at (`u`, `v`) (Size units), evolution `z`.
#[allow(clippy::too_many_arguments)]
pub fn value(k: usize, u: f32, v: f32, z: f32, oct: f32, g: &Gradient, seed: u32) -> f32 {
    value_raw(k, u, v, z, oct, g, seed, false)
}

/// [`value`], with Noise Paint's smooth noise before it is cut into bands when `raw`.
#[allow(clippy::too_many_arguments)]
pub fn value_raw(k: usize, u: f32, v: f32, z: f32, oct: f32, g: &Gradient, seed: u32, raw: bool) -> f32 {
    let fbm = |x: f32, y: f32, w: f32| g.fbm(x, y, w, oct, 0.5) * 1.6;
    let val = match k {
        0 => {
            let s = sin_turns(u * 0.5 + z) + sin_turns(v * 0.37 + z * 1.3) + sin_turns((u + v) * 0.29 + z * 0.7) + sin_turns((u * u + v * v).sqrt() * 0.6 - z);
            0.5 + s / 8.0
        }
        1 => {
            let off = 0.4 + 0.2 * sin_turns(z * 0.1);
            let r1 = (u * u + v * v).sqrt();
            let r2 = ((u - off).powi(2) + (v - off * 0.5).powi(2)).sqrt();
            0.5 + 0.25 * (sin_turns(r1 * 4.0) + sin_turns(r2 * 4.0))
        }
        2 => {
            let (f1, _, _) = worley(u, v + z * 0.1, seed);
            0.5 + 0.5 * sin_turns(f1 * 3.0 - z)
        }
        3 => {
            let (f1, _, _) = worley(u, v + z * 0.1, seed);
            1.0 - smooth(0.22, 0.32, f1)
        }
        4 => {
            let (fx, fy) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
            let edge = fx.min(1.0 - fx).min(fy).min(1.0 - fy);
            let shade = 0.25 + 0.75 * unit(hash2(u.floor() as i32 as u32, v.floor() as i32 as u32, seed));
            shade * smooth(0.0, 0.06, edge)
        }
        5 => {
            let (cx, cy) = (u.floor() as i64, v.floor() as i64);
            let (fx, fy) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
            let across = if (cx + cy).rem_euclid(2) == 0 { fy } else { fx };
            let thread = sin_turns(across * 0.5).max(0.0);
            thread * (0.6 + 0.4 * sin_turns((if (cx + cy).rem_euclid(2) == 0 { fx } else { fy }) * 0.5))
        }
        6 => {
            let r = (u * u + v * v).sqrt();
            (atan2_turns(v, u) * oct.round() + r * 0.5 - z).rem_euclid(1.0)
        }
        7 => {
            let n = g.fbm(u * 6.0, v * 6.0, z, oct, 0.6).abs();
            (1.0 - n * 2.5).clamp(0.0, 1.0).powi(3)
        }
        8 => {
            let (f1, f2, _) = worley(u, v + z * 0.05, seed);
            let wall = f2 - f1;
            (1.0 - smooth(0.0, 0.08, wall)) + 0.25 * (1.0 - smooth(0.0, 0.3, wall))
        }
        9 => {
            let a = fbm(u, v, z);
            let b = fbm(u + 5.2, v + 1.3, z);
            0.5 + 0.5 * fbm(u + 2.0 * a, v + 2.0 * b, z)
        }
        10 => {
            let n = fbm(u * 0.5, v * 0.5, z);
            0.5 + 0.5 * sin_turns(u * 1.5 + n * 1.5 - z)
        }
        11 => {
            let e = 0.02;
            let d = fbm(u + e, v + e, z) - fbm(u - e, v - e, z);
            0.5 + d * 8.0
        }
        12 => {
            let a = fbm(u * 0.7, v * 0.7, z);
            let n = 0.5 + 0.5 * fbm(u + a, v - a, z + 3.1);
            if raw { n } else { (n * 6.0).floor() / 5.0 }
        }
        13 => {
            // Metaballs wandering on Lissajous paths, their field cut into repeating bands.
            let mut f = 0.0;
            for i in 0..6 {
                let k = i as f32;
                let (bx, by) = (1.5 * sin_turns(z * 0.07 * (1.0 + k * 0.3) + k * 0.17), 1.2 * sin_turns(z * 0.05 * (1.0 + k * 0.21) + k * 0.31 + 0.25));
                f += 0.25 / ((u - bx).powi(2) + (v - by).powi(2) + 0.02);
            }
            (f * 0.25).rem_euclid(1.0)
        }
        _ => {
            // Stripes bent by noise, flowing.
            let x = u * 0.8 + fbm(u * 0.5, v * 0.5, z) * 1.5 - (z * 0.3).rem_euclid(1.0);
            // Raw: the unwrapped value (scaled into range), wrapped after interpolation.
            if raw { x / 64.0 + 0.5 } else { x.rem_euclid(1.0) }
        }
    };
    val.clamp(0.0, 1.0)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let opacity = (fin(p.f("opacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let size = (fin(p.f("size"), 120.0).max(2.0) * s) as f32;
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let oct = fin(p.f("complexity"), 3.0).clamp(1.0, 8.0) as f32;
    let z = (fin(time, 0.0) * fin(p.f("speed"), 0.3)) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let g = Gradient::new(seed);
    let kind = p.e("kind").min(KINDS.len() - 1);
    let (lo, hi) = (p.color("low"), p.color("high"));
    let colorful = p.b("colorful") || kind == 6;
    let mode = Composite::from_index(p.e("composite"));
    // The smooth noise textures (Plasma, Folded, Flux, Noise Emboss) are worked out on a coarser
    // grid, as fine as their finest octave needs; the ones with sharp edges at every pixel.
    let finest = size / 2f32.powf(oct - 1.0);
    let step = if matches!(kind, 0 | 9 | 10 | 11 | 12 | 14) { majestic_core::fill::grid_step(finest) } else { 1 };
    // The value on the grid; Noise Paint is cut into its bands only after interpolation, so the
    // band edges stay sharp.
    let field = majestic_core::fill::coarse_field(w, h, step, |x, y| {
        [value_raw(kind, (x - cx) / size, (y - cy) / size, z, oct, &g, seed, kind == 12 || kind == 14), 0.0, 0.0, 0.0]
    });
    majestic_core::par::each(frame.pixels, |i, px| {
        let f = field[i];
        let t = match kind {
            12 => ((f[0] * 6.0).floor() / 5.0).clamp(0.0, 1.0),
            14 => ((f[0] - 0.5) * 64.0).rem_euclid(1.0),
            _ => f[0],
        };
        let rgba = if colorful {
            let sp = spectrum(t);
            [sp[0], sp[1], sp[2], 1.0]
        } else {
            [0, 1, 2, 3].map(|j| lo[j] + (hi[j] - lo[j]) * t)
        };
        *px = composite(*px, rgba, mode, opacity);
    });
    Ok(())
}

#[cfg(test)]
mod tests;
