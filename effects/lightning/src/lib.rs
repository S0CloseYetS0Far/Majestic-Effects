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
//! 5. **More**: *Curve* bows the whole bolt, *Length* and *Start Offset* draw part of it,
//!    *Taper Start/End* point its ends, *Smooth Motion* morphs one shape into the next, and the
//!    glow can run from *Glow Color* to *Glow End Color* with its own width per colour.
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

use majestic_core::glow::{Plan, glow, layer_sigmas, layer_weights, levels};
use majestic_core::fast::sin_turns;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider, join};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    point("start", "Start", [0.2, 0.3]),
    point("end", "End", [0.8, 0.7]),
    slider("detail", "Detail", 7.0, 1.0, 10.0, 1.0, 10.0, 0),
    slider("wiggle", "Wiggle %", 18.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("branches", "Branches", 4.0, 0.0, 30.0, 0.0, 12.0, 0),
    slider("branchLength", "Branch Length %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("width", "Core Width", 3.0, 0.2, 100.0, 0.5, 12.0, 1),
    slider("glowRadius", "Glow Radius", 150.0, 0.0, 2000.0, 0.0, 300.0, 1),
    slider("glowStrength", "Glow Strength %", 150.0, 0.0, 1000.0, 0.0, 300.0, 0),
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
// 1.22.0, after the shared controls (their place in saved projects).
const MORE: &[ParamDef] = &[
    slider("curve", "Curve %", 20.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("length", "Length %", 100.0, 0.0, 200.0, 0.0, 100.0, 1),
    slider("startOffset", "Start Offset %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("taperStart", "Taper Start %", 3.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("taperEnd", "Taper End %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("branchAngle", "Branch Angle", 45.0, 0.0, 180.0, 0.0, 120.0, 0),
    slider("branchWidth", "Branch Width %", 60.0, 0.0, 200.0, 0.0, 100.0, 0),
    checkbox("smooth", "Smooth Motion", false),
    checkbox("gradient", "Glow Color Gradient", false),
    color("endColor", "Glow End Color", [0.9, 0.35, 1.0, 1.0]),
    slider("widthRed", "Glow Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthGreen", "Glow Width Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthBlue", "Glow Width Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    point("bend1", "Bend Point 1", [0.5, 0.5]),
    point("bend2", "Bend Point 2", [0.5, 0.5]),
    slider("coreBright", "Core Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("coreBlur", "Core Blur", 0.0, 0.0, 500.0, 0.0, 30.0, 1),
    color("branchColor", "Branch Tint", [1.0, 1.0, 1.0, 1.0]),
    checkbox("branchesOnly", "Branches Only", false),
    slider("secondary", "Secondary Bolts", 0.0, 0.0, 16.0, 0.0, 8.0, 0),
    slider("secondaryWidth", "Secondary Width %", 70.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("secondaryLength", "Secondary Length %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("secondaryColor", "Secondary Tint", [1.0, 0.8, 1.0, 1.0]),
    slider("varyWidth", "Vary Width %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("boltNoise", "Bolt Noise %", 0.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("loopSpeed", "Loop Speed %", 0.0, -2000.0, 2000.0, -300.0, 300.0, 1),
    slider("glowSpread", "Glow Spread %", 80.0, 0.0, 200.0, 0.0, 150.0, 0),
    slider("afterGlow", "After Glow %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("afterSize", "After Glow Width %", 250.0, 0.0, 1000.0, 50.0, 500.0, 0),
    color("afterColor", "After Glow Color", [1.0, 1.0, 1.0, 1.0]),
    // Added in 1.24.
    slider("varyHue", "Vary Bolt Hue %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varyBranchHue", "Vary Branch Hue %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("swivel", "Swivel", 0.0),
    angle("tilt", "Tilt", 0.0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 + MORE.len() }>(&[OWN, &[BLEND], LIGHT, MORE]);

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
    /// How far along the bolt this piece is (0 at Start, 1 at End; branches go on from where
    /// they fork).
    pub at: f32,
    /// 0 a main bolt, 1 a branch, 2 a secondary bolt (or one of its branches).
    pub group: u8,
    /// Which bolt, and which of its branches (0 for the bolt itself).
    pub bolt: u8,
    pub twig: u8,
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
pub fn segments(start: [f32; 2], end: [f32; 2], detail: u32, wiggle: f32, branches: u32, branch_len: f32, width: f32, h: u32, angle: f32, thick: f32) -> Vec<Seg> {
    let main = bolt(start, end, detail, wiggle, h);
    let step = 1.0 / (main.len().max(2) - 1) as f32;
    let mut out: Vec<Seg> = main.windows(2).enumerate().map(|(i, p)| Seg { a: p[0], b: p[1], width, level: 1.0, at: (i as f32 + 0.5) * step, group: 0, bolt: 0, twig: 0 }).collect();
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let len = (dx * dx + dy * dy).sqrt();
    for i in 0..branches {
        let hb = hash2(h, i, 0xb4a);
        let fork = ((0.1 + 0.8 * unit(hb)) * (main.len() - 1) as f32) as usize;
        let Some(&from) = main.get(fork) else { continue };
        let turn = (angle - 15.0 + 30.0 * unit(hash32(hb ^ 1))).to_radians() * if unit(hash32(hb ^ 2)) < 0.5 { -1.0 } else { 1.0 };
        let l = len * branch_len * (0.5 + 0.5 * unit(hash32(hb ^ 3)));
        let base = dy.atan2(dx) + turn;
        let to = [from[0] + base.cos() * l, from[1] + base.sin() * l];
        let pts = bolt(from, to, detail.saturating_sub(1).max(1), wiggle, hash32(hb ^ 4));
        let n = pts.len().max(2) as f32;
        for (k, p) in pts.windows(2).enumerate() {
            // Thinner and fading out towards the tip.
            let f = 1.0 - k as f32 / n;
            let at = fork as f32 * step + (k as f32 + 0.5) / n * branch_len;
            out.push(Seg { a: p[0], b: p[1], width: width * thick * f.max(0.3), level: 0.75 * f, at, group: 1, bolt: 0, twig: (i + 1).min(31) as u8 });
        }
    }
    out
}

/// Joins pieces far shorter than their line is wide: they would only paint the same disc
/// over and over (thick bolts at high Detail cost seconds). So are those shorter than `least`.
pub fn merge(segs: &[Seg], least: f32) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    for s in segs {
        if let Some(last) = out.last_mut() {
            let (dx, dy) = (s.b[0] - last.a[0], s.b[1] - last.a[1]);
            let short = (s.width.min(last.width) * 0.2).max(least);
            if last.b == s.a && last.group == s.group && dx * dx + dy * dy <= short * short {
                *last = Seg { b: s.b, width: last.width.max(s.width), level: last.level.max(s.level), ..*last };
                continue;
            }
        }
        out.push(*s);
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

/// For every pixel a segment reaches, `bolt * 32 + twig` of the last one drawn there.
fn owners(segs: &[Seg], w: usize, h: usize, spread: f32) -> Vec<u16> {
    let mut img = vec![0u16; w * h];
    par::rows(&mut img, w, |by, band| {
        let end = by + band.len() / w;
        for s in segs {
            let r = s.width / 2.0 + spread + 1.0;
            let y0 = (s.a[1].min(s.b[1]) - r).floor().max(0.0) as usize;
            let y1 = (s.a[1].max(s.b[1]) + r).ceil().min(h as f32) as usize;
            let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-9);
            let x0 = (s.a[0].min(s.b[0]) - r).floor().max(0.0) as usize;
            let x1 = (s.a[0].max(s.b[0]) + r).ceil().min(w as f32) as usize;
            for y in y0.max(by)..y1.min(end) {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5 - s.a[0], y as f32 + 0.5 - s.a[1]);
                    let t = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
                    if (px - t * dx).powi(2) + (py - t * dy).powi(2) <= r * r
                        && let Some(o) = band.get_mut((y - by) * w + x)
                    {
                        *o = u16::from(s.bolt % 32) * 32 + u16::from(s.twig % 32);
                    }
                }
            }
        }
    });
    img
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, paint)
}

fn paint(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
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
    let beat = if speed > 0.0 { fin(time, 0.0) * speed } else { 0.0 };
    let slot = beat.floor() as i64 as u32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    // Smooth Motion: partly the next shape already (both have the same pieces).
    let morph = if p.b("smooth") { (beat - beat.floor()) as f32 } else { 0.0 };
    let pct = |id: &str, fb: f64, hi: f64| (fin(p.f(id), fb).clamp(0.0, hi) / 100.0) as f32;
    let angle = fin(p.f("branchAngle"), 35.0).clamp(0.0, 180.0) as f32;
    let thick = pct("branchWidth", 60.0, 200.0);
    // Extra bolts: their own shapes, ends scattered across the path by Bolt Spread, thinner.
    let bolts = fin(p.f("bolts"), 1.0).clamp(1.0, 16.0) as u32;
    let spread = (fin(p.f("spread"), 12.0).clamp(0.0, 100.0) / 100.0) as f32;
    let secondary = fin(p.f("secondary"), 0.0).clamp(0.0, 16.0).round() as u32;
    let vary = pct("varyWidth", 0.0, 100.0);
    let (a2, b2) = ([a[0] as f32, a[1] as f32], [b[0] as f32, b[1] as f32]);
    let (dx, dy) = (b2[0] - a2[0], b2[1] - a2[1]);
    let shape = |slot: u32| {
    let hsh = hash2(slot, 0x2a9, seed);
    let mut segs = vec![];
    for k in 0..bolts + secondary {
        let second = k >= bolts;
        let hk = if k == 0 { hsh } else { hash2(hsh, k, 0x7a9) };
        let jit = |salt: u32| (unit(hash2(hk, salt, 0x51)) - 0.5) * spread;
        let (sa, sb) = if k == 0 { (0.0, 0.0) } else { (jit(1) * 0.3, jit(2)) };
        let start = [a2[0] - dy * sa, a2[1] + dx * sa];
        let end = [b2[0] - dy * sb, b2[1] + dx * sb];
        let mut thin = if k == 0 { 1.0 } else { 0.55 + 0.3 * unit(hash2(hk, 3, 0x52)) };
        thin *= 1.0 - vary * unit(hash2(hk, 4, 0x53));
        // A secondary bolt leaves Start and goes part of the way, off to its own end.
        let end = if second {
            thin *= pct("secondaryWidth", 70.0, 500.0);
            let l = pct("secondaryLength", 50.0, 100.0);
            let side = (unit(hash2(hk, 5, 0x54)) - 0.5) * 0.8;
            [start[0] + (end[0] - start[0]) * l - dy * side * l, start[1] + (end[1] - start[1]) * l + dx * side * l]
        } else {
            end
        };
        let from = segs.len();
        segs.extend(segments(
            start,
            end,
            fin(p.f("detail"), 7.0).clamp(1.0, 10.0) as u32,
            (fin(p.f("wiggle"), 18.0).clamp(0.0, 100.0) / 100.0) as f32,
            fin(p.f("branches"), 4.0).clamp(0.0, 30.0) as u32 / if k == 0 { 1 } else { 2 },
            (fin(p.f("branchLength"), 35.0).clamp(0.0, 100.0) / 100.0) as f32,
            (fin(p.f("width"), 3.0).max(0.2) * s) as f32 * thin,
            hk,
            angle,
            thick,
        ));
        for s in &mut segs[from..] {
            s.bolt = k as u8;
            if second {
                s.group = 2;
            }
        }
    }
    segs
    };
    let mut segs = shape(slot);
    if morph > 0.0 {
        let next = shape(slot.wrapping_add(1));
        let mix = |a: f32, b: f32| a + (b - a) * morph;
        for (s, n) in segs.iter_mut().zip(&next) {
            *s = Seg { a: [mix(s.a[0], n.a[0]), mix(s.a[1], n.a[1])], b: [mix(s.b[0], n.b[0]), mix(s.b[1], n.b[1])], width: mix(s.width, n.width), level: mix(s.level, n.level), ..*s };
        }
    }
    let axis = dx * dx + dy * dy;
    let along = |q: [f32; 2]| if axis > 1e-6 { (((q[0] - a2[0]) * dx + (q[1] - a2[1]) * dy) / axis).clamp(0.0, 1.0) } else { 0.0 };
    // Curve: bows the whole bolt, fixed at both ends.
    let curve = pct("curve", 0.0, 200.0);
    if curve > 0.0 {
        let (k1, k2) = (unit(hash2(seed, 0x71, 1)) - 0.5, unit(hash2(seed, 0x72, 1)) - 0.5);
        let bend = |q: [f32; 2]| {
            let t = along(q) * 0.5;
            let off = curve * ((0.35f32.copysign(k1) + k1 * 0.3) * sin_turns(t) + k2 * 0.3 * sin_turns(2.0 * t));
            [q[0] - dy * off, q[1] + dx * off]
        };
        for s in &mut segs {
            (s.a, s.b) = (bend(s.a), bend(s.b));
        }
    }
    // Bend points pull the bolt aside by their distance from the middle of the frame.
    let pull = |id: &str| {
        let q = p.point(id, [w as f64, h as f64]);
        [(q[0] - w as f64 * 0.5) as f32, (q[1] - h as f64 * 0.5) as f32].map(|v| if v.is_finite() { v.clamp(-1e6, 1e6) } else { 0.0 })
    };
    let (b1, b2) = (pull("bend1"), pull("bend2"));
    if b1 != [0.0; 2] || b2 != [0.0; 2] {
        // Catmull-Rom through no pull, the two pulls, no pull: a third of the way apart.
        let bend = |q: [f32; 2]| {
            let v = along(q) * 3.0;
            let i = (v as usize).min(2);
            let t = v - i as f32;
            let off: [f32; 2] = std::array::from_fn(|c| {
                let k = [0.0, b1[c], b2[c], 0.0];
                let (p0, p1, p2, p3) = (k[i.saturating_sub(1)], k[i], k[i + 1], k[(i + 2).min(3)]);
                0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t)
            });
            [q[0] + off[0], q[1] + off[1]]
        };
        for s in &mut segs {
            (s.a, s.b) = (bend(s.a), bend(s.b));
        }
    }
    let jitter = pct("boltNoise", 0.0, 500.0) * 16.0 * s as f32;
    if jitter > 0.0 {
        // A function of where a point is and the time, so shared ends stay joined.
        let n = majestic_core::noise::Gradient::new(seed ^ 0x6b1);
        let (cell, z) = (24.0 * s as f32, (fin(time, 0.0) * 6.0) as f32);
        let shake = |q: [f32; 2]| [q[0] + n.at(q[0] / cell, q[1] / cell, z) * jitter, q[1] + n.at(q[0] / cell + 9.3, q[1] / cell, z) * jitter];
        for s in &mut segs {
            (s.a, s.b) = (shake(s.a), shake(s.b));
        }
    }
    let lean = ["swivel", "tilt"].map(|id| fin(p.f(id), 0.0).to_radians() as f32);
    if lean != [0.0; 2] {
        // The bolts turned in space about the frame's centre and seen in perspective.
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let far = (w.max(h) as f32) * 1.5;
        let ((ss, sc), (ts, tc)) = (lean[0].sin_cos(), lean[1].sin_cos());
        let project = |q: [f32; 2]| {
            let (x, y) = (q[0] - cx, q[1] - cy);
            let z = x * ss;
            let (x, y, z) = (x * sc, y * tc - z * ts, y * ts + z * tc);
            let near = far / (far + z).max(far * 0.1);
            ([cx + x * near, cy + y * near], near)
        };
        for s in &mut segs {
            let ((a, na), (b, nb)) = (project(s.a), project(s.b));
            (s.a, s.b, s.width) = (a, b, s.width * 0.5 * (na + nb));
        }
    }
    let (mut from, len) = (pct("startOffset", 0.0, 100.0), pct("length", 100.0, 200.0));
    // Loop Speed runs the drawn part along the bolt, round and round.
    let looped = fin(p.f("loopSpeed"), 0.0).clamp(-2000.0, 2000.0) / 100.0;
    if looped != 0.0 {
        let lap = f64::from(1.0 + len);
        from = (f64::from(from + len) + fin(time, 0.0) * looped).rem_euclid(lap) as f32 - len;
    }
    if p.b("branchesOnly") {
        segs.retain(|s| s.group == 1);
    }
    if from > 0.0 || len < 1.0 {
        segs.retain(|s| len > 0.0 && s.at >= from && s.at <= from + len);
    }
    let (ts, te) = (pct("taperStart", 0.0, 100.0), pct("taperEnd", 0.0, 100.0));
    if ts > 0.0 || te > 0.0 {
        for s in &mut segs {
            let mut f = 1.0f32;
            if ts > 0.0 {
                f *= (s.at / ts).clamp(0.0, 1.0);
            }
            if te > 0.0 {
                f *= ((1.0 - s.at) / te).clamp(0.0, 1.0);
            }
            s.width *= f.max(0.1);
            s.level *= 0.4 + 0.6 * f;
        }
    }
    let mut cc = p.color("coreColor");
    let tints = [p.color("branchColor"), p.color("secondaryColor")];
    // Looked up once: asking every piece about all the others took longer than drawing them.
    let tint_of = |g: u8| tints[g as usize - 1][..3] != [1.0; 3] && segs.iter().any(|s| s.group == g);
    let own_tint = [false, tint_of(1), tint_of(2)];
    let tinted = |g: u8| own_tint[usize::from(g.min(2))];
    let mut bright = pct("coreBright", 100.0, 1000.0);
    let flicker = (fin(p.f("flicker"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let dim = if flicker > 0.0 { 1.0 - flicker * unit(hash2(slot, 0xf11c, 0x33)) } else { 1.0 };
    bright *= dim;
    let soft = fin(p.f("coreBlur"), 0.0).clamp(0.0, 500.0) * s / 2.0;
    // (More pieces than a tiny preview can show: at least half a pixel each.)
    let segs = merge(&segs, if segs.len() * 8 > w * h { 0.5 } else { 0.0 });
    let (hue_bolt, hue_twig) = (pct("varyHue", 0.0, 100.0), pct("varyBranchHue", 0.0, 100.0));
    // Which bolt and branch owns each pixel, and the colour turn of each.
    let hues = (hue_bolt > 0.0 || hue_twig > 0.0).then(|| {
        let turn = |salt: u32, i: u32, by: f32| (unit(hash2(i, salt, seed ^ 0x4e7)) - 0.5) * 360.0 * by;
        let table: Vec<[[f32; 3]; 3]> = (0..32 * 32u32)
            .map(|i| {
                let branch = if i % 32 == 0 { 0.0 } else { turn(2, i, hue_twig) };
                majestic_core::finish::hue_sat(f64::from(turn(1, i / 32, hue_bolt) + branch), 1.0)
            })
            .collect();
        (owners(&segs, w, h, soft as f32 * 2.0), table)
    });
    let turned = |i: usize, c: [f32; 3]| match &hues {
        Some((own, table)) => match table.get(usize::from(own.get(i).copied().unwrap_or(0))) {
            Some(m) => m.map(|r| (r[0] * c[0] + r[1] * c[1] + r[2] * c[2]).max(0.0)),
            None => c,
        },
        None => c,
    };
    let plain = |part: &[Seg]| {
        let mut core = draw(part, w, h);
        if soft > 0.1 {
            majestic_core::blur::gaussian1(&mut core, w, h, soft, soft);
        }
        core
    };
    // One brightness image for everything drawn in the core's colour, and one more for each
    // tinted group.
    let mut layers: Vec<(Vec<f32>, [f32; 3])> = Vec::new();
    let rest: Vec<Seg> = segs.iter().copied().filter(|s| !tinted(s.group)).collect();
    layers.push((plain(&rest), [1.0; 3]));
    for g in [1u8, 2] {
        if tinted(g) {
            let part: Vec<Seg> = segs.iter().copied().filter(|s| s.group == g).collect();
            let t = tints[g as usize - 1];
            layers.push((plain(&part), [t[0], t[1], t[2]]));
        }
    }
    // The brightest tinted line at pixel `i`.
    let single = (layers.len() == 1).then(|| layers[0].0.as_slice());
    let core = |i: usize| {
        if let Some(img) = single {
            // The usual case, without the loops: the interpreter pays for each.
            let v = img.get(i).copied().unwrap_or(0.0);
            return [v; 3];
        }
        let mut out = [0.0f32; 3];
        for (img, t) in &layers {
            let v = img.get(i).copied().unwrap_or(0.0);
            for c in 0..3 {
                out[c] = out[c].max(v * t[c]);
            }
        }
        out
    };
    let gc = p.color("glowColor");
    let radius = fin(p.f("glowRadius"), 60.0).max(0.0) * s;
    let gs = (fin(p.f("glowStrength"), 100.0).max(0.0) / 100.0) as f32;
    let ec = p.b("gradient").then(|| p.color("endColor"));
    let after = pct("afterGlow", 0.0, 1000.0);
    let mut after_img = None;
    let glow_img = if radius > 0.5 && (gs > 0.0 || after > 0.0) {
        let mut base = Image::new(w, h);
        par::each(&mut base.data, |i, o| {
            let v = core(i);
            if v[0] <= 0.0 && v[1] <= 0.0 && v[2] <= 0.0 {
                return;
            }
            let c = match ec {
                Some(e) => {
                    let t = along([(i % w) as f32 + 0.5, (i / w) as f32 + 0.5]);
                    [0, 1, 2].map(|k| gc[k] + (e[k] - gc[k]) * t)
                }
                None => [gc[0], gc[1], gc[2]],
            };
            *o = [v[0] * dim * c[0], v[1] * dim * c[1], v[2] * dim * c[2], 0.0];
        });
        if hues.is_some() {
            par::each(&mut base.data, |i, o| {
                let c = turned(i, [o[0], o[1], o[2]]);
                *o = [c[0], c[1], c[2], 0.0];
            });
        }
        if after > 0.0 {
            let sg = [radius / 3.0 * f64::from(pct("afterSize", 250.0, 1000.0))];
            let copy = Image { width: w, height: h, data: par::to_vec(&base.data) };
            after_img = Some(glow(copy, 0, &sg, &[1.0], &levels(&sg, w, h)));
        }
        let sig = layer_sigmas(radius, 4);
        let rgb = ["widthRed", "widthGreen", "widthBlue"].map(|id| fin(p.f(id), 100.0) / 100.0);
        let weights = layer_weights(4, f64::from(pct("glowSpread", 80.0, 200.0)));
        Some(if rgb == [1.0; 3] {
            let lv = levels(&sig, w, h);
            glow(base, 0, &sig, &weights, &lv)
        } else {
            Plan::new(&sig, &weights, rgb, [1.0; 2], w, h).glow(base, 0)
        })
    } else {
        None
    };
    let ac = p.color("afterColor");
    // Core Brightness (and Flicker) go on the core's colour.
    for v in cc.iter_mut().take(3) {
        *v *= bright;
    }
    let only = p.e("output") == 1;
    let put = |i: usize, px: &mut majestic_core::Px, c: [f32; 3]| {
        let g = glow_img.as_ref().and_then(|g| g.data.get(i)).copied().unwrap_or([0.0; 4]);
        let mut light = [c[0] + g[0] * gs, c[1] + g[1] * gs, c[2] + g[2] * gs];
        if let Some(a) = after_img.as_ref().and_then(|a| a.data.get(i)) {
            for k in 0..3 {
                light[k] += a[k] * ac[k] * after;
            }
        }
        let a = light[0].max(light[1]).max(light[2]).clamp(0.0, 1.0);
        if only {
            *px = [light[0], light[1], light[2], a];
        } else {
            for k in 0..3 {
                px[k] += light[k];
            }
            px[3] = px[3].max(a);
        }
    };
    let tint = |i: usize| {
        let c = core(i);
        [c[0] * cc[0], c[1] * cc[1], c[2] * cc[2]]
    };
    // Two loops, so the colour turn costs nothing when it is off.
    if hues.is_none() {
        par::each(frame.pixels, |i, px| put(i, px, tint(i)));
    } else {
        par::each(frame.pixels, |i, px| put(i, px, turned(i, tint(i))));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
