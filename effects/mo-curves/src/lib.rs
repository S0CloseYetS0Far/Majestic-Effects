//! # M_MoCurves
//!
//! Motion blur from animated transform curves. Keyframe *Scale*, *Rotation* and *Shift* (about
//! *Center*): the effect reads their values at *Samples* moments across the shutter (*Shutter*
//! frames long, starting *Shutter Phase* % of it from the frame: −50 % centres it) through
//! EffectCraft's `params_at`, and averages the picture transformed by each. Values that don't
//! change give no blur, fast moves a long streak, eased keys a streak that grows and shrinks.
//!
//! * **Transform and Blur**: the layer moves by the curves, blurred along the way.
//! * **Blur Only**: the blur alone, relative to the current frame's transform (the picture
//!   stays where it is), for adding blur to motion made elsewhere with the same curves.
//!
//! *Edges*: what shows outside the layer: nothing, the picture tiled, or mirrored (top and
//! bottom can differ). *Exposure Bias* weighs the start or end of the shutter more, and
//! *Brightness* scales the result.
//! Native helper only: it reads the parameters at other times.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Mode", &["Transform and Blur", "Blur Only"], 0),
    point("center", "Center", [0.5, 0.5]),
    slider("scale", "Scale %", 100.0, 1.0, 10_000.0, 10.0, 400.0, 1),
    angle("rotation", "Rotation", 0.0),
    slider("shiftX", "Shift X", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("shiftY", "Shift Y", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("shutter", "Shutter (frames)", 1.0, 0.0, 10.0, 0.0, 4.0, 2),
    slider("phase", "Shutter Phase %", -50.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("samples", "Samples", 16.0, 2.0, 64.0, 2.0, 64.0, 0),
    popup("edges", "Edges", &["None", "Tile", "Mirror"], 0),
    popup("edgesY", "Edges Top and Bottom", &["Same as Edges", "None", "Tile", "Mirror"], 0),
    slider("bias", "Exposure Bias %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.mocurves",
    name: "M_MoCurves",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Motion blur from animated Scale, Rotation and Shift keyframes, read across the shutter; moves the layer too, or adds only the blur. Native helper only.",
    params: PARAMS,
};

/// An affine transform about a centre: `o = c + shift + R·S·(q − c)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub c: [f64; 2],
    pub shift: [f64; 2],
    pub scale: f64,
    pub rot: f64,
}

impl Xf {
    pub fn from(p: &Params, size: [f64; 2], s: f64) -> Xf {
        let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
        let c = p.point("center", size);
        Xf {
            c: [fin(c[0], size[0] / 2.0), fin(c[1], size[1] / 2.0)],
            shift: [fin(p.f("shiftX"), 0.0) * s, fin(p.f("shiftY"), 0.0) * s],
            scale: (fin(p.f("scale"), 100.0) / 100.0).clamp(0.01, 100.0),
            rot: fin(p.f("rotation"), 0.0).to_radians(),
        }
    }

    pub fn apply(&self, q: [f64; 2]) -> [f64; 2] {
        let (sn, cs) = self.rot.sin_cos();
        let (x, y) = ((q[0] - self.c[0]) * self.scale, (q[1] - self.c[1]) * self.scale);
        [self.c[0] + self.shift[0] + x * cs - y * sn, self.c[1] + self.shift[1] + x * sn + y * cs]
    }

    pub fn invert(&self, o: [f64; 2]) -> [f64; 2] {
        let (sn, cs) = self.rot.sin_cos();
        let (x, y) = (o[0] - self.c[0] - self.shift[0], o[1] - self.c[1] - self.shift[1]);
        [self.c[0] + (x * cs + y * sn) / self.scale, self.c[1] + (-x * sn + y * cs) / self.scale]
    }
}

/// `v` folded into `0..n` by tiling or mirroring.
fn wrap(v: f64, n: f64, mirror: bool) -> f64 {
    if mirror {
        let m = v.rem_euclid(2.0 * n);
        if m > n { 2.0 * n - m } else { m }
    } else {
        v.rem_euclid(n)
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let size = [w as f64, h as f64];
    let now = Xf::from(p, size, s);
    let fps = host.frame_rate();
    let fps = if fps.is_finite() && fps > 0.0 { fps } else { 25.0 };
    let dur = fin(p.f("shutter"), 1.0).clamp(0.0, 10.0) / fps;
    let phase = fin(p.f("phase"), -50.0).clamp(-100.0, 100.0) / 100.0;
    let n = fin(p.f("samples"), 16.0).clamp(2.0, 64.0) as usize;
    let mut poses = Vec::with_capacity(n);
    if dur > 0.0 {
        for i in 0..n {
            let t = time + (phase + (i as f64 + 0.5) / n as f64) * dur;
            let pose = match host.params_at(t) {
                Some(flat) if flat.len() == majestic_core::params::flat_len(PARAMS) => Xf::from(&Params::new(PARAMS, &flat), size, s),
                _ => now,
            };
            poses.push(pose);
        }
    }
    // Curves that don't move in the shutter: one sample.
    if poses.iter().all(|q| *q == poses.first().copied().unwrap_or(now)) {
        poses.truncate(1);
    }
    if poses.is_empty() {
        poses.push(now);
    }
    let blur_only = p.e("mode") == 1;
    let edges = p.e("edges").min(2);
    let edges_y = match p.e("edgesY") {
        0 => edges,
        e => (e - 1).min(2),
    };
    // Exposure Bias leans the weight to the start (0 %) or end (100 %) of the shutter.
    let lean = (fin(p.f("bias"), 50.0).clamp(0.0, 100.0) / 50.0 - 1.0) as f32;
    let brightness = (fin(p.f("brightness"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    if blur_only && brightness == 1.0 && poses.len() == 1 && poses.first() == Some(&now) {
        return Ok(());
    }
    let src = Padded::of(w, h, frame.pixels, if edges == 0 && edges_y == 0 { Edge::Transparent } else { Edge::Repeat });
    let count = poses.len();
    let weights: Vec<f32> = (0..count).map(|i| (1.0 + lean * (2.0 * (i as f32 + 0.5) / count as f32 - 1.0)).max(0.0)).collect();
    let total: f32 = weights.iter().sum();
    let weights: Vec<f32> = weights.iter().map(|v| v / total.max(1e-6)).collect();
    // With one axis left empty and the other wrapped, the border must not repeat.
    let cut = [edges == 0 && edges_y != 0, edges_y == 0 && edges != 0];
    // Output point to read point, per pose, as origin and steps: no sines per pixel.
    let maps: Vec<[[f64; 2]; 3]> = poses
        .iter()
        .map(|pose| {
            let at = |p: [f64; 2]| {
                let q = pose.invert(p);
                if blur_only { now.apply(q) } else { q }
            };
            let (o, x, y) = (at([0.0, 0.0]), at([1.0, 0.0]), at([0.0, 1.0]));
            [o, [x[0] - o[0], x[1] - o[1]], [y[0] - o[0], y[1] - o[1]]]
        })
        .collect();
    par::rows(frame.pixels, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let pt = [(i % w) as f64 + 0.5, (y0 + i / w) as f64 + 0.5];
            let mut acc = [0.0f32; 4];
            for ([at, dx, dy], weight) in maps.iter().zip(&weights) {
                let mut q = [at[0] + pt[0] * dx[0] + pt[1] * dy[0], at[1] + pt[0] * dx[1] + pt[1] * dy[1]];
                if (cut[0] && !(0.0..=size[0]).contains(&q[0])) || (cut[1] && !(0.0..=size[1]).contains(&q[1])) {
                    continue;
                }
                if edges > 0 {
                    q[0] = wrap(q[0], size[0], edges == 2);
                }
                if edges_y > 0 {
                    q[1] = wrap(q[1], size[1], edges_y == 2);
                }
                let v: Px = src.at(q[0] as f32, q[1] as f32);
                for c in 0..4 {
                    acc[c] += v[c] * weight;
                }
            }
            *o = [acc[0] * brightness, acc[1] * brightness, acc[2] * brightness, acc[3]];
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
