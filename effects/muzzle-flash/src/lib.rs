//! # M_MuzzleFlash
//!
//! A gun's muzzle flash at *Position*, firing along *Angle*: a white-hot core, a main flame
//! *Size* px long and *Prongs* side flames fanning out (each a tapered streak
//! `exp(−(d/width)²)·(1 − t²)` along its line, its length and angle jittered), coloured from
//! white through *Flame Color* by strength, inside a soft glow. The flash shows on one frame in
//! every *Flash Every* (frames of 1/24 s) and takes a new shape each time; set it to 1 for a
//! steady flicker. Added over the layer (or alone with *Output*).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    point("position", "Position", [0.3, 0.5]),
    angle("angle", "Angle", 90.0),
    slider("size", "Size", 220.0, 5.0, 5000.0, 20.0, 800.0, 1),
    slider("prongs", "Prongs", 4.0, 0.0, 12.0, 0.0, 8.0, 0),
    slider("every", "Flash Every (frames)", 2.0, 1.0, 24.0, 1.0, 8.0, 0),
    slider("intensity", "Intensity %", 150.0, 0.0, 1000.0, 0.0, 400.0, 0),
    color("flame", "Flame Color", [1.0, 0.55, 0.12, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Flash Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.muzzleflash",
    name: "M_MuzzleFlash",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Procedural muzzle flashes: hot core, main flame and side prongs with glow, a new shape on every shot.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// One flame streak from the muzzle: direction (unit), length and base width (px).
#[derive(Clone, Copy, Debug)]
pub struct Prong {
    pub dir: [f32; 2],
    pub len: f32,
    pub width: f32,
}

/// The streaks of the shot in slot `slot`.
pub fn prongs(angle_deg: f32, size: f32, n: u32, slot: u32, seed: u32) -> Vec<Prong> {
    let base = angle_deg.to_radians();
    let at = |a: f32| [a.sin(), -a.cos()];
    let mut v = vec![Prong { dir: at(base), len: size * (0.8 + 0.4 * unit(hash2(slot, 0, seed))), width: size * 0.12 }];
    for k in 0..n {
        let hh = hash2(slot, k + 1, seed);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let a = base + side * (0.6 + 1.2 * unit(hh)) + (unit(hash32(hh)) - 0.5) * 0.3;
        v.push(Prong { dir: at(a), len: size * (0.2 + 0.35 * unit(hash32(hh ^ 3))), width: size * 0.06 });
    }
    v
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let every = fin(p.f("every"), 2.0).clamp(1.0, 24.0) as i64;
    let slot = (fin(time, 0.0) * 24.0).floor() as i64;
    let only = p.e("output") == 1;
    if slot.rem_euclid(every) != 0 {
        if only {
            frame.pixels.fill([0.0; 4]);
        }
        return Ok(());
    }
    let size = fin(p.f("size"), 220.0).max(5.0) as f32 * s;
    let pos = p.point("position", [w as f64, h as f64]);
    let (cx, cy) = (pos[0] as f32, pos[1] as f32);
    let k = (fin(p.f("intensity"), 150.0).max(0.0) / 100.0) as f32;
    let flame = p.color("flame");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let pr = prongs(fin(p.f("angle"), 90.0) as f32, size, fin(p.f("prongs"), 4.0).clamp(0.0, 12.0) as u32, slot as u32, seed);
    let reach = size * 1.4;
    let (x0, x1) = ((cx - reach).floor().max(0.0) as usize, ((cx + reach).ceil().max(0.0) as usize).min(w));
    let (y0, y1) = ((cy - reach).floor().max(0.0) as usize, ((cy + reach).ceil().max(0.0) as usize).min(h));
    if only {
        frame.pixels.fill([0.0; 4]);
    }
    let Some(area) = frame.pixels.get_mut(y0 * w..y1.max(y0) * w) else { return Ok(()) };
    par::rows(area, w, |by, band| for (y, row) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + by + i, r)) {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let r2 = (dx * dx + dy * dy) / (size * size);
            let mut v = (-r2 * 60.0).exp() * 1.5 + (-r2 * 3.0).exp() * 0.25;
            for q in &pr {
                let along = dx * q.dir[0] + dy * q.dir[1];
                let t = along / q.len;
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let across = (dx * q.dir[1] - dy * q.dir[0]).abs();
                let width = q.width * (1.0 - t * 0.85);
                v += (-(across / width).powi(2)).exp() * (1.0 - t * t);
            }
            let v = v * k;
            if v <= 1e-4 {
                continue;
            }
            // White when strong, flame colour when weaker.
            let hot = (v - 1.0).clamp(0.0, 1.0);
            let col = [0, 1, 2].map(|c| (flame[c] + (1.0 - flame[c]) * hot) * v.min(3.0));
            if let Some(px) = row.get_mut(x) {
                for c in 0..3 {
                    px[c] += col[c];
                }
                px[3] = px[3].max(v.min(1.0));
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
