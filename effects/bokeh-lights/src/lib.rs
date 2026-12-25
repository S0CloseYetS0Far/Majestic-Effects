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
//! Only the soft edge of a disc is worked out pixel by pixel (its flat middle is filled as a
//! run), and big soft lights are drawn on a smaller copy. Added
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
use majestic_core::fill::{coarse_field, grid_step};
use majestic_core::pyramid::up2;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    popup("mode", "Lights", &["Bokeh", "Flashbulbs"], 0),
    slider("count", "Count", 30.0, 0.0, 2000.0, 0.0, 200.0, 0),
    slider("size", "Size", 150.0, 2.0, 2000.0, 5.0, 300.0, 1),
    slider("blades", "Blades (0 = round)", 7.0, 0.0, 12.0, 0.0, 9.0, 0),
    slider("drift", "Drift", 20.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("rate", "Rate (flashes/s)", 2.0, 0.0, 60.0, 0.0, 20.0, 1),
    slider("brightness", "Brightness %", 60.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color1", "Color 1", [1.0, 1.0, 0.3, 1.0]),
    color("color2", "Color 2", [1.0, 1.0, 0.3, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Lights Only"], 0),
    slider("varySize", "Vary Size %", 40.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("varyHue", "Vary Hue %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varySat", "Vary Saturation %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varyBright", "Vary Brightness %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("relHeight", "Relative Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("softness", "Edge Softness %", 1.0, 0.1, 100.0, 0.5, 100.0, 1),
    slider("rim", "Rim Brightness %", 100.0, -200.0, 1000.0, -100.0, 400.0, 0),
    slider("roundness", "Blade Roundness %", 30.0, -100.0, 100.0, 0.0, 100.0, 0),
    angle("shapeTurn", "Rotate Shape", 0.0),
    slider("fringe", "Color Fringe %", 5.0, -50.0, 50.0, -20.0, 20.0, 1),
    slider("lensNoise", "Lens Noise %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseFreq", "Noise Frequency", 20.0, 0.1, 500.0, 1.0, 100.0, 1),
    slider("flicker", "Flicker %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerSpeed", "Flicker Speed", 0.5, 0.0, 60.0, 0.0, 20.0, 1),
    slider("flickerRandom", "Flicker Randomness %", 70.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Pixels and changes per second.
    slider("wander", "Wander", 0.0, 0.0, 4000.0, 0.0, 300.0, 1),
    slider("wanderSpeed", "Wander Speed", 0.2, 0.0, 60.0, 0.0, 4.0, 2),
    slider("pulse", "Size Drift %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("pulseSpeed", "Size Drift Speed", 0.1, 0.0, 60.0, 0.0, 4.0, 2),
    slider("shiftX", "Shift Speed X", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("shiftY", "Shift Speed Y", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("sourceColor", "Use Source Color %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Percent of the frame width.
    slider("sourceSmooth", "Source Color Smoothing %", 4.0, 0.0, 100.0, 0.0, 20.0, 1),
    color("flashColor", "Flash Color", [1.0, 0.97, 0.92, 1.0]),
    slider("flashDecay", "Flash Decay Speed", 9.0, 0.0, 100.0, 1.0, 40.0, 1),
    slider("hold", "Flash Hold Frames", 1.0, 0.0, 100.0, 0.0, 12.0, 0),
    // Pixels.
    slider("startX", "Shift Start X", 0.0, -20000.0, 20000.0, -500.0, 500.0, 1),
    slider("startY", "Shift Start Y", 0.0, -20000.0, 20000.0, -500.0, 500.0, 1),
    slider("noiseWidth", "Noise Width %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    slider("wanderRough", "Wander Roughness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flashGamma", "Flash Gamma", 1.0, 0.1, 10.0, 0.3, 3.0, 2),
    slider("flashRandom", "Flash Timing Randomness %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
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
    profile(d, soft, rim)
}

/// The brightness across a disc whose rim is at `d` = 1.
#[inline(always)]
fn profile(d: f32, soft: f32, rim: f32) -> f32 {
    let edge = fast::clamp((1.0 - d) / fast::max(soft, 1e-3), 0.0, 1.0);
    let rim = 1.0 + rim * (1.0 - fast::clamp((1.0 - d) / 0.15, 0.0, 1.0));
    fast::max(edge * rim, 0.0)
}

/// Smooth noise in about −1…1 over time for light `i`.
fn walk(g: &Gradient, t: f32, i: u32, lane: f32) -> f32 {
    g.at(t, i as f32 * 0.73 + 0.37, lane) * 1.6
}

/// Centre x and y, radius, colour and the flash strength or the disc's turn.
type Light = (f32, f32, f32, [f32; 3], f32);

/// What all the lights have in common.
struct Look {
    flashes: bool,
    blades: u32,
    soft: f32,
    round: f32,
    rim: f32,
    radii: [f32; 3],
    height: f32,
    squash: f32,
    gamma: f32,
}

/// Adds one light to the rows from `by` of a buffer `w` wide: edge pixels into `band`, the
/// flat middle of a disc as a start and stop in `runs`.
fn draw_one(band: &mut [majestic_core::Px], runs: &mut [[f32; 3]], w: usize, by: usize, (cx, cy, r, col, k): Light, look: &Look) {
    let &Look { flashes, blades, soft, round, rim, radii, height, squash, gamma } = look;
    let end = by + band.len() / w;
    let wide = fast::max(radii[0], radii[2]);
    let narrow = fast::min(radii[0], radii[2]);
    let outer = r * if flashes { fast::max(gamma.sqrt(), 1.0) } else { wide };
    // Inside this radius a disc is exactly 1 whatever its shape.
    let inner = if flashes {
        0.0
    } else {
        let side = if blades >= 3 {
            let c = (std::f32::consts::PI / blades as f32).cos();
            1.0 / (1.0 / c + (1.0 / c - 1.0) * fast::clamp(-round, 0.0, 1.0))
        } else {
            1.0
        };
        let edge = fast::max(soft, if rim != 0.0 { 0.15 } else { 0.0 });
        r * fast::max(1.0 - edge, 0.0) * side * narrow
    };
    let at = |v: f32, n: usize| (fast::max(v, 0.0) as usize).min(n);
    let (y0, y1) = (at((cy - outer * height).floor(), usize::MAX), at((cy + outer * height).ceil(), usize::MAX));
    let inv = 1.0 / r;
    // A polygon's distance is the largest of the distances past its sides' directions: no
    // angle needs working out per pixel.
    let sides = if flashes || blades < 3 { 0 } else { blades.min(12) as usize };
    let mut normals = [[0.0f32; 2]; 12];
    let seg = std::f32::consts::TAU / blades.max(3) as f32;
    let flat_side = 1.0 / (seg / 2.0).cos();
    for (i, n) in normals.iter_mut().take(sides).enumerate() {
        let (sin, cos) = (k + seg * (i as f32 + 0.5)).sin_cos();
        *n = [cos * flat_side, sin * flat_side];
    }
    for y in y0.max(by)..y1.min(end) {
        let dy = (y as f32 + 0.5 - cy) * squash;
        // A flash covers its square; a disc only its circle.
        let half = if flashes { outer } else { fast::max(outer * outer - dy * dy, 0.0).sqrt() };
        if half <= 0.0 {
            continue;
        }
        let (x0, x1) = (at((cx - half).floor(), w), at((cx + half).ceil(), w));
        let (mut a, mut b) = (x1, x1);
        if !runs.is_empty() && dy.abs() < inner {
            let flat = (inner * inner - dy * dy).sqrt();
            a = at((cx - flat - 0.5).ceil(), w).max(x0).min(x1);
            b = at((cx + flat - 0.5).floor() + 1.0, w).max(a).min(x1);
            let base = (y - by) * (w + 1);
            if a < b
                && let Some(run) = runs.get_mut(base..base + w + 1)
            {
                for c in 0..3 {
                    run[a][c] += col[c];
                    run[b][c] -= col[c];
                }
            }
        }
        let Some(row) = band.get_mut((y - by) * w..(y - by + 1) * w) else { continue };
        for (from, to) in [(x0, a), (b, x1)] {
        for x in from..to {
            let dx = x as f32 + 0.5 - cx;
            let d = (dx * dx + dy * dy).sqrt() * inv;
            let v = if flashes {
                let e = d * d / gamma;
                [k * ((-e * 40.0).exp() * 3.0 + (-e * 4.0).exp() * 0.6); 3]
            } else {
                let d = if sides == 0 {
                    d
                } else {
                    let mut side = f32::MIN;
                    for n in normals.iter().take(sides) {
                        side = fast::max(side, dx * n[0] + dy * n[1]);
                    }
                    let side = side * inv;
                    side + (d - side) * round
                };
                if radii[0] == radii[2] { [profile(d, soft, rim); 3] } else { radii.map(|q| profile(d / q, soft, rim)) }
            };
            if let Some(o) = row.get_mut(x) {
                for c in 0..3 {
                    o[c] += v[c] * col[c];
                }
            }
        }
        }
    }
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
                let t0 = (sl + unit(hh) * pct("flashRandom")) / rate;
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
        // Read once: a lookup by name for each light would cost more than drawing it.
        let (pulse, pulse_t) = (pct("pulse"), t * p.f("pulseSpeed") as f32);
        let shift = ["shiftX", "shiftY"].map(|id| p.f(id) as f32 * s);
        let start = ["startX", "startY"].map(|id| p.f(id) as f32 * s);
        let (wander, wander_t, rough) = (p.f("wander") as f32 * s, t * p.f("wanderSpeed") as f32, 0.5 * pct("wanderRough"));
        let (vh, vs) = (pct("varyHue"), pct("varySat"));
        let (from_source, smooth) = (pct("sourceColor"), pct("sourceSmooth") * wf);
        let shape_turn = (p.f("shapeTurn") / 360.0) as f32 * std::f32::consts::TAU;
        for i in 0..n {
            let hh = hash2(i, 0xb0ce, seed);
            let mut r = size * fast::max(1.0 - 0.5 * vary_size * (1.0 - unit(hash32(hh ^ 1))), 0.02);
            if pulse > 0.0 {
                r *= fast::max(1.0 + pulse * walk(&g, pulse_t, i, 3.1), 0.05);
            }
            let dir = unit(hash32(hh ^ 2)) * std::f32::consts::TAU;
            let (pad_w, pad_h) = (wf + 2.0 * r, hf + 2.0 * r);
            let mut cx = (unit(hh) * pad_w + (dir.cos() * drift + shift[0]) * t + start[0]).rem_euclid(pad_w) - r;
            let mut cy = (unit(hash32(hh ^ 3)) * pad_h + (dir.sin() * drift + shift[1]) * t + start[1]).rem_euclid(pad_h) - r;
            if wander > 0.0 {
                let path = |lane: f32| walk(&g, wander_t, i, lane) + if rough > 0.0 { rough * walk(&g, wander_t * 3.1, i, lane + 2.7) } else { 0.0 };
                cx += wander * path(11.9);
                cy += wander * path(19.3);
            }
            let breathe = 0.6 + 0.4 * sin_turns(t * 0.2 * (0.5 + unit(hash32(hh ^ 4))) + unit(hash32(hh ^ 5))).abs();
            let m = unit(hash32(hh ^ 6));
            let mut col = [0, 1, 2].map(|c| c1[c] + (c2[c] - c1[c]) * m);
            if vh > 0.0 || vs > 0.0 {
                let turn = f64::from((unit(hash32(hh ^ 8)) - 0.5) * vh) * 360.0;
                let sat = 1.0 + (unit(hash32(hh ^ 9)) * 2.0 - 1.0) * vs;
                col = hue_sat(turn, sat).map(|row| fast::max(row[0] * col[0] + row[1] * col[1] + row[2] * col[2], 0.0));
            }
            if from_source > 0.0 {
                let under = around(frame.pixels, w, h, cx, cy, smooth);
                col = [0, 1, 2].map(|c| col[c] + (under[c] - col[c]) * from_source);
            }
            let k = bright * breathe * 0.5 * (1.0 - vary_bright * unit(hash32(hh ^ 10))) * flick(i);
            let col = col.map(|v| v * k);
            let turn = unit(hash32(hh ^ 7)) + shape_turn;
            lights.push((cx, cy, r, col, turn));
        }
    }
    let soft = pct("softness");
    let (rim, round) = (0.35 * pct("rim"), pct("roundness"));
    let fringe = pct("fringe");
    let radii = [1.0 + fringe, 1.0, 1.0 - fringe].map(|v| fast::max(v, 0.05));
    let grain = pct("lensNoise");
    let grain_freq = p.f("noiseFreq") as f32 / wf;
    let gamma = fast::clamp(p.f("flashGamma") as f32, 0.1, 10.0);
    let look = Look { flashes, blades, soft, round, rim, radii, height, squash, gamma };
    // Big soft lights are drawn on a smaller copy: their edge is still 4 or more of its pixels.
    let level = |r: f32| {
        // A flash is soft throughout; a disc only as wide as its edge ramp.
        let edge = if flashes { r / 9.0 * gamma.sqrt() } else { r * fast::clamp(soft, 0.0, 0.15) } * fast::min(height, 1.0);
        let mut l = 0u32;
        while l < 4 && edge >= (4u32 << l) as f32 && (w >> (l + 1)) >= 8 && (h >> (l + 1)) >= 8 {
            l += 1;
        }
        l
    };
    // Very many very big lights pile up into one glow: then each is drawn coarser still, so that
    // the frame stays within the host's time limit.
    let edge_pixels = |more: u32| {
        lights.iter().map(|q| fast::min(4.0 * q.2 * q.2, wf * hf) * 0.4 / (1u32 << (2 * (level(q.2) + more).min(4))) as f32).sum::<f32>()
    };
    // (That limit grows with the frame.)
    let most = fast::min(24e6, 0.09e6 + 36.0 * wf * hf);
    let mut more = 0;
    while more < 4 && edge_pixels(more) > most {
        more += 1;
    }
    // The smaller copy costs a full-frame enlargement: only worth it when there is much to save.
    let small_pays = more > 0 || lights.iter().map(|q| fast::min(4.0 * q.2 * q.2, wf * hf) * 0.4).sum::<f32>() > 6e6;
    let level = |r: f32| {
        let mut l = if small_pays { (level(r) + more).min(4) } else { 0 };
        while l > 0 && ((w >> l) < 8 || (h >> l) < 8 || r < (4u32 << l) as f32) {
            l -= 1;
        }
        l
    };
    let top = lights.iter().map(|l| level(l.2)).max().unwrap_or(0);
    let mut canvas = Image::new(w.div_ceil(1 << top), h.div_ceil(1 << top));
    for l in (0..=top).rev() {
        if l < top {
            canvas = up2(&canvas, w.div_ceil(1 << l), h.div_ceil(1 << l));
        }
        let down = 1.0 / (1u32 << l) as f32;
        let here: Vec<Light> = lights
            .iter()
            .filter(|q| level(q.2) == l)
            .map(|&(cx, cy, r, col, k)| (cx * down, cy * down, r * down, col, k))
            .collect();
        if here.is_empty() {
            continue;
        }
        let bw = canvas.width;
        par::rows(&mut canvas.data, bw, |by, band| {
            // Where each row's flat runs start and stop; summed up at the end.
            // Small discs are simply drawn whole: finding their runs would cost more.
            let big = !flashes && here.iter().any(|l| l.2 > 80.0);
            let mut runs = vec![[0.0f32; 3]; if big { (bw + 1) * (band.len() / bw) } else { 0 }];
            for &light in &here {
                draw_one(band, &mut runs, bw, by, light, &look);
            }
            for (row, run) in band.chunks_exact_mut(bw).zip(runs.chunks_exact(bw + 1)) {
                if run.iter().all(|d| *d == [0.0; 3]) {
                    continue;
                }
                let mut sum = [0.0f32; 3];
                for (o, d) in row.iter_mut().zip(run) {
                    for c in 0..3 {
                        sum[c] += d[c];
                        o[c] += fast::max(sum[c], 0.0);
                    }
                }
            }
        });
    }
    // Lens dirt dims and lifts all the light at a pixel alike.
    if grain > 0.0 && !lights.is_empty() {
        let fx = grain_freq * 100.0 / fast::clamp(p.f("noiseWidth") as f32, 1.0, 1000.0);
        let step = grid_step(1.0 / fast::max(fast::max(fx, grain_freq), 1e-9));
        let dirt = coarse_field(w, h, step, |x, y| [fast::max(1.0 + grain * g.at(x * fx, y * grain_freq, 0.5), 0.0); 4]);
        par::each(&mut canvas.data, |i, v| {
            let k = dirt[i][0];
            for c in v.iter_mut() {
                *c *= k;
            }
        });
    }
    let light = canvas.data;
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
