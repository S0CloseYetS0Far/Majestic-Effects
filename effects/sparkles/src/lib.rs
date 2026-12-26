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

use majestic_core::fast::Fraction as _;
use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider, join, checkbox};
use majestic_core::pyramid::up2;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    slider("count", "Count", 120.0, 0.0, 5000.0, 0.0, 600.0, 0),
    slider("size", "Size", 16.0, 1.0, 1000.0, 2.0, 120.0, 1),
    slider("spikes", "Spikes", 4.0, 0.0, 12.0, 0.0, 8.0, 0),
    slider("speed", "Twinkle Speed", 1.5, 0.0, 30.0, 0.0, 6.0, 2),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [1.0, 1.0, 1.0, 1.0]),
    slider("variety", "Color Variety %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("emit", "Emit From", &["Everywhere", "Bright Areas"], 0),
    slider("threshold", "Threshold %", 70.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Sparkles Only"], 0),
    popup("layout", "Spike Layout", &["Random Turn", "Axis Star"], 1),
    angle("spikeTurn", "Rotate Spikes", 0.0),
    slider("brightX", "Brightness Horizontal %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightY", "Brightness Vertical %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightD1", "Brightness Diagonal 1 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightD2", "Brightness Diagonal 2 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeX", "Size Horizontal %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeY", "Size Vertical %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeD1", "Size Diagonal 1 %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeD2", "Size Diagonal 2 %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeRed", "Size Red %", 60.0, 1.0, 400.0, 10.0, 200.0, 0),
    slider("sizeGreen", "Size Green %", 80.0, 1.0, 400.0, 10.0, 200.0, 0),
    slider("sizeBlue", "Size Blue %", 100.0, 1.0, 400.0, 10.0, 200.0, 0),
    // Pixels per second.
    slider("moveX", "Move Speed X", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    slider("moveY", "Move Speed Y", 0.0, -4000.0, 4000.0, -300.0, 300.0, 1),
    // Pixels.
    slider("startX", "Shift Start X", 0.0, -20000.0, 20000.0, -500.0, 500.0, 1),
    slider("startY", "Shift Start Y", 0.0, -20000.0, 20000.0, -500.0, 500.0, 1),
    checkbox("swapDiag", "Swap Diagonals", false),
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
    let h6 = h.fraction() * 6.0;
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

/// Centre x and y, radius, brightness, colour and rays (cos, sin, length, strength).
type Sparkle = (f32, f32, f32, f32, [f32; 3], Vec<(f32, f32, f32, f32)>);

/// The range of `x` with `|a x + b| <= lim`.
fn slab(a: f32, b: f32, lim: f32) -> (f32, f32) {
    if a.abs() < 1e-6 {
        return if b.abs() <= lim { (f32::MIN, f32::MAX) } else { (f32::MAX, f32::MIN) };
    }
    let (u, v) = ((-lim - b) / a, (lim - b) / a);
    if u < v { (u, v) } else { (v, u) }
}

/// Adds one sparkle to the rows `by..end` of a buffer `w` wide. Only the pixels its core or a
/// ray lights visibly are visited.
#[allow(clippy::too_many_arguments)]
fn draw_one(band: &mut [majestic_core::Px], w: usize, by: usize, end: usize, at: [f32; 2], r: f32, (core, thin): (f32, f32), k: f32, c: [f32; 3], dirs: &[(f32, f32, f32, f32)], channels: [f32; 3], widest: f32) {
    let [cx, cy] = at;
    let col = c.map(|v| v * k);
    let strongest = col[0].abs().max(col[1].abs()).max(col[2].abs());
    // How far (in Gaussian widths, squared) light stays above half a thousandth.
    let tail = |gain: f32| (strongest * gain * 2000.0).max(1.0).ln();
    let big = channels[0].max(channels[1]).max(channels[2]);
    let reach = r * widest;
    let ends = |v: f32, n: usize| (v.max(0.0) as usize).min(n);
    let (y0, y1) = (ends((cy - reach).floor(), usize::MAX), ends((cy + reach).ceil(), usize::MAX));
    let (x0, x1) = (ends((cx - reach).floor(), w), ends((cx + reach).ceil(), w));
    let core_reach = core * big * (2.0 * tail(1.0)).sqrt();
    let inv_core = channels.map(|q| 1.0 / (2.0 * (core * q) * (core * q)));
    for y in y0.max(by)..y1.min(end) {
        let dy = y as f32 + 0.5 - cy;
        let Some(row) = band.get_mut((y - by) * w..(y - by + 1) * w) else { continue };
        let span = |lo: f32, hi: f32| (ends((cx + lo - 0.5).floor(), w).max(x0), ends((cx + hi + 0.5).ceil(), w).min(x1));
        if dy.abs() < core_reach {
            let half = (core_reach * core_reach - dy * dy).sqrt();
            let (a, b) = span(-half, half);
            for (x, o) in row.iter_mut().enumerate().take(b).skip(a) {
                let dx = x as f32 + 0.5 - cx;
                let d2 = dx * dx + dy * dy;
                for j in 0..3 {
                    o[j] += majestic_core::fast::exp(-d2 * inv_core[j]) * col[j];
                }
            }
        }
        for &(cos, sin, len, gain) in dirs {
            let across_max = thin * tail(0.8 * gain).sqrt();
            let long = r * len * big;
            let (a0, a1) = slab(sin, -dy * cos, across_max);
            let (b0, b1) = slab(cos, dy * sin, long);
            let (lo, hi) = (a0.max(b0), a1.min(b1));
            if lo > hi {
                continue;
            }
            let inv_len = channels.map(|q| 1.0 / (r * q * len));
            let inv_thin = 1.0 / thin;
            let (a, b) = span(lo, hi);
            for (x, o) in row.iter_mut().enumerate().take(b).skip(a) {
                let dx = x as f32 + 0.5 - cx;
                // Each direction is a ray both ways (a spike pair).
                let along = (dx * cos + dy * sin).abs();
                let across = (dx * sin - dy * cos) * inv_thin;
                let g = majestic_core::fast::exp(-across * across) * 0.8 * gain;
                for j in 0..3 {
                    let f = (1.0 - along * inv_len[j]).max(0.0);
                    o[j] += f * f * g * col[j];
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
    let turned = (p.f("spikeTurn") / 360.0).fraction() as f32;
    let shift = [(p.f("moveX") as f32 * t + p.f("startX") as f32) * s, (p.f("moveY") as f32 * t + p.f("startY") as f32) * s];
    // Axis Star: horizontal, vertical and the two diagonals, each with its own length and strength.
    let star: [(f32, f32, f32); 4] = [(0.0, pct("sizeX"), pct("brightX")), (0.25, pct("sizeY"), pct("brightY")), (0.125, pct("sizeD1"), pct("brightD1")), (0.375, pct("sizeD2"), pct("brightD2"))];
    // Swapped: the two diagonals trade their length and strength.
    let star = if p.b("swapDiag") { [star[0], star[1], (0.125, star[3].1, star[3].2), (0.375, star[2].1, star[2].2)] } else { star };
    let channels = ["sizeRed", "sizeGreen", "sizeBlue"].map(pct);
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
    // Big soft sparkles are drawn on a smaller copy: their rays are still 2 or more of its
    // pixels thick.
    let natural = |r: f32| {
        let mut l = 0u32;
        while l < 4 && r * 0.04 >= (4u32 << l) as f32 {
            l += 1;
        }
        l
    };
    // Thousands of huge sparkles pile up into one glare: then they are drawn coarser still, so
    // that the frame stays within the host's time limit. About the pixels they light:
    let rays = sparkles.first().map_or(0, |sp| sp.5.len()) as f32;
    let cost = |more: u32| {
        sparkles
            .iter()
            .map(|sp| {
                let long = (2.0 * sp.2 * widest).min((wf * wf + hf * hf).sqrt());
                let across = (sp.2 * 0.04).max(0.5) * 5.0;
                let down = (1u32 << (natural(sp.2) + more).min(5)) as f32;
                // The soft core, wide at large sizes, is a filled patch.
                let core = sp.2 * channels[0].max(channels[1]).max(channels[2]);
                rays * (long / down) * (across / down).max(1.0) + (core * core).min(wf * hf) / (down * down)
            })
            .sum::<f32>()
    };
    let mut more = 0;
    while more < 4 && cost(more) > 30e6 {
        more += 1;
    }
    let level = |r: f32| {
        let mut l = (natural(r) + more).min(5);
        while l > 0 && ((w >> l) < 8 || (h >> l) < 8 || r < (8u32 << l) as f32) {
            l -= 1;
        }
        l
    };
    let top = sparkles.iter().map(|sp| level(sp.2)).max().unwrap_or(0);
    let mut light = Image::new(w.div_ceil(1 << top), h.div_ceil(1 << top));
    for l in (0..=top).rev() {
        if l < top {
            light = up2(&light, w.div_ceil(1 << l), h.div_ceil(1 << l));
        }
        let here: Vec<&Sparkle> = sparkles.iter().filter(|sp| level(sp.2) == l).collect();
        let bw = light.width;
        let down = 1.0 / (1u32 << l) as f32;
        par::rows(&mut light.data, bw, |by, band| {
            let end = by + band.len() / bw;
            for &&(cx, cy, r, k, c, ref dirs) in &here {
                draw_one(band, bw, by, end, [cx * down, cy * down], r * down, ((r * 0.12).max(0.6) * down, (r * 0.04).max(0.5) * down), k, c, dirs, channels, widest);
            }
        });
    }
    let light = light.data;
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
