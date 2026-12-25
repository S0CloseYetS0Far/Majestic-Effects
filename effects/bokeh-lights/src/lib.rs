//! # M_BokehLights
//!
//! * **Bokeh**: *Count* out-of-focus lights: soft discs (or *Blades*-sided shapes) of 50–100 %
//!   of *Size*, slightly brighter at the rim like real lens bokeh, drifting at *Drift* px/s
//!   (wrapping around the frame) and slowly breathing. Coloured between *Color 1* and
//!   *Color 2*.
//! * **Flashbulbs**: camera flashes popping at random places, *Rate* per second: each a hot
//!   white core with a wide glow that dies away within a fraction of a second.
//!
//! The lights can vary in size, colour and brightness, flicker, wander, breathe in size, take
//! the picture's colour, and carry coloured fringes and lens dirt.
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

use majestic_core::fast::{self, sin_turns};
use majestic_core::finish::hue_sat;
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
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
    slider("varySize", "Vary Size %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("varyHue", "Vary Hue %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varySat", "Vary Saturation %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varyBright", "Vary Brightness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("relHeight", "Relative Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("softness", "Edge Softness %", 8.0, 0.1, 100.0, 0.5, 100.0, 1),
    slider("rim", "Rim Brightness %", 100.0, -200.0, 1000.0, -100.0, 400.0, 0),
    slider("roundness", "Blade Roundness %", 0.0, -100.0, 100.0, 0.0, 100.0, 0),
    angle("shapeTurn", "Rotate Shape", 0.0),
    slider("fringe", "Color Fringe %", 0.0, -50.0, 50.0, -20.0, 20.0, 1),
    slider("lensNoise", "Lens Noise %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseFreq", "Noise Frequency", 20.0, 0.1, 500.0, 1.0, 100.0, 1),
    slider("flicker", "Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerSpeed", "Flicker Speed", 2.0, 0.0, 60.0, 0.0, 20.0, 1),
    slider("flickerRandom", "Flicker Randomness %", 70.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Pixels and changes per second.
    slider("wander", "Wander", 0.0, 0.0, 4000.0, 0.0, 300.0, 1),
    slider("wanderSpeed", "Wander Speed", 0.2, 0.0, 60.0, 0.0, 4.0, 2),
    slider("pulse", "Size Drift %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("pulseSpeed", "Size Drift Speed", 0.1, 0.0, 60.0, 0.0, 4.0, 2),
    slider("shiftX", "Shift Speed X", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("shiftY", "Shift Speed Y", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("sourceColor", "Use Source Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Percent of the frame width.
    slider("sourceSmooth", "Source Color Smoothing %", 4.0, 0.0, 100.0, 0.0, 20.0, 1),
    color("flashColor", "Flash Color", [1.0, 0.97, 0.92, 1.0]),
    slider("flashDecay", "Flash Decay Speed", 9.0, 0.0, 100.0, 1.0, 40.0, 1),
    slider("hold", "Flash Hold Frames", 0.0, 0.0, 100.0, 0.0, 12.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 }>(&[OWN, &[BLEND], LIGHT]);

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
    shaped(d, a, blades, soft, 0.0, 0.35)
}

/// [`disc`] with the blades rounded off by `round` (1 = a circle) and `rim` extra brightness at
/// the edge.
fn shaped(d: f32, a: f32, blades: u32, soft: f32, round: f32, rim: f32) -> f32 {
    let d = if blades >= 3 {
        let seg = std::f32::consts::TAU / blades as f32;
        let t = a.rem_euclid(seg) - seg / 2.0;
        let side = d * t.cos() / (seg / 2.0).cos();
        side + (d - side) * round
    } else {
        d
    };
    let edge = ((1.0 - d) / soft.max(1e-3)).clamp(0.0, 1.0);
    let rim = 1.0 + rim * (1.0 - ((1.0 - d) / 0.15).clamp(0.0, 1.0));
    (edge * rim).max(0.0)
}

/// Smooth noise in about −1…1 over time for light `i`.
fn walk(g: &Gradient, t: f32, i: u32, lane: f32) -> f32 {
    g.at(t, i as f32 * 0.73 + 0.37, lane) * 1.6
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
    let pct = |id: &str| (p.f(id) / 100.0) as f32;
    let (vary_size, vary_bright, squash) = (pct("varySize"), pct("varyBright"), 1.0 / pct("relHeight"));
    let height = pct("relHeight");
    let g = Gradient::new(seed ^ 0xb0);
    let flicker = pct("flicker");
    let flicker_t = t * p.f("flickerSpeed") as f32;
    let flicker_random = pct("flickerRandom");
    let flick = |i: u32| {
        if flicker <= 0.0 {
            return 1.0;
        }
        let phase = unit(hash2(i, 0xf11c, seed));
        let beat = sin_turns(flicker_t + phase);
        let noise = walk(&g, flicker_t * 2.0, i, 7.3).clamp(-1.0, 1.0);
        1.0 - flicker * (0.5 + 0.5 * (beat + (noise - beat) * flicker_random)).clamp(0.0, 1.0)
    };
    if flashes {
        let fc = p.color("flashColor");
        let decay = p.f("flashDecay") as f32;
        let hold = p.f("hold") as f32 / 24.0;
        let t = if hold > 0.0 { (t / hold).floor() * hold } else { t };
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
                let k = (-age * decay).exp() * bright * 3.0 * (1.0 - vary_bright * unit(hash32(hh ^ 11))) * flick(back);
                let (cx, cy) = (unit(hash32(hh)) * wf, unit(hash32(hh ^ 3)) * hf);
                let r = size * 3.0;
                lights.push((cx, cy, r, [fc[0], fc[1], fc[2]], k));
            }
        }
    } else {
        let n = fin(p.f("count"), 40.0).clamp(0.0, 2000.0) as u32;
        let drift = fin(p.f("drift"), 20.0).max(0.0) as f32 * s;
        for i in 0..n {
            let hh = hash2(i, 0xb0ce, seed);
            let mut r = size * fast::max(1.0 - 0.5 * vary_size * (1.0 - unit(hash32(hh ^ 1))), 0.02);
            if pct("pulse") > 0.0 {
                r *= fast::max(1.0 + pct("pulse") * walk(&g, t * p.f("pulseSpeed") as f32, i, 3.1), 0.05);
            }
            let dir = unit(hash32(hh ^ 2)) * std::f32::consts::TAU;
            let (pad_w, pad_h) = (wf + 2.0 * r, hf + 2.0 * r);
            let mut cx = (unit(hh) * pad_w + (dir.cos() * drift + p.f("shiftX") as f32 * s) * t).rem_euclid(pad_w) - r;
            let mut cy = (unit(hash32(hh ^ 3)) * pad_h + (dir.sin() * drift + p.f("shiftY") as f32 * s) * t).rem_euclid(pad_h) - r;
            let wander = p.f("wander") as f32 * s;
            if wander > 0.0 {
                let wt = t * p.f("wanderSpeed") as f32;
                cx += wander * walk(&g, wt, i, 11.9);
                cy += wander * walk(&g, wt, i, 19.3);
            }
            let breathe = 0.6 + 0.4 * sin_turns(t * 0.2 * (0.5 + unit(hash32(hh ^ 4))) + unit(hash32(hh ^ 5))).abs();
            let m = unit(hash32(hh ^ 6));
            let mut col = [0, 1, 2].map(|c| c1[c] + (c2[c] - c1[c]) * m);
            let (vh, vs) = (pct("varyHue"), pct("varySat"));
            if vh > 0.0 || vs > 0.0 {
                let turn = f64::from((unit(hash32(hh ^ 8)) - 0.5) * vh) * 360.0;
                let sat = 1.0 + (unit(hash32(hh ^ 9)) * 2.0 - 1.0) * vs;
                col = hue_sat(turn, sat).map(|row| fast::max(row[0] * col[0] + row[1] * col[1] + row[2] * col[2], 0.0));
            }
            let from_source = pct("sourceColor");
            if from_source > 0.0 {
                let under = around(frame.pixels, w, h, cx, cy, pct("sourceSmooth") * wf);
                col = [0, 1, 2].map(|c| col[c] + (under[c] - col[c]) * from_source);
            }
            let k = bright * breathe * 0.5 * (1.0 - vary_bright * unit(hash32(hh ^ 10))) * flick(i);
            let col = col.map(|v| v * k);
            let turn = unit(hash32(hh ^ 7)) + (p.f("shapeTurn") / 360.0) as f32 * std::f32::consts::TAU;
            lights.push((cx, cy, r, col, turn));
        }
    }
    let soft = pct("softness");
    let (rim, round) = (0.35 * pct("rim"), pct("roundness"));
    let fringe = pct("fringe");
    let radii = [1.0 + fringe, 1.0, 1.0 - fringe].map(|v| fast::max(v, 0.05));
    let grain = pct("lensNoise");
    let grain_freq = p.f("noiseFreq") as f32 / wf;
    let widest = 1.0 + fringe.abs();
    let plain = !flashes && fringe == 0.0 && grain == 0.0 && height == 1.0 && soft == 0.08 && round == 0.0 && rim == 0.35;
    let mut light = vec![[0.0f32; 3]; w * h];
    par::rows(&mut light, w, |by, band| {
        let end = by + band.len() / w;
        for &(cx, cy, r, col, k) in &lights {
            let (rx, ry) = (r * widest, r * widest * height);
            let (x0, x1) = ((cx - rx).floor().max(0.0) as usize, ((cx + rx).ceil().max(0.0) as usize).min(w));
            let (y0, y1) = ((cy - ry).floor().max(0.0) as usize, ((cy + ry).ceil().max(0.0) as usize).min(h));
            for y in y0.max(by)..y1.min(end) {
                for x in x0..x1 {
                    if plain {
                        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                        let d = (dx * dx + dy * dy).sqrt() / r;
                        // Round discs don't use the angle.
                        let v = disc(d, if blades >= 3 { dy.atan2(dx) - k } else { 0.0 }, blades, 0.08);
                        if v > 0.0
                            && let Some(o) = band.get_mut((y - by) * w + x)
                        {
                            for c in 0..3 {
                                o[c] += v * col[c];
                            }
                        }
                        continue;
                    }
                    let (dx, dy) = (x as f32 + 0.5 - cx, (y as f32 + 0.5 - cy) * squash);
                    let d = (dx * dx + dy * dy).sqrt() / r;
                    let mut v = if flashes {
                        [k * ((-d * d * 40.0).exp() * 3.0 + (-d * d * 4.0).exp() * 0.6); 3]
                    } else {
                        // Round discs don't use the angle.
                        let a = if blades >= 3 { dy.atan2(dx) - k } else { 0.0 };
                        if fringe == 0.0 {
                            [shaped(d, a, blades, soft, round, rim); 3]
                        } else {
                            radii.map(|q| shaped(d / q, a, blades, soft, round, rim))
                        }
                    };
                    if v[0] > 0.0 || v[1] > 0.0 || v[2] > 0.0 {
                        if grain > 0.0 {
                            let n = g.at((x as f32 + 0.5) * grain_freq, (y as f32 + 0.5) * grain_freq, 0.5);
                            v = v.map(|v| v * fast::max(1.0 + grain * n, 0.0));
                        }
                        if let Some(o) = band.get_mut((y - by) * w + x) {
                            for c in 0..3 {
                                o[c] += v[c] * col[c];
                            }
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

/// The picture's average colour within `reach` pixels of (`x`, `y`), from up to 5 × 5 samples.
fn around(px: &[majestic_core::Px], w: usize, h: usize, x: f32, y: f32, reach: f32) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for j in 0..25 {
        let at = |o: i32, v: f32, n: usize| (v + reach * o as f32 / 2.0).clamp(0.0, n.saturating_sub(1) as f32) as usize;
        if let Some(q) = px.get(at(j / 5 - 2, y, h) * w + at(j % 5 - 2, x, w)) {
            for c in 0..3 {
                sum[c] += q[c] / 25.0;
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests;
