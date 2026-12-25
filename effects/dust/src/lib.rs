//! # M_Dust
//!
//! * **Dust**: *Count* motes floating in the air, as seen in a beam of light. Each has a depth:
//!   near ones are bigger, softer (out of focus) and move faster; far ones are small, sharp
//!   and slow. They drift with *Wind* and wander along smooth noise paths (*Turbulence*),
//!   wrapping around the frame, and glint now and then.
//! * **Static**: video static: new random grain on every frame, black-and-white or coloured
//!   (*Color Static*), *Amount* % laid over the picture with *Grain Size* px grains.
//!
//! Positions and grain come from seeded hashes of the mote, the frame and *Seed*, so renders
//! repeat.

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
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Kind", &["Dust", "Static"], 0),
    slider("count", "Count", 300.0, 0.0, 10_000.0, 0.0, 2000.0, 0),
    slider("size", "Size", 3.0, 0.3, 100.0, 0.5, 15.0, 1),
    slider("wind", "Wind", 15.0, 0.0, 2000.0, 0.0, 200.0, 1),
    angle("windDir", "Wind Direction", 100.0),
    slider("turbulence", "Turbulence", 40.0, 0.0, 1000.0, 0.0, 200.0, 1),
    slider("brightness", "Brightness %", 70.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [1.0, 0.96, 0.88, 1.0]),
    slider("amount", "Amount % (Static)", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("grain", "Grain Size (Static)", 1.0, 1.0, 20.0, 1.0, 6.0, 0),
    checkbox("colorStatic", "Color Static", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.dust",
    name: "M_Dust",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Floating dust motes with depth, wind and glints, or animated video static.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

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
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let t = fin(time, 0.0) as f32;
    if p.e("mode") == 1 {
        let amount = (fin(p.f("amount"), 35.0).clamp(0.0, 100.0) / 100.0) as f32;
        let g = (fin(p.f("grain"), 1.0).clamp(1.0, 20.0) as f32 * s).max(1.0) as usize;
        let colored = p.b("colorStatic");
        let fr = (t * 1000.0).round() as i64 as u32;
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (gx, gy) = ((i % w / g) as u32, ((y0 + i / w) / g) as u32);
                let hh = hash2(gx, gy ^ fr.rotate_left(13), seed);
                let n = if colored { [unit(hh), unit(hash32(hh)), unit(hash32(hh ^ 1))] } else { [unit(hh); 3] };
                let a = px[3];
                for c in 0..3 {
                    px[c] += (n[c] * a - px[c]) * amount;
                }
            }
        });
        return Ok(());
    }
    let (wf, hf) = (w as f32, h as f32);
    let n = fin(p.f("count"), 300.0).clamp(0.0, 10_000.0) as u32;
    let size = fin(p.f("size"), 3.0).max(0.3) as f32 * s;
    let wind = fin(p.f("wind"), 15.0).max(0.0) as f32 * s;
    let wd = (fin(p.f("windDir"), 100.0) as f32).to_radians();
    let (wx, wy) = (wd.sin() * wind, -wd.cos() * wind);
    let turb = fin(p.f("turbulence"), 40.0).max(0.0) as f32 * s;
    let bright = (fin(p.f("brightness"), 70.0).max(0.0) / 100.0) as f32;
    let col = p.color("color");
    let noise = Gradient::new(seed);
    let mut motes = Vec::with_capacity(n as usize);
    for i in 0..n {
        let hh = hash2(i, 0xd057, seed);
        let depth = unit(hash32(hh ^ 1)); // 0 far … 1 near
        let speed = 0.3 + depth * 1.4;
        let r = size * (0.4 + depth * 2.0);
        let soft = 0.3 + depth * 0.7;
        let z = i as f32 * 0.37;
        let jx = noise.fbm(t * 0.15 + z, 0.5, z, 2.0, 0.5) * turb;
        let jy = noise.fbm(t * 0.15 + z, 7.5, z, 2.0, 0.5) * turb;
        let pad = r * 3.0 + turb;
        let (pw, ph) = (wf + 2.0 * pad, hf + 2.0 * pad);
        let cx = (unit(hh) * pw + wx * speed * t + jx).rem_euclid(pw) - pad;
        let cy = (unit(hash32(hh ^ 2)) * ph + wy * speed * t + jy).rem_euclid(ph) - pad;
        let glint = 1.0 + 2.0 * sin_turns(t * (0.3 + unit(hash32(hh ^ 3))) + unit(hash32(hh ^ 4))).max(0.0).powi(8);
        let k = bright * (0.35 + 0.65 * (1.0 - depth * 0.5)) * glint;
        let rr = r * (1.0 + soft);
        let (x0, x1) = ((cx - rr).floor().max(0.0) as usize, ((cx + rr).ceil().max(0.0) as usize).min(w));
        let (y0, y1) = ((cy - rr).floor().max(0.0) as usize, ((cy + rr).ceil().max(0.0) as usize).min(h));
        motes.push((cx, cy, r, rr, soft, k, x0, x1, y0, y1));
    }
    // Each band of rows draws its own rows of every mote, in the same order.
    majestic_core::par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        let mut light = vec![0.0f32; band.len()];
        for &(cx, cy, r, rr, soft, k, x0, x1, y0, y1) in &motes {
            for y in y0.max(b0)..y1.min(b1) {
                for x in x0..x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let v = ((rr - d) / (rr - r * (1.0 - soft)).max(0.5)).clamp(0.0, 1.0);
                    if let Some(o) = light.get_mut((y - b0) * w + x) {
                        *o += v * v * k;
                    }
                }
            }
        }
        for (px, l) in band.iter_mut().zip(&light) {
            if *l <= 0.0 {
                continue;
            }
            for c in 0..3 {
                px[c] += l * col[c];
            }
            px[3] = px[3].max(l.min(1.0));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
