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

use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    point("position", "Position", [0.3, 0.5]),
    angle("angle", "Angle", 90.0),
    slider("size", "Size", 220.0, 5.0, 5000.0, 20.0, 800.0, 1),
    slider("prongs", "Prongs", 6.0, 0.0, 12.0, 0.0, 8.0, 0),
    slider("every", "Flash Every (frames)", 2.0, 1.0, 24.0, 1.0, 8.0, 0),
    slider("intensity", "Intensity %", 150.0, 0.0, 1000.0, 0.0, 400.0, 0),
    color("flame", "Flame Color", [1.0, 0.55, 0.12, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Flash Only"], 0),
    slider("elevation", "Elevation", 0.0, -89.0, 89.0, -89.0, 89.0, 1),
    slider("shiftOut", "Shift Out", 0.0, 0.0, 5000.0, 0.0, 400.0, 1),
    color("coreColor", "Core Color", [1.0, 1.0, 1.0, 1.0]),
    slider("mainLength", "Main Length %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("mainWidth", "Main Width %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("mainBright", "Main Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("mainPuff", "Main Puff %", 80.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sideAngle", "Side Angle %", 100.0, 0.0, 250.0, 0.0, 200.0, 0),
    slider("sideLength", "Side Length %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sideWidth", "Side Width %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("sideBright", "Side Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sidePuff", "Side Puff %", 70.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("detail", "Puff Detail", 3.0, 1.0, 6.0, 1.0, 6.0, 1),
    color("glowColor", "Glow Color", [1.0, 1.0, 1.0, 1.0]),
    slider("glow", "Glow %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("glowWidth", "Glow Width %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("length", "Flash Length (frames)", 1.0, 1.0, 100.0, 1.0, 12.0, 0),
    slider("fade", "Flash Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("startTime", "Start Time (s)", 0.0, 0.0, 100_000.0, 0.0, 60.0, 2),
    slider("duration", "Stop After (s, 0 = never)", 0.0, 0.0, 100_000.0, 0.0, 60.0, 2),
    // Percent of Size.
    slider("blur", "Blur %", 0.0, 0.0, 100.0, 0.0, 20.0, 1),
    color("midColor", "Mid Color", [1.0, 0.792, 0.6, 1.0]),
    slider("midAmount", "Mid Color Amount %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("midDensity", "Mid Density %", 40.0, 1.0, 99.0, 1.0, 99.0, 0),
    popup("shapes", "Flash Shape", &["New Each Shot", "Always The Same"], 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 }>(&[OWN, &[BLEND], LIGHT]);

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

/// The streaks of the shot in slot `slot` (the main flame first); side flames leave at `fan`
/// times their usual angle.
pub fn prongs(angle_deg: f32, size: f32, n: u32, slot: u32, seed: u32, fan: f32) -> Vec<Prong> {
    let base = angle_deg.to_radians();
    let at = |a: f32| [a.sin(), -a.cos()];
    let mut v = vec![Prong { dir: at(base), len: size * (0.8 + 0.4 * unit(hash2(slot, 0, seed))), width: size * 0.12 }];
    for k in 0..n {
        let hh = hash2(slot, k + 1, seed);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let a = base + side * (0.6 + 1.2 * unit(hh)) * fan + (unit(hash32(hh)) - 0.5) * 0.3;
        v.push(Prong { dir: at(a), len: size * (0.2 + 0.35 * unit(hash32(hh ^ 3))), width: size * 0.06 });
    }
    v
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
    let every = fin(p.f("every"), 2.0).clamp(1.0, 24.0) as i64;
    let slot = (fin(time, 0.0) * 24.0).floor() as i64;
    let only = p.e("output") == 1;
    // Frames into the shot: it lasts *Flash Length* frames and fades by *Flash Fade*.
    let into = slot.rem_euclid(every);
    let length = p.f("length") as i64;
    let (start, stop) = (p.f("startTime"), p.f("duration"));
    let now = fin(time, 0.0);
    if into >= length.min(every) || now < start || (stop > 0.0 && now >= start + stop) {
        if only {
            frame.pixels.fill([0.0; 4]);
        }
        return Ok(());
    }
    let size = fin(p.f("size"), 220.0).max(5.0) as f32 * s;
    let shot = slot - into;
    let look = if p.e("shapes") == 1 { 0 } else { shot };
    let pct = |id: &str| (p.f(id) / 100.0) as f32;
    let pos = p.point("position", [w as f64, h as f64]);
    let (cx, cy) = (pos[0] as f32, pos[1] as f32);
    let k = (fin(p.f("intensity"), 150.0).max(0.0) / 100.0) as f32 * (1.0 - pct("fade") * into as f32 / length.max(1) as f32);
    let flame = p.color("flame");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let angle = fin(p.f("angle"), 90.0) as f32;
    let mut pr = prongs(angle, size, fin(p.f("prongs"), 4.0).clamp(0.0, 12.0) as u32, look as u32, seed, pct("sideAngle"));
    // Elevation tips the gun towards the camera: everything along the barrel is foreshortened.
    let tilt = (p.f("elevation").to_radians().cos()) as f32;
    let barrel = [angle.to_radians().sin(), -angle.to_radians().cos()];
    let out = p.f("shiftOut") as f32 * s;
    let (cx, cy) = (cx + barrel[0] * out, cy + barrel[1] * out);
    for (i, q) in pr.iter_mut().enumerate() {
        let (len, wide) = if i == 0 { (pct("mainLength"), pct("mainWidth")) } else { (pct("sideLength"), pct("sideWidth")) };
        let forward = q.dir[0] * barrel[0] + q.dir[1] * barrel[1];
        let flat = [q.dir[0] - barrel[0] * forward * (1.0 - tilt), q.dir[1] - barrel[1] * forward * (1.0 - tilt)];
        let n = (flat[0] * flat[0] + flat[1] * flat[1]).sqrt().max(1e-6);
        if tilt < 1.0 {
            q.dir = [flat[0] / n, flat[1] / n];
            q.len *= n;
        }
        q.len = (q.len * len).max(1e-3);
        q.width *= wide;
    }
    let gains = [pct("mainBright"), pct("sideBright")];
    let puffs = [pct("mainPuff"), pct("sidePuff")];
    let noise = Gradient::new(seed ^ 0x9f);
    let detail = p.f("detail") as f32;
    let (core, glow_color) = (p.color("coreColor"), p.color("glowColor"));
    let glow = pct("glow");
    let spread = 1.0 / (pct("glowWidth") * pct("glowWidth"));
    let blur = (p.f("blur") / 100.0) as f32 * size;
    if blur > 0.0 {
        for q in &mut pr {
            q.width = q.width.hypot(blur);
        }
    }
    // The hot core, wider and fainter when blurred.
    let core_fall = 60.0 / (1.0 + 120.0 * (blur / size) * (blur / size));
    let mid = p.color("midColor");
    let (mid_amount, mid_at) = (pct("midAmount"), pct("midDensity").clamp(0.01, 0.99));
    let plain = gains == [1.0; 2] && puffs == [0.0; 2] && glow == 1.0 && spread == 1.0 && core == [1.0; 4] && glow_color == [1.0; 4] && blur == 0.0 && mid_amount == 0.0;
    let longest = pr.iter().fold(size, |m, q| m.max(q.len + q.width * 3.0));
    let reach = (size * 1.4 * pct("glowWidth").max(1.0)).max(longest);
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
            if plain {
                let mut v = majestic_core::fast::exp(-r2 * 60.0) * 1.5 + majestic_core::fast::exp(-r2 * 3.0) * 0.25;
                for q in &pr {
                    let along = dx * q.dir[0] + dy * q.dir[1];
                    let t = along / q.len;
                    if !(0.0..1.0).contains(&t) {
                        continue;
                    }
                    let across = (dx * q.dir[1] - dy * q.dir[0]).abs();
                    let width = q.width * (1.0 - t * 0.85);
                    v += majestic_core::fast::exp(-(across / width).powi(2)) * (1.0 - t * t);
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
                continue;
            }
            let mut v = majestic_core::fast::exp(-r2 * core_fall) * 1.5 * (core_fall / 60.0);
            let halo = majestic_core::fast::exp(-r2 * 3.0 * spread) * 0.25 * glow;
            // Ragged, billowing flames: one noise value shared by the streaks.
            let lumps = if puffs != [0.0; 2] {
                noise.fbm(dx / size * 9.0, dy / size * 9.0, (look % 997) as f32 * 1.7, detail, 0.6)
            } else {
                0.0
            };
            for (i, q) in pr.iter().enumerate() {
                let side = usize::from(i > 0);
                let along = dx * q.dir[0] + dy * q.dir[1];
                let t = along / q.len;
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let across = (dx * q.dir[1] - dy * q.dir[0]).abs();
                let width = q.width * (1.0 - t * 0.85);
                let width = width * (1.0 + puffs[side] * lumps).max(0.05);
                v += majestic_core::fast::exp(-(across / width).powi(2)) * (1.0 - t * t) * gains[side] * (1.0 + 2.0 * puffs[side] * lumps).max(0.0);
            }
            let flame_v = v * k;
            let v = (v + halo) * k;
            if v <= 1e-4 {
                continue;
            }
            // White when strong, flame colour when weaker.
            let hot = (v - 1.0).clamp(0.0, 1.0);
            // The glow's share can be tinted on its own.
            let share = (flame_v / v).min(1.0);
            // Mid Color where the flame is about Mid Density thick.
            let between = if mid_amount > 0.0 { mid_amount * (1.0 - (v - mid_at).abs() / mid_at.max(1.0 - mid_at)).max(0.0) } else { 0.0 };
            let body = [0, 1, 2].map(|c| flame[c] + (mid[c] - flame[c]) * between);
            let col = [0, 1, 2].map(|c| (body[c] + (core[c] - body[c]) * hot) * (share + (1.0 - share) * glow_color[c]) * v.min(3.0));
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
