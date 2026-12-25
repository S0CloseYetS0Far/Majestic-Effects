//! # M_Caustics
//!
//! The bright, wobbling net of light on the bottom of a pool. Two layers of cellular noise
//! (jittered points whose positions wander with time) are taken where neighbouring cells meet
//! (`F2 − F1` near 0, the cell walls), sharpened by *Sharpness*, and the two nets multiplied
//! and boosted: where both have a wall the light is brightest, as when ripples focus sunlight.
//! The coordinates are first bent by a slow sine warp so the net never looks like a grid.
//!
//! Added over the layer in *Color* at *Intensity* (or alone with *Output*), *Size* px cells,
//! moving at *Speed*. Worked out every few pixels and interpolated (the net is smooth).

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
use majestic_core::finish::{BLEND, LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    slider("size", "Size", 120.0, 4.0, 5000.0, 20.0, 500.0, 1),
    slider("speed", "Speed", 0.4, 0.0, 20.0, 0.0, 3.0, 2),
    slider("sharpness", "Sharpness", 4.0, 1.0, 20.0, 1.0, 12.0, 1),
    slider("intensity", "Intensity %", 120.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [0.75, 0.95, 1.0, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("output", "Output", &["Over the Layer", "Caustics Only"], 0),
];
// 1.22.0, after the shared controls (their place in saved projects).
const MORE: &[ParamDef] = &[
    point("shift", "Shift", [0.5, 0.5]),
    color("darkColor", "Dark Color", [0.0, 0.02, 0.35, 1.0]),
    slider("complexity", "Complexity %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("wobble", "Wobble %", 25.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("darkOffset", "Dark Offset %", 0.0, -400.0, 400.0, -100.0, 100.0, 0),
    slider("rayBlur", "Ray Blur", 0.0, 0.0, 500.0, 0.0, 30.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + 1 + MORE.len() }>(&[OWN, &[BLEND], LIGHT, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.caustics",
    name: "M_Caustics",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Animated underwater caustics: a wobbling net of focused light from two moving cellular layers.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Where the moving point of cell (`gx`, `gy`) is: it circles its home at its own pace.
fn point_of(gx: i32, gy: i32, t: f32, seed: u32) -> [f32; 2] {
    let h = hash2(gx as u32, gy as u32, seed);
    let ph = unit(hash32(h ^ 9));
    [
        gx as f32 + 0.5 + 0.35 * sin_turns(t * (0.5 + unit(h)) + ph),
        gy as f32 + 0.5 + 0.35 * sin_turns(t * (0.5 + unit(hash32(h))) + ph + 0.25),
    ]
}

/// One moving cellular layer: its points, worked out once for the cells the frame covers.
struct Cells {
    t: f32,
    seed: u32,
    x0: i32,
    y0: i32,
    nx: usize,
    points: Vec<[f32; 2]>,
}

/// Most points a layer keeps (8 MB): past it they are worked out as they are needed.
const MAX_CELLS: usize = 1 << 20;

impl Cells {
    /// For `u` in `lo[0]..=hi[0]` and `v` in `lo[1]..=hi[1]`.
    fn new(lo: [f32; 2], hi: [f32; 2], t: f32, seed: u32) -> Cells {
        let (x0, y0) = ((lo[0].floor() as i32).saturating_sub(1), (lo[1].floor() as i32).saturating_sub(1));
        let size = |from: i32, to: f32| (to.floor() as i32).saturating_add(2).saturating_sub(from).max(0) as usize;
        let (nx, ny) = (size(x0, hi[0]), size(y0, hi[1]));
        let n = nx.saturating_mul(ny);
        let points = if n <= MAX_CELLS {
            (0..n).map(|i| point_of(x0.saturating_add((i % nx) as i32), y0.saturating_add((i / nx) as i32), t, seed)).collect()
        } else {
            Vec::new()
        };
        Cells { t, seed, x0, y0, nx, points }
    }

    /// Where no table is wanted (single values).
    fn none(t: f32, seed: u32) -> Cells {
        Cells { t, seed, x0: 0, y0: 0, nx: 0, points: Vec::new() }
    }

    fn point(&self, gx: i32, gy: i32) -> [f32; 2] {
        let (i, j) = (gx.wrapping_sub(self.x0) as usize, gy.wrapping_sub(self.y0) as usize);
        let kept = if i < self.nx { self.points.get(j.saturating_mul(self.nx).saturating_add(i)) } else { None };
        kept.copied().unwrap_or_else(|| point_of(gx, gy, self.t, self.seed))
    }

    /// How close (`u`, `v`) is to a cell wall: `F2 − F1`.
    fn walls(&self, u: f32, v: f32) -> f32 {
        let (cx, cy) = (u.floor() as i32, v.floor() as i32);
        // Squared distances: the roots are only needed of the two nearest.
        let (mut f1, mut f2) = (f32::INFINITY, f32::INFINITY);
        for j in -1..=1 {
            for i in -1..=1 {
                let p = self.point(cx.saturating_add(i), cy.saturating_add(j));
                let (dx, dy) = (u - p[0], v - p[1]);
                let d = dx * dx + dy * dy;
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
        f2.sqrt() - f1.sqrt()
    }
}

/// How close (`u`, `v`) is to a cell wall of the moving cellular layer: `F2 − F1`.
pub fn walls(u: f32, v: f32, t: f32, seed: u32) -> f32 {
    Cells::none(t, seed).walls(u, v)
}

/// Steps of the sharpening curve.
const CURVE: usize = 4096;

/// The three nets: their scale, shift, pace and seed.
const NETS: [([f32; 3], f32, u32); 3] = [([1.0, 0.0, 0.0], 1.0, 0), ([1.6, 7.3, -2.1], 1.3, 0x77), ([2.9, -3.1, 5.7], 1.7, 0x3c5)];

struct Net {
    cells: [Cells; 3],
    /// `x^sharpness`, x 0–1.
    curve: Vec<f32>,
    wobble: f32,
    detail: f32,
    t: f32,
}

impl Net {
    fn value(&self, u: f32, v: f32) -> f32 {
        let (t, wobble) = (self.t, self.wobble);
        let (wu, wv) = (u + wobble * sin_turns(v * 0.3 + t * 0.1), v + wobble * sin_turns(u * 0.3 - t * 0.1));
        let layer = |i: usize| {
            let [k, sx, sy] = NETS[i].0;
            let x = (1.0 - self.cells[i].walls(wu * k + sx, wv * k + sy).min(1.0)).max(0.0) * CURVE as f32;
            let j = (x as usize).min(CURVE - 1);
            let f = x - j as f32;
            self.curve[j] + (self.curve[j + 1] - self.curve[j]) * f
        };
        let (a, b) = (layer(0), layer(1));
        let mut sum = a * 0.6 + b * 0.4 + a * b * 1.5;
        if self.detail > 0.0 {
            sum += self.detail * layer(2) * (0.25 + 0.75 * a.max(b));
        }
        sum.min(2.0)
    }
}

fn curve(sharp: f32) -> Vec<f32> {
    (0..=CURVE).map(|i| (i as f32 / CURVE as f32).powf(sharp)).collect()
}

/// Caustic brightness at (`u`, `v`) (cell units), time `t`.
pub fn caustic(u: f32, v: f32, t: f32, sharp: f32, seed: u32) -> f32 {
    let cells = NETS.map(|(_, pace, s)| Cells::none(t * pace, seed ^ s));
    Net { cells, curve: curve(sharp), wobble: 0.25, detail: 0.0, t }.value(u, v)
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
    let size = (fin(p.f("size"), 120.0).max(4.0) as f32 * s).max(1.0);
    let t = (fin(time, 0.0) * fin(p.f("speed"), 0.4)) as f32;
    let sharp = fin(p.f("sharpness"), 4.0).clamp(1.0, 20.0) as f32;
    let k = (fin(p.f("intensity"), 120.0).max(0.0) / 100.0) as f32;
    let col = p.color("color");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let only = p.e("output") == 1;
    let centre = [w as f64 * 0.5, h as f64 * 0.5];
    let moved = p.point("shift", [w as f64, h as f64]);
    let off = [0, 1].map(|i| if moved[i].is_finite() { (moved[i] - centre[i]) as f32 } else { 0.0 });
    let wobble = (fin(p.f("wobble"), 25.0).clamp(0.0, 200.0) / 100.0) as f32;
    let detail = (fin(p.f("complexity"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let dark = p.color("darkColor");
    let dark = [dark[0].max(0.0), dark[1].max(0.0), dark[2].max(0.0)];
    let lift = (fin(p.f("darkOffset"), 0.0).clamp(-400.0, 400.0) / 100.0) as f32;
    // The net is smooth at the pixel scale: worked out every few pixels and interpolated.
    // The cells the frame covers (the warp reaches `wobble` cells past it), for each net.
    let lo = [-off[0] / size - wobble, -off[1] / size - wobble];
    let hi = [(w as f32 - off[0]) / size + wobble, (h as f32 - off[1]) / size + wobble];
    let cells = NETS.map(|([k, sx, sy], pace, s)| {
        let at = |p: [f32; 2]| [p[0] * k + sx, p[1] * k + sy];
        Cells::new(at(lo), at(hi), t * pace, seed ^ s)
    });
    let net = Net { cells, curve: curve(sharp), wobble, detail, t };
    let mut field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / (4.0 * sharp.sqrt())), |x, y| {
        [net.value((x - off[0]) / size, (y - off[1]) / size), 0.0, 0.0, 0.0]
    });
    // Ray Blur softens the net.
    let soft = fin(p.f("rayBlur"), 0.0).clamp(0.0, 500.0) * f64::from(s);
    if soft > 0.1 {
        let mut img = majestic_core::Image { width: w, height: h, data: field };
        majestic_core::blur::boxes(&mut img, soft, soft, majestic_core::blur::Past::Edge, 3);
        field = img.data;
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let v = field.get(y0 * w + i).map_or(0.0, |f| f[0]) * k;
            // Dark Color fills where the net is dim.
            let under = (1.0 - field.get(y0 * w + i).map_or(0.0, |f| f[0]) + lift).max(0.0) * k;
            let l = [0, 1, 2].map(|c| v * col[c] + under * dark[c]);
            let a = l[0].max(l[1]).max(l[2]).clamp(0.0, 1.0);
            if only {
                *px = [l[0], l[1], l[2], a];
            } else {
                for c in 0..3 {
                    px[c] += l[c] * px[3].max(a);
                }
                px[3] = px[3].max(a);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
