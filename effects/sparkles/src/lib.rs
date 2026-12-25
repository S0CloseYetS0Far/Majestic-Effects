//! # M_Sparkles
//!
//! Twinkling star sparkles. *Count* sparkles are scattered with a seeded hash, either anywhere
//! on the layer or only where the picture is brighter than *Threshold* (*Emit From*: Bright
//! Areas puts them on highlights, chrome and water). Each one:
//!
//! * has its own size (40–100 % of *Size*), turn, twinkle rate (50–150 % of *Twinkle Speed*)
//!   and phase, so they never blink together;
//! * shines `max(0, sin(2π(rate·t + phase)))³`: short flashes with dark pauses;
//! * is drawn as a soft core plus *Spikes* thin rays `(1 − d/R)² · exp(−(across/w)²)`;
//! * is *Color*, or with *Color Variety* a random hue around it.
//!
//! *Axis Star* replaces the randomly turned spikes by an eight-pointed star with its own
//! length and strength per direction; red, green and blue can have their own sizes, and the
//! whole field can move.
//!
//! Added over the layer (or alone with *Output*).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    slider("count", "Count", 120.0, 0.0, 5000.0, 0.0, 600.0, 0),
    slider("size", "Size", 16.0, 1.0, 1000.0, 2.0, 120.0, 1),
    slider("spikes", "Spikes", 4.0, 0.0, 12.0, 0.0, 8.0, 0),
    slider("speed", "Twinkle Speed", 1.5, 0.0, 30.0, 0.0, 6.0, 2),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [1.0, 0.95, 0.8, 1.0]),
    slider("variety", "Color Variety %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("emit", "Emit From", &["Everywhere", "Bright Areas"], 0),
    slider("threshold", "Threshold %", 70.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Sparkles Only"], 0),
    popup("layout", "Spike Layout", &["Random Turn", "Axis Star"], 0),
    angle("spikeTurn", "Rotate Spikes", 0.0),
    slider("brightX", "Brightness Horizontal %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightY", "Brightness Vertical %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightD1", "Brightness Diagonal 1 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightD2", "Brightness Diagonal 2 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeX", "Size Horizontal %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeY", "Size Vertical %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeD1", "Size Diagonal 1 %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeD2", "Size Diagonal 2 %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeRed", "Size Red %", 100.0, 1.0, 400.0, 10.0, 200.0, 0),
    slider("sizeGreen", "Size Green %", 100.0, 1.0, 400.0, 10.0, 200.0, 0),
    slider("sizeBlue", "Size Blue %", 100.0, 1.0, 400.0, 10.0, 200.0, 0),
    // Pixels per second.
    slider("moveX", "Move Speed X", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("moveY", "Move Speed Y", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 }>(&[OWN, &[BLEND], LIGHT]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.sparkles",
    name: "M_Sparkles",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Twinkling star sparkles anywhere or on the bright areas: size, spikes, twinkle speed, colour and colour variety.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A hue on the colour wheel (0–1) as RGB.
pub fn hue(h: f32) -> [f32; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let x = 1.0 - (h6 % 2.0 - 1.0).abs();
    match h6 as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        4 => [x, 0.0, 1.0],
        _ => [1.0, 0.0, x],
    }
}

/// How bright a sparkle with this rate and phase is at time `t`.
pub fn twinkle(rate: f32, phase: f32, t: f32) -> f32 {
    sin_turns(rate * t + phase).max(0.0).powi(3)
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
    let count = fin(p.f("count"), 120.0).clamp(0.0, 5000.0) as u32;
    let size = (fin(p.f("size"), 16.0).max(1.0) as f32) * s;
    let spikes = fin(p.f("spikes"), 4.0).clamp(0.0, 12.0).round() as u32;
    let speed = fin(p.f("speed"), 1.5).clamp(0.0, 30.0) as f32;
    let bright = (fin(p.f("brightness"), 100.0).max(0.0) / 100.0) as f32;
    let col = p.color("color");
    let variety = (fin(p.f("variety"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let bright_only = p.e("emit") == 1;
    let thr = (fin(p.f("threshold"), 70.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let t = fin(time, 0.0) as f32;
    let (wf, hf) = (w as f32, h as f32);
    let pct = |id: &str| (p.f(id) / 100.0) as f32;
    let axis = p.e("layout") == 1;
    let turned = (p.f("spikeTurn") / 360.0).rem_euclid(1.0) as f32;
    let shift = [p.f("moveX") as f32 * s * t, p.f("moveY") as f32 * s * t];
    // Axis Star: horizontal, vertical and the two diagonals, each with its own length and strength.
    let star: [(f32, f32, f32); 4] = [(0.0, pct("sizeX"), pct("brightX")), (0.25, pct("sizeY"), pct("brightY")), (0.125, pct("sizeD1"), pct("brightD1")), (0.375, pct("sizeD2"), pct("brightD2"))];
    let channels = ["sizeRed", "sizeGreen", "sizeBlue"].map(pct);
    let even = channels[0] == channels[1] && channels[1] == channels[2];
    let widest = channels[0].max(channels[1]).max(channels[2]) * if axis { star.iter().fold(1.0f32, |m, a| m.max(a.1)) } else { 1.0 };
    let lum = |x: f32, y: f32| -> f32 {
        let (xi, yi) = ((x as usize).min(w - 1), (y as usize).min(h - 1));
        frame.pixels.get(yi * w + xi).map_or(0.0, |q| {
            if q[3] <= 1e-6 { 0.0 } else { (LUMA_709[0] * q[0] + LUMA_709[1] * q[1] + LUMA_709[2] * q[2]) / q[3] }
        })
    };
    // The sparkles to draw: centre, radius, brightness, colour, spike directions.
    let mut sparkles = Vec::new();
    for i in 0..count {
        let id = hash2(i, 0x5a, seed);
        // Position: for Bright Areas, the first of 8 tries that lands on a highlight.
        let mut pos = None;
        for k in 0..if bright_only { 8 } else { 1 } {
            let hk = hash2(id, k, 0x91);
            let c = [unit(hk) * wf, unit(hash32(hk)) * hf];
            if !bright_only || lum(c[0], c[1]) >= thr {
                pos = Some(c);
                break;
            }
        }
        let Some([mut cx, mut cy]) = pos else { continue };
        if shift != [0.0; 2] {
            (cx, cy) = ((cx + shift[0]).rem_euclid(wf), (cy + shift[1]).rem_euclid(hf));
        }
        let rate = speed * (0.5 + unit(hash32(id ^ 1)));
        let k = twinkle(rate, unit(hash32(id ^ 2)), t) * bright;
        if k <= 1e-4 {
            continue;
        }
        let r = size * (0.4 + 0.6 * unit(hash32(id ^ 3)));
        let turn = unit(hash32(id ^ 4)) * 0.25;
        let c = if variety > 0.0 {
            let hc = hue(unit(hash32(id ^ 5)));
            [0, 1, 2].map(|j| col[j] + (hc[j] - col[j]) * variety)
        } else {
            [col[0], col[1], col[2]]
        };
        let dir = |tt: f32, len: f32, gain: f32| (sin_turns(tt + 0.25), sin_turns(tt), len, gain);
        let dirs: Vec<(f32, f32, f32, f32)> = if axis {
            star.iter().filter(|a| a.1 > 0.0 && a.2 > 0.0).map(|a| dir(a.0 + turned, a.1, a.2)).collect()
        } else {
            (0..spikes).map(|j| dir(turn + turned + j as f32 / spikes as f32 * 0.5, 1.0, 1.0)).collect()
        };
        sparkles.push((cx, cy, r, k, c, dirs));
    }
    let mut light = vec![[0.0f32; 3]; w * h];
    par::rows(&mut light, w, |by, band| {
        let end = by + band.len() / w;
        for (cx, cy, r, k, c, dirs) in &sparkles {
            let (cx, cy, r, k) = (*cx, *cy, *r, *k);
            let core = (r * 0.12).max(0.6);
            let thin = (r * 0.04).max(0.5);
            let reach = r * widest;
            let (x0, x1) = ((cx - reach).floor().max(0.0) as usize, ((cx + reach).ceil().max(0.0) as usize).min(w));
            let (y0, y1) = ((cy - reach).floor().max(0.0) as usize, ((cy + reach).ceil().max(0.0) as usize).min(h));
            for y in y0.max(by)..y1.min(end) {
                for x in x0..x1 {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    let d2 = dx * dx + dy * dy;
                    let value = |scale: f32| {
                        let core = core * scale;
                        let mut v = (-d2 / (2.0 * core * core)).exp();
                        for d in dirs {
                            // Each direction is a ray both ways (a spike pair).
                            let along = (dx * d.0 + dy * d.1).abs();
                            let across = dx * d.1 - dy * d.0;
                            let f = (1.0 - along / (r * scale * d.2)).max(0.0);
                            v += f * f * (-(across / thin).powi(2)).exp() * 0.8 * d.3;
                        }
                        v
                    };
                    let v = if even { [value(channels[0]); 3] } else { channels.map(value) };
                    if let Some(o) = band.get_mut((y - by) * w + x) {
                        for j in 0..3 {
                            o[j] += v[j] * k * c[j];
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
            for j in 0..3 {
                px[j] += l[j];
            }
            px[3] = px[3].max(a);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
