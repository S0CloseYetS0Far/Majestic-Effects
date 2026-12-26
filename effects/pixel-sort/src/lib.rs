//! # M_PixelSort
//!
//! The glitch-art pixel sort: along each row (or column), the runs of pixels whose brightness
//! lies between *Lower* and *Upper* are sorted by a key, so they melt into streaks of smooth
//! gradients while everything outside the range stays put.
//!
//! * **Direction**: rows left to right or right to left, columns top to bottom or bottom to
//!   top (where the sorted run ends with its largest key).
//! * **Sort By**: brightness (Rec. 709 luma), hue or saturation of the straight colour.
//! * **Max Length** cuts runs into pieces no longer than that (0 = no limit), for shorter,
//!   choppier streaks.
//!
//! *Lines* can also be **Radial** (runs going out from *Center*) or **Circular** (running round
//! it, from *Start Angle* over *Degrees*, outside *Inner Radius*), *Ray Thickness* wide, the rays
//! ending *Ray Length* out; *Sort Angle* turns straight
//! lines. *Range* sorts inside or outside the brightness range, *Restarts* breaks runs at random
//! places (*Seed*) and *Soften Ends* fades each run into the picture.
//!
//! The sort is stable, so equal keys keep their order and the result is repeatable.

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
use majestic_core::finish::FILTER;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, join, point, popup, slider};
use majestic_core::noise::{hash2, unit};
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

const OWN: &[ParamDef] = &[
    popup("direction", "Direction", &["Left to Right", "Right to Left", "Top to Bottom", "Bottom to Top"], 0),
    popup("key", "Sort By", &["Brightness", "Hue", "Saturation", "Red", "Green", "Blue", "Average", "Minimum", "Maximum"], 0),
    slider("lower", "Lower %", 25.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("upper", "Upper %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("maxLength", "Max Length (0 = any)", 0.0, 0.0, 10_000.0, 0.0, 1000.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("lines", "Lines", &["Straight", "Radial", "Circular"], 0),
    angle("sortAngle", "Sort Angle", 0.0),
    point("center", "Center", [0.5, 0.5]),
    angle("startAngle", "Start Angle", 0.0),
    slider("degrees", "Degrees", 360.0, 0.0, 360.0, 0.0, 360.0, 0),
    slider("inner", "Inner Radius %", 0.0, 0.0, 200.0, 0.0, 100.0, 1),
    popup("range", "Range", &["Sort Inside", "Sort Outside"], 0),
    slider("restarts", "Restarts", 0.0, 0.0, 1000.0, 0.0, 100.0, 0),
    slider("seed", "Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("soften", "Soften Ends", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    // Radial / Circular: each ray starts at its own radius, each ring at its own angle.
    slider("vary", "Vary Start %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[
    // Radial / Circular: how wide each ray or ring is (layer px), and where the rays end.
    slider("thickness", "Ray Thickness", 1.0, 1.0, 500.0, 1.0, 30.0, 1),
    slider("rayLength", "Ray Length % (0 = full)", 0.0, 0.0, 200.0, 0.0, 100.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.pixelsort",
    name: "M_PixelSort",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Glitch pixel sorting: runs of pixels within a brightness range sorted by brightness, hue or saturation, along rows or columns.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub use majestic_core::stylize::{brightness, key, sort_line};

/// Which pixels sort and how.
#[derive(Clone, Copy)]
pub struct Sort {
    pub lo: f32,
    pub hi: f32,
    pub which: usize,
    pub max_len: usize,
    pub descending: bool,
    pub outside: bool,
    /// The chance that a run breaks at a pixel.
    pub restarts: f32,
    pub seed: u32,
    pub soften: f32,
}

/// The sort key: brightness, hue, saturation, red, green, blue, average, minimum or maximum.
fn key_of(p: &Px, which: usize) -> f32 {
    if which < 3 {
        return key(p, which);
    }
    let c = if p[3] <= 1e-6 { [0.0; 3] } else { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] };
    match which {
        3..=5 => c[which - 3],
        6 => (c[0] + c[1] + c[2]) / 3.0,
        7 => c[0].min(c[1]).min(c[2]),
        _ => c[0].max(c[1]).max(c[2]),
    }
}

impl Sort {
    fn takes(&self, p: &Px) -> bool {
        let b = brightness(p);
        (b >= self.lo && b <= self.hi) != self.outside
    }

    /// Sorts the runs of one line (number `id`) in place.
    pub fn line(&self, line: &mut [Px], id: u32) {
        if self.which < 3 && !self.outside && self.restarts <= 0.0 && self.soften <= 0.0 {
            return sort_line(line, self.lo, self.hi, self.which, self.max_len, self.descending);
        }
        let n = line.len();
        let mut i = 0;
        let mut buf: Vec<(f32, Px)> = Vec::new();
        while i < n {
            if !line.get(i).is_some_and(|p| self.takes(p)) {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while line.get(j).is_some_and(|p| self.takes(p))
                && (self.max_len == 0 || j - i < self.max_len)
                && (self.restarts <= 0.0 || unit(hash2(j as u32, id, self.seed)) >= self.restarts)
            {
                j += 1;
            }
            let Some(run) = line.get_mut(i..j) else { break };
            buf.clear();
            buf.extend(run.iter().map(|p| (key_of(p, self.which), *p)));
            if self.descending {
                buf.sort_by(|a, b| b.0.total_cmp(&a.0));
            } else {
                buf.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            let len = run.len();
            for (k, (o, (_, q))) in run.iter_mut().zip(&buf).enumerate() {
                if self.soften > 0.0 {
                    let t = ((k.min(len - 1 - k) as f32 + 1.0) / (self.soften + 1.0)).min(1.0);
                    for c in 0..4 {
                        o[c] += (q[c] - o[c]) * t;
                    }
                } else {
                    *o = *q;
                }
            }
            i = j;
        }
    }
}

/// Sorting along lines that aren't the frame's rows or columns. `place` gives the line a pixel
/// belongs to (below `count`) and how far along it, or nothing for pixels that stay.
fn along(pixels: &mut [Px], w: usize, count: usize, sort: Sort, place: impl Fn(f32, f32) -> Option<(usize, f32)> + Sync) {
    let places: Vec<(u32, f32)> = par::map(pixels.len(), |i| {
        place((i % w) as f32 + 0.5, (i / w) as f32 + 0.5).map_or((u32::MAX, 0.0), |(l, a)| (l.min(count - 1) as u32, a))
    });
    // The pixels of each line, one line after another.
    let mut ends = vec![0usize; count + 1];
    for (l, _) in &places {
        if let Some(n) = ends.get_mut((*l as usize).saturating_add(1)) {
            *n += 1;
        }
    }
    for l in 1..ends.len() {
        ends[l] += ends[l - 1];
    }
    let starts = ends.clone();
    let mut order = vec![0u32; starts[count]];
    for (i, (l, _)) in places.iter().enumerate() {
        if let Some(at) = ends.get_mut(*l as usize)
            && *l != u32::MAX
        {
            if let Some(o) = order.get_mut(*at) {
                *o = i as u32;
            }
            *at += 1;
        }
    }
    let source = &*pixels;
    let groups = count.div_ceil(64);
    let done = par::jobs(groups, |g| {
        let mut out: Vec<(u32, Px)> = Vec::new();
        for l in g * 64..((g + 1) * 64).min(count) {
            let mut ids: Vec<u32> = order[starts[l]..starts[l + 1]].to_vec();
            ids.sort_by(|a, b| places[*a as usize].1.total_cmp(&places[*b as usize].1));
            let mut line: Vec<Px> = ids.iter().map(|i| source[*i as usize]).collect();
            sort.line(&mut line, l as u32);
            out.extend(ids.into_iter().zip(line));
        }
        out
    });
    for (i, v) in done.into_iter().flatten() {
        if let Some(o) = pixels.get_mut(i as usize) {
            *o = v;
        }
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let (a, b) = ((fin(p.f("lower"), 25.0) / 100.0) as f32, (fin(p.f("upper"), 80.0) / 100.0) as f32);
    let (lo, hi) = (a.min(b), a.max(b));
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let dir = p.e("direction").min(3);
    let sort = Sort {
        lo,
        hi,
        which: p.e("key"),
        max_len: (fin(p.f("maxLength"), 0.0).max(0.0) * s).round() as usize,
        descending: dir % 2 == 1,
        outside: p.e("range") == 1,
        restarts: (fin(p.f("restarts"), 0.0).clamp(0.0, 1000.0) / 1000.0 / s.max(1.0)) as f32,
        seed: fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32,
        soften: (fin(p.f("soften"), 0.0).clamp(0.0, 1000.0) * s) as f32,
    };
    let shape = p.e("lines");
    let turn = fin(p.f("sortAngle"), 0.0).rem_euclid(360.0);
    let orig: Vec<Px> = par::to_vec(frame.pixels);
    if shape == 0 && turn == 0.0 && dir < 2 {
        par::rows(frame.pixels, w, |y0, band| {
            for (j, row) in band.chunks_exact_mut(w).enumerate() {
                sort.line(row, (y0 + j) as u32);
            }
        });
    } else if shape == 0 && turn == 0.0 {
        // Columns as rows of a transposed copy, sorted at once, then transposed back.
        let mut cols = vec![[0.0f32; 4]; w * h];
        par::rows(&mut cols, h, |x0, band| {
            for (i, col) in band.chunks_exact_mut(h).enumerate() {
                for (y, c) in col.iter_mut().enumerate() {
                    *c = orig[y * w + x0 + i];
                }
                sort.line(col, (x0 + i) as u32);
            }
        });
        par::each(frame.pixels, |i, px| *px = cols[(i % w) * h + i / w]);
    } else if shape == 0 {
        // Along the direction, turned clockwise by Sort Angle.
        let base: f64 = if dir < 2 { 0.0 } else { 90.0 };
        let (sn, cs) = ((base + turn).to_radians() as f32).sin_cos();
        let (wf, hf) = (w as f32, h as f32);
        let low = (-wf * sn).min(0.0) + (hf * cs).min(0.0);
        let high = (-wf * sn).max(0.0) + (hf * cs).max(0.0);
        let count = ((high - low).ceil() as usize).max(1);
        along(frame.pixels, w, count, sort, |x, y| Some(((-x * sn + y * cs - low).max(0.0) as usize, x * cs + y * sn)));
    } else {
        let c = p.point("center", [w as f64, h as f64]);
        let (cx, cy) = (if c[0].is_finite() { c[0].clamp(-1e5, 1e5) as f32 } else { 0.0 }, if c[1].is_finite() { c[1].clamp(-1e5, 1e5) as f32 } else { 0.0 });
        let start = (fin(p.f("startAngle"), 0.0).rem_euclid(360.0) / 360.0) as f32;
        let sweep = (fin(p.f("degrees"), 360.0).clamp(0.0, 360.0) / 360.0) as f32;
        let inner = (fin(p.f("inner"), 0.0).clamp(0.0, 200.0) / 100.0) as f32 * h as f32 / 2.0;
        let far = [(0.0, 0.0), (w as f32, 0.0), (0.0, h as f32), (w as f32, h as f32)].iter().map(|(x, y)| (x - cx).hypot(y - cy)).fold(1.0f32, f32::max);
        // (Turns clockwise from Start Angle, distance) of a pixel, if it is in the sorted part.
        let polar = move |x: f32, y: f32| {
            let r = (x - cx).hypot(y - cy);
            let t = (majestic_core::fast::atan2_turns(y - cy, x - cx) - start).fraction();
            (r >= inner && t <= sweep).then_some((t, r))
        };
        // Rays and rings about a pixel apart (rays: at half the farthest radius).
        let reach = far.min((w + h) as f32 * 2.0);
        let vary = (fin(p.f("vary"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
        let seed = sort.seed;
        let own = move |l: usize| unit(hash2(l as u32, 0x5eed, seed)) * vary;
        let thick = (fin(p.f("thickness"), 1.0).clamp(1.0, 500.0) * s).max(1.0) as f32;
        let length = (fin(p.f("rayLength"), 0.0).clamp(0.0, 200.0) / 100.0) as f32 * h as f32 / 2.0;
        let end = if length > 0.0 { inner + length } else { f32::INFINITY };
        if shape == 1 {
            let count = ((reach * std::f32::consts::PI / thick) as usize).clamp(8, 40_000);
            along(frame.pixels, w, count, sort, |x, y| {
                let (t, r) = polar(x, y)?;
                let l = (t * count as f32) as usize;
                (r <= end && (vary <= 0.0 || r >= inner + own(l) * far)).then_some((l, r))
            });
        } else {
            let count = ((far / thick).ceil() as usize + 1).min(w * h + 200_000);
            along(frame.pixels, w, count, sort, |x, y| {
                polar(x, y).map(|(t, r)| {
                    let l = (r / thick) as usize;
                    (l, if vary > 0.0 { (t - own(l)).fraction() } else { t })
                })
            });
        }
    }
    if mix < 1.0 {
        majestic_core::par::each(frame.pixels, |i, px| {
            for c in 0..4 {
                px[c] = orig[i][c] + (px[c] - orig[i][c]) * mix;
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
