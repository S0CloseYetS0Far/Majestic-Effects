//! # M_Lightning
//!
//! An electric bolt from *Start* to *End* with branches and a glow.
//!
//! 1. **Shape**: midpoint displacement. The straight line is split in two and its middle moved
//!    sideways by a random amount up to *Wiggle* % of the segment's length; each half is split
//!    again, *Detail* times, the displacement shrinking with the segment, so the bolt is jagged
//!    at every scale (a well-known fractal-line construction).
//! 2. **Branches**: *Branches* smaller bolts fork from random points along the main one, turned
//!    20–50° off its course, *Branch Length* % as long, thinner and dimmer.
//! 3. **Drawing**: each segment is drawn as an anti-aliased line of *Core Width* (the brightest
//!    of overlapping lines is kept, not the sum) in *Core Color*; the line image is then glowed
//!    with the shared pyramid glow (`majestic_core::glow`) out to *Glow Radius* in *Glow Color*.
//! 4. **Motion**: the bolt is redrawn *Speed* times a second (a new shape each time, from the
//!    time and *Seed*); 0 keeps one shape.
//!
//! Added over the layer (or alone with *Output*). Set *Wiggle* to 0 for a straight beam.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::glow::{glow, layer_sigmas, layer_weights, levels};
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    point("start", "Start", [0.2, 0.3]),
    point("end", "End", [0.8, 0.7]),
    slider("detail", "Detail", 7.0, 1.0, 10.0, 1.0, 10.0, 0),
    slider("wiggle", "Wiggle %", 18.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("branches", "Branches", 4.0, 0.0, 30.0, 0.0, 12.0, 0),
    slider("branchLength", "Branch Length %", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("width", "Core Width", 3.0, 0.2, 100.0, 0.5, 12.0, 1),
    slider("glowRadius", "Glow Radius", 60.0, 0.0, 2000.0, 0.0, 300.0, 1),
    slider("glowStrength", "Glow Strength %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("coreColor", "Core Color", [1.0, 1.0, 1.0, 1.0]),
    color("glowColor", "Glow Color", [0.45, 0.6, 1.0, 1.0]),
    slider("speed", "Speed (new shapes per second)", 12.0, 0.0, 120.0, 0.0, 30.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Bolt Only"], 0),
    // 1.20.0: several bolts at once, and flicker.
    slider("bolts", "Bolts", 1.0, 1.0, 16.0, 1.0, 8.0, 0),
    slider("spread", "Bolt Spread %", 12.0, 0.0, 100.0, 0.0, 50.0, 0),
    slider("flicker", "Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lightning",
    name: "M_Lightning",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Electric bolts between two points: fractal jaggedness, branches, a bright core and a coloured glow, crackling over time.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A drawn segment: ends, width (buffer px) and brightness.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub width: f32,
    pub level: f32,
}

/// The points of a jagged line from `a` to `b` (midpoint displacement, `detail` splits).
pub fn bolt(a: [f32; 2], b: [f32; 2], detail: u32, wiggle: f32, mut h: u32) -> Vec<[f32; 2]> {
    let mut pts = vec![a, b];
    for _ in 0..detail.min(10) {
        let mut next = Vec::with_capacity(pts.len() * 2);
        for pair in pts.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let len = (dx * dx + dy * dy).sqrt();
            h = hash32(h);
            let off = (unit(h) - 0.5) * 2.0 * wiggle * len;
            let (nx, ny) = if len > 1e-6 { (-dy / len, dx / len) } else { (0.0, 0.0) };
            next.push(p);
            next.push([(p[0] + q[0]) / 2.0 + nx * off, (p[1] + q[1]) / 2.0 + ny * off]);
        }
        if let Some(last) = pts.last() {
            next.push(*last);
        }
        pts = next;
    }
    pts
}

/// Every segment of the bolt and its branches.
#[allow(clippy::too_many_arguments)]
pub fn segments(start: [f32; 2], end: [f32; 2], detail: u32, wiggle: f32, branches: u32, branch_len: f32, width: f32, h: u32) -> Vec<Seg> {
    let main = bolt(start, end, detail, wiggle, h);
    let mut out: Vec<Seg> = main.windows(2).map(|p| Seg { a: p[0], b: p[1], width, level: 1.0 }).collect();
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let len = (dx * dx + dy * dy).sqrt();
    for i in 0..branches {
        let hb = hash2(h, i, 0xb4a);
        let Some(&from) = main.get(((0.1 + 0.8 * unit(hb)) * (main.len() - 1) as f32) as usize) else { continue };
        let turn = (20.0 + 30.0 * unit(hash32(hb ^ 1))).to_radians() * if unit(hash32(hb ^ 2)) < 0.5 { -1.0 } else { 1.0 };
        let l = len * branch_len * (0.5 + 0.5 * unit(hash32(hb ^ 3)));
        let base = dy.atan2(dx) + turn;
        let to = [from[0] + base.cos() * l, from[1] + base.sin() * l];
        let pts = bolt(from, to, detail.saturating_sub(1).max(1), wiggle, hash32(hb ^ 4));
        let n = pts.len().max(2) as f32;
        for (k, p) in pts.windows(2).enumerate() {
            // Thinner and fading out towards the tip.
            let f = 1.0 - k as f32 / n;
            out.push(Seg { a: p[0], b: p[1], width: width * 0.6 * f.max(0.3), level: 0.75 * f });
        }
    }
    out
}

/// The segments drawn as anti-aliased lines (the brightest wins where they overlap).
pub fn draw(segs: &[Seg], w: usize, h: usize) -> Vec<f32> {
    let mut img = vec![0.0f32; w * h];
    par::rows(&mut img, w, |by, band| {
        let end = by + band.len() / w;
        for s in segs {
            let r = s.width / 2.0;
            let (x0, x1) = ((s.a[0].min(s.b[0]) - r - 1.0).floor().max(0.0), (s.a[0].max(s.b[0]) + r + 1.0).ceil().min(w as f32));
            let (y0, y1) = ((s.a[1].min(s.b[1]) - r - 1.0).floor().max(0.0), (s.a[1].max(s.b[1]) + r + 1.0).ceil().min(h as f32));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-9);
            for y in (y0 as usize).max(by)..(y1 as usize).min(end) {
                for x in x0 as usize..x1 as usize {
                    let (px, py) = (x as f32 + 0.5 - s.a[0], y as f32 + 0.5 - s.a[1]);
                    let t = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
                    let d = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
                    // Lines thinner than a pixel get dimmer instead of thinner.
                    let cover = (r.max(0.5) + 0.5 - d).clamp(0.0, 1.0) * (s.width.min(1.0));
                    if let Some(o) = band.get_mut((y - by) * w + x) {
                        *o = o.max(cover * s.level);
                    }
                }
            }
        }
    });
    img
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
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let a = p.point("start", [w as f64, h as f64]);
    let b = p.point("end", [w as f64, h as f64]);
    let speed = fin(p.f("speed"), 12.0).clamp(0.0, 120.0);
    let slot = if speed > 0.0 { (fin(time, 0.0) * speed).floor() as i64 as u32 } else { 0 };
    let hsh = hash2(slot, 0x2a9, fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    // Extra bolts: their own shapes, ends scattered across the path by Bolt Spread, thinner.
    let bolts = fin(p.f("bolts"), 1.0).clamp(1.0, 16.0) as u32;
    let spread = (fin(p.f("spread"), 12.0).clamp(0.0, 100.0) / 100.0) as f32;
    let (a2, b2) = ([a[0] as f32, a[1] as f32], [b[0] as f32, b[1] as f32]);
    let (dx, dy) = (b2[0] - a2[0], b2[1] - a2[1]);
    let mut segs = vec![];
    for k in 0..bolts {
        let hk = if k == 0 { hsh } else { hash2(hsh, k, 0x7a9) };
        let jit = |salt: u32| (unit(hash2(hk, salt, 0x51)) - 0.5) * spread;
        let (sa, sb) = if k == 0 { (0.0, 0.0) } else { (jit(1) * 0.3, jit(2)) };
        let start = [a2[0] - dy * sa, a2[1] + dx * sa];
        let end = [b2[0] - dy * sb, b2[1] + dx * sb];
        let thin = if k == 0 { 1.0 } else { 0.55 + 0.3 * unit(hash2(hk, 3, 0x52)) };
        segs.extend(segments(
            start,
            end,
            fin(p.f("detail"), 7.0).clamp(1.0, 10.0) as u32,
            (fin(p.f("wiggle"), 18.0).clamp(0.0, 100.0) / 100.0) as f32,
            fin(p.f("branches"), 4.0).clamp(0.0, 30.0) as u32 / if k == 0 { 1 } else { 2 },
            (fin(p.f("branchLength"), 35.0).clamp(0.0, 100.0) / 100.0) as f32,
            (fin(p.f("width"), 3.0).max(0.2) * s) as f32 * thin,
            hk,
        ));
    }
    let mut core = draw(&segs, w, h);
    let flicker = (fin(p.f("flicker"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    if flicker > 0.0 {
        let k = 1.0 - flicker * unit(hash2(slot, 0xf11c, 0x33));
        par::each(&mut core, |_, v| *v *= k);
    }
    let cc = p.color("coreColor");
    let gc = p.color("glowColor");
    let radius = fin(p.f("glowRadius"), 60.0).max(0.0) * s;
    let gs = (fin(p.f("glowStrength"), 100.0).max(0.0) / 100.0) as f32;
    let glow_img = if radius > 0.5 && gs > 0.0 {
        let mut base = Image::new(w, h);
        par::each(&mut base.data, |i, o| {
            let v = core[i];
            *o = [v * gc[0], v * gc[1], v * gc[2], 0.0];
        });
        let sig = layer_sigmas(radius, 4);
        let lv = levels(&sig, w, h);
        Some(glow(base, 0, &sig, &layer_weights(4, 0.8), &lv))
    } else {
        None
    };
    let only = p.e("output") == 1;
    par::each(frame.pixels, |i, px| {
        let c = core.get(i).copied().unwrap_or(0.0);
        let g = glow_img.as_ref().and_then(|g| g.data.get(i)).copied().unwrap_or([0.0; 4]);
        let light = [0, 1, 2].map(|k| c * cc[k] + g[k] * gs);
        let a = light[0].max(light[1]).max(light[2]).clamp(0.0, 1.0);
        if only {
            *px = [light[0], light[1], light[2], a];
        } else {
            for k in 0..3 {
                px[k] += light[k];
            }
            px[3] = px[3].max(a);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
