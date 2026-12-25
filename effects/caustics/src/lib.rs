//! # M_Caustics
//!
//! The bright, wobbling net of light on the bottom of a pool. Two layers of cellular noise
//! (jittered points whose positions wander with time) are taken where neighbouring cells meet
//! (`F2 − F1` near 0, the cell walls), sharpened by *Sharpness*, and the two nets multiplied
//! and boosted: where both have a wall the light is brightest, as when ripples focus sunlight.
//! The coordinates are first bent by a slow sine warp so the net never looks like a grid.
//!
//! Added over the layer in *Color* at *Intensity* (or alone with *Output*), *Size* px cells,
//! moving at *Speed*. Worked out every few pixels and interpolated (the net is smooth).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::sin_turns;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    slider("size", "Size", 120.0, 4.0, 5000.0, 20.0, 500.0, 1),
    slider("speed", "Speed", 0.4, 0.0, 20.0, 0.0, 3.0, 2),
    slider("sharpness", "Sharpness", 4.0, 1.0, 20.0, 1.0, 12.0, 1),
    slider("intensity", "Intensity %", 120.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [0.75, 0.95, 1.0, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Caustics Only"], 0),
];
// 1.22.0, after the shared controls (their place in saved projects).
const MORE: &[ParamDef] = &[
    point("shift", "Shift", [0.5, 0.5]),
    color("darkColor", "Dark Color", [0.0, 0.0, 0.0, 1.0]),
    slider("complexity", "Complexity %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("wobble", "Wobble %", 25.0, 0.0, 200.0, 0.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 + MORE.len() }>(&[OWN, &[BLEND], LIGHT, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.caustics",
    name: "M_Caustics",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Animated underwater caustics: a wobbling net of focused light from two moving cellular layers.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// How close (`u`, `v`) is to a cell wall of the moving cellular layer: `F2 − F1`.
pub fn walls(u: f32, v: f32, t: f32, seed: u32) -> f32 {
    let (cx, cy) = (u.floor(), v.floor());
    let (mut f1, mut f2) = (f32::INFINITY, f32::INFINITY);
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + i as f32, cy + j as f32);
            let h = hash2(gx as i32 as u32, gy as i32 as u32, seed);
            // Each point circles its home at its own pace.
            let ph = unit(hash32(h ^ 9));
            let px = gx + 0.5 + 0.35 * sin_turns(t * (0.5 + unit(h)) + ph);
            let py = gy + 0.5 + 0.35 * sin_turns(t * (0.5 + unit(hash32(h))) + ph + 0.25);
            let d = ((u - px).powi(2) + (v - py).powi(2)).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    f2 - f1
}

/// Caustic brightness at (`u`, `v`) (cell units), time `t`.
pub fn caustic(u: f32, v: f32, t: f32, sharp: f32, seed: u32) -> f32 {
    net(u, v, t, sharp, seed, 0.25, 0.0)
}

/// [`caustic`] with the warp `wobble` cells strong and a third, finer net by `detail` (0–1).
fn net(u: f32, v: f32, t: f32, sharp: f32, seed: u32, wobble: f32, detail: f32) -> f32 {
    let (wu, wv) = (u + wobble * sin_turns(v * 0.3 + t * 0.1), v + wobble * sin_turns(u * 0.3 - t * 0.1));
    let a = (1.0 - walls(wu, wv, t, seed).min(1.0)).powf(sharp);
    let b = (1.0 - walls(wu * 1.6 + 7.3, wv * 1.6 - 2.1, t * 1.3, seed ^ 0x77).min(1.0)).powf(sharp);
    let mut sum = a * 0.6 + b * 0.4 + a * b * 1.5;
    if detail > 0.0 {
        let c = (1.0 - walls(wu * 2.9 - 3.1, wv * 2.9 + 5.7, t * 1.7, seed ^ 0x3c5).min(1.0)).powf(sharp);
        sum += detail * c * (0.25 + 0.75 * a.max(b));
    }
    sum.min(2.0)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let size = (fin(p.f("size"), 120.0).max(4.0) as f32 * s).max(1.0);
    let t = (fin(time, 0.0) * fin(p.f("speed"), 0.4)) as f32;
    let sharp = fin(p.f("sharpness"), 4.0).clamp(1.0, 20.0) as f32;
    let k = (fin(p.f("intensity"), 120.0).max(0.0) / 100.0) as f32;
    let col = p.color("color");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let only = p.e("output") == 1;
    let centre = [w as f64 * 0.5, h as f64 * 0.5];
    let moved = p.point("shift", [w as f64, h as f64]);
    let off = [0, 1].map(|i| if moved[i].is_finite() { (moved[i] - centre[i]) as f32 } else { 0.0 });
    let wobble = (fin(p.f("wobble"), 25.0).clamp(0.0, 200.0) / 100.0) as f32;
    let detail = (fin(p.f("complexity"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let dark = p.color("darkColor");
    let dark = [dark[0].max(0.0), dark[1].max(0.0), dark[2].max(0.0)];
    // The net is smooth at the pixel scale: worked out every few pixels and interpolated.
    let field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / (4.0 * sharp.sqrt())), |x, y| {
        [net((x - off[0]) / size, (y - off[1]) / size, t, sharp, seed, wobble, detail), 0.0, 0.0, 0.0]
    });
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let v = field.get(y0 * w + i).map_or(0.0, |f| f[0]) * k;
            // Dark Color fills where the net is dim.
            let under = (1.0 - field.get(y0 * w + i).map_or(0.0, |f| f[0])).max(0.0) * k;
            let l = [0, 1, 2].map(|c| v * col[c] + under * dark[c]);
            let a = l[0].max(l[1]).max(l[2]).clamp(0.0, 1.0);
            if only {
                *px = [l[0], l[1], l[2], a];
            } else {
                for c in 0..3 {
                    px[c] += l[c] * px[3].max(a);
                }
                px[3] = px[3].max(a);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
