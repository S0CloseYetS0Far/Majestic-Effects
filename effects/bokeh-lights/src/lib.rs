//! # M_BokehLights
//!
//! * **Bokeh**: *Count* out-of-focus lights: soft discs (or *Blades*-sided shapes) of 50–100 %
//!   of *Size*, slightly brighter at the rim like real lens bokeh, drifting at *Drift* px/s
//!   (wrapping around the frame) and slowly breathing. Coloured between *Color 1* and
//!   *Color 2*.
//! * **Flashbulbs**: camera flashes popping at random places, *Rate* per second: each a hot
//!   white core with a wide glow that dies away within a fraction of a second.
//!
//! Each light is drawn only in its own square, so the cost follows their number and size. Added
//! over the layer (or alone with *Output*); every position comes from a seeded hash, so renders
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
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Lights", &["Bokeh", "Flashbulbs"], 0),
    slider("count", "Count", 40.0, 0.0, 2000.0, 0.0, 200.0, 0),
    slider("size", "Size", 60.0, 2.0, 2000.0, 5.0, 300.0, 1),
    slider("blades", "Blades (0 = round)", 0.0, 0.0, 12.0, 0.0, 9.0, 0),
    slider("drift", "Drift", 20.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("rate", "Rate (flashes/s)", 4.0, 0.0, 60.0, 0.0, 20.0, 1),
    slider("brightness", "Brightness %", 60.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color1", "Color 1", [1.0, 0.75, 0.35, 1.0]),
    color("color2", "Color 2", [0.4, 0.7, 1.0, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Lights Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.bokehlights",
    name: "M_BokehLights",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Drifting out-of-focus bokeh lights (round or bladed, rim-bright) and popping camera flashbulbs.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Coverage of a bokeh disc at normalised radius `d` (1 = rim) for a polygon of `blades` sides
/// at angle `a`: flat inside, a little brighter just inside the rim, soft edge `soft`.
pub fn disc(d: f32, a: f32, blades: u32, soft: f32) -> f32 {
    let d = if blades >= 3 {
        let seg = std::f32::consts::TAU / blades as f32;
        let t = a.rem_euclid(seg) - seg / 2.0;
        d * t.cos() / (seg / 2.0).cos()
    } else {
        d
    };
    let edge = ((1.0 - d) / soft.max(1e-3)).clamp(0.0, 1.0);
    let rim = 1.0 + 0.35 * (1.0 - ((1.0 - d) / 0.15).clamp(0.0, 1.0));
    edge * rim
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
    let (wf, hf) = (w as f32, h as f32);
    let t = fin(time, 0.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let bright = (fin(p.f("brightness"), 60.0).max(0.0) / 100.0) as f32;
    let size = (fin(p.f("size"), 60.0).max(2.0) as f32) * s;
    let (c1, c2) = (p.color("color1"), p.color("color2"));
    // The lights: centre, radius, colour and the flash strength or the disc's turn.
    let mut lights: Vec<(f32, f32, f32, [f32; 3], f32)> = Vec::new();
    let flashes = p.e("mode") == 1;
    let blades = fin(p.f("blades"), 0.0).clamp(0.0, 12.0).round() as u32;
    if flashes {
        // Flashes: each time slot of 1/rate s may hold one, decaying quickly.
        let rate = fin(p.f("rate"), 4.0).clamp(0.0, 60.0) as f32;
        if rate > 0.0 {
            let slot = (t * rate).floor();
            for back in 0..3 {
                let sl = slot - back as f32;
                let hh = hash2(sl as i64 as u32, 0xf1a5, seed);
                let t0 = (sl + unit(hh)) / rate;
                let age = t - t0;
                if !(0.0..0.6).contains(&age) {
                    continue;
                }
                let k = (-age * 9.0).exp() * bright * 3.0;
                let (cx, cy) = (unit(hash32(hh)) * wf, unit(hash32(hh ^ 3)) * hf);
                let r = size * 3.0;
                lights.push((cx, cy, r, [1.0, 0.97, 0.92], k));
            }
        }
    } else {
        let n = fin(p.f("count"), 40.0).clamp(0.0, 2000.0) as u32;
        let drift = fin(p.f("drift"), 20.0).max(0.0) as f32 * s;
        for i in 0..n {
            let hh = hash2(i, 0xb0ce, seed);
            let r = size * (0.5 + 0.5 * unit(hash32(hh ^ 1)));
            let dir = unit(hash32(hh ^ 2)) * std::f32::consts::TAU;
            let (pad_w, pad_h) = (wf + 2.0 * r, hf + 2.0 * r);
            let cx = (unit(hh) * pad_w + dir.cos() * drift * t).rem_euclid(pad_w) - r;
            let cy = (unit(hash32(hh ^ 3)) * pad_h + dir.sin() * drift * t).rem_euclid(pad_h) - r;
            let breathe = 0.6 + 0.4 * sin_turns(t * 0.2 * (0.5 + unit(hash32(hh ^ 4))) + unit(hash32(hh ^ 5))).abs();
            let m = unit(hash32(hh ^ 6));
            let col = [0, 1, 2].map(|c| (c1[c] + (c2[c] - c1[c]) * m) * bright * breathe * 0.5);
            let turn = unit(hash32(hh ^ 7));
            lights.push((cx, cy, r, col, turn));
        }
    }
    let mut light = vec![[0.0f32; 3]; w * h];
    par::rows(&mut light, w, |by, band| {
        let end = by + band.len() / w;
        for &(cx, cy, r, col, k) in &lights {
            let (x0, x1) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil().max(0.0) as usize).min(w));
            let (y0, y1) = ((cy - r).floor().max(0.0) as usize, ((cy + r).ceil().max(0.0) as usize).min(h));
            for y in y0.max(by)..y1.min(end) {
                for x in x0..x1 {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    let d = (dx * dx + dy * dy).sqrt() / r;
                    let v = if flashes {
                        k * ((-d * d * 40.0).exp() * 3.0 + (-d * d * 4.0).exp() * 0.6)
                    } else {
                        // Round discs don't use the angle.
                        disc(d, if blades >= 3 { dy.atan2(dx) - k } else { 0.0 }, blades, 0.08)
                    };
                    if v > 0.0
                        && let Some(o) = band.get_mut((y - by) * w + x)
                    {
                        for c in 0..3 {
                            o[c] += v * col[c];
                        }
                    }
                }
            }
        }
    });
    let only = p.e("output") == 1;
    par::each(frame.pixels, |i, px| {
        let l = light[i];
        let a = l[0].max(l[1]).max(l[2]).clamp(0.0, 1.0);
        if only {
            *px = [l[0], l[1], l[2], a];
        } else {
            for c in 0..3 {
                px[c] += l[c];
            }
            px[3] = px[3].max(a);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
