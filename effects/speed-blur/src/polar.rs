//! Zoom and Spin blurs in constant time per pixel, whatever the length.
//!
//! Directional streaks are straight and parallel; Zoom streaks run along rays out of the
//! centre and Spin streaks along circles around it. In each case the picture is read along
//! those paths, each path is averaged with running sums (two lookups per point at any
//! length, as in [`crate::directional_blur`]), and the averaged path is **splatted** back onto
//! the pixel grid:
//!
//! * **Spin**: one ring per pixel of radius, `r = ½, 1½, 2½, …`, each sampled at about one
//!   point per pixel of its circumference. The box runs along the ring (wrapping around), so
//!   a 360° spin is the ring's average.
//! * **Zoom**: rays out of the centre, sampled one pixel apart. Rays are packed densely enough
//!   that neighbours are at most about a pixel apart at the frame's far corner; near the centre
//!   that would be wasteful, so finer rays only start where the coarser ones spread more than a
//!   pixel apart (ray `j` joins at the radius where rays with more trailing zero bits in their
//!   index no longer suffice). The box along a ray runs from `r·f_lo` to `r·f_hi`, uniformly in
//!   distance (a zoom at a steady speed).
//!
//! **Splatting.** Each averaged point is spread onto its 2 × 2 nearest pixels with bilinear
//! weights, and every pixel is divided by the total weight it received. Pixels then get a
//! weighted average of the path points around them, wherever the points are denser or
//! sparser; it softens about as much as one bilinear resampling.

use crate::Motion;
use majestic_core::Image;
use majestic_core::sample::{Edge, Padded};

/// The most path points per frame pixel these may take; past that (a centre far outside the
/// frame, where rings and rays mostly miss it) the pass method is used instead.
pub const MAX_POINTS_PER_PIXEL: f64 = 8.0;

/// Accumulates splatted points.
struct Splat {
    w: usize,
    h: usize,
    acc: Vec<[f32; 4]>,
    weight: Vec<f32>,
}

impl Splat {
    fn new(w: usize, h: usize) -> Splat {
        Splat {
            w,
            h,
            acc: vec![[0.0; 4]; w * h],
            weight: vec![0.0; w * h],
        }
    }

    /// Spread `v` at frame point (`fx`, `fy`) over its 2 × 2 nearest pixel centres.
    #[inline(always)]
    fn add(&mut self, fx: f32, fy: f32, v: [f32; 4]) {
        let (x, y) = (fx - 0.5, fy - 0.5);
        if !(x > -1.0 && y > -1.0 && x < self.w as f32 && y < self.h as f32) {
            return;
        }
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        for (dx, dy, wt) in [
            (0, 0, (1.0 - tx) * (1.0 - ty)),
            (1, 0, tx * (1.0 - ty)),
            (0, 1, (1.0 - tx) * ty),
            (1, 1, tx * ty),
        ] {
            let (px, py) = (x0 + dx, y0 + dy);
            if px < 0 || py < 0 || px as usize >= self.w || py as usize >= self.h || wt <= 0.0 {
                continue;
            }
            let i = py as usize * self.w + px as usize;
            if let (Some(a), Some(s)) = (self.acc.get_mut(i), self.weight.get_mut(i)) {
                *a = [
                    a[0] + v[0] * wt,
                    a[1] + v[1] * wt,
                    a[2] + v[2] * wt,
                    a[3] + v[3] * wt,
                ];
                *s += wt;
            }
        }
    }

    /// The splatted image; pixels no point reached keep `fallback`'s value.
    fn finish(self, fallback: &Image) -> Image {
        let mut out = Image::new(self.w, self.h);
        for (i, o) in out.data.iter_mut().enumerate() {
            let (a, s) = (
                self.acc.get(i).copied().unwrap_or([0.0; 4]),
                self.weight.get(i).copied().unwrap_or(0.0),
            );
            *o = if s > 1e-6 {
                a.map(|v| v / s)
            } else {
                fallback.data.get(i).copied().unwrap_or([0.0; 4])
            };
        }
        out
    }
}

/// Running sums of a path's samples, and the integral from its start to any position `a`
/// (samples as solid cells one unit wide), extended past the end by `tail` (0 for
/// transparent, the last sample for repeat).
struct Prefix {
    sums: Vec<[f64; 4]>,
}

impl Prefix {
    fn new() -> Prefix {
        Prefix { sums: Vec::new() }
    }

    fn fill(&mut self, samples: &[[f32; 4]]) {
        self.sums.clear();
        let mut acc = [0.0f64; 4];
        self.sums.push(acc);
        for p in samples {
            acc = [
                acc[0] + p[0] as f64,
                acc[1] + p[1] as f64,
                acc[2] + p[2] as f64,
                acc[3] + p[3] as f64,
            ];
            self.sums.push(acc);
        }
    }

    /// The integral from 0 to `a`, with `head` before 0 and `tail` past the end (per unit).
    #[inline(always)]
    fn integral(&self, samples: &[[f32; 4]], a: f64, head: [f32; 4], tail: [f32; 4]) -> [f64; 4] {
        let n = samples.len();
        if a <= 0.0 {
            return head.map(|v| v as f64 * a);
        }
        let total = self.sums.get(n).copied().unwrap_or([0.0; 4]);
        if a >= n as f64 {
            let over = a - n as f64;
            return [
                total[0] + tail[0] as f64 * over,
                total[1] + tail[1] as f64 * over,
                total[2] + tail[2] as f64 * over,
                total[3] + tail[3] as f64 * over,
            ];
        }
        let k = a as usize;
        let f = a - k as f64;
        match (self.sums.get(k), samples.get(k)) {
            (Some(s), Some(p)) => [
                s[0] + p[0] as f64 * f,
                s[1] + p[1] as f64 * f,
                s[2] + p[2] as f64 * f,
                s[3] + p[3] as f64 * f,
            ],
            _ => total,
        }
    }
}

/// The distances from `c` to the nearest and farthest points of a `w × h` frame.
fn radii(c: [f64; 2], w: f64, h: f64) -> (f64, f64) {
    let nx = c[0].clamp(0.0, w) - c[0];
    let ny = c[1].clamp(0.0, h) - c[1];
    (nx.hypot(ny), crate::farthest_corner(c, w, h))
}

/// The number of path points [`blur`] would take, to decide whether it is worth it.
pub fn points(motion: Motion, w: usize, h: usize) -> f64 {
    let (c, spin) = match motion {
        Motion::Spin(c) => (c, true),
        Motion::Zoom(c) => (c, false),
        Motion::Directional(_) => return f64::INFINITY,
    };
    let (r_min, r_max) = radii(c, w as f64, h as f64);
    // A centre millions of pixels away: the estimate below would lose all precision.
    if !r_max.is_finite() || r_max >= 1e6 {
        return f64::INFINITY;
    }
    if spin {
        // Rings from r_min to r_max, 2πr points each.
        std::f64::consts::PI * (r_max * r_max - r_min * r_min)
    } else {
        // About one point per pixel of the disc the rays sweep, plus the dense coarse rays.
        2.0 * std::f64::consts::PI * r_max * r_max.max(1.0) / 2.0 + 64.0 * r_max
    }
}

/// Zoom or Spin blur of `img` for `t` from `lo` to `hi` (see [`crate::plan`]).
pub fn blur(img: &Image, motion: Motion, lo: f64, hi: f64, edge: Edge) -> Image {
    let (w, h) = (img.width, img.height);
    let src = Padded::new(img, edge);
    let mut splat = Splat::new(w, h);
    let repeat = edge == Edge::Repeat;
    let mut samples: Vec<[f32; 4]> = Vec::new();
    let mut prefix = Prefix::new();
    match motion {
        Motion::Spin(c) => {
            let (r_min, r_max) = radii(c, w as f64, h as f64);
            let span = (hi - lo).min(std::f64::consts::TAU);
            let first = (r_min - 1.5).floor().max(0.0) as usize;
            let last = (r_max + 1.0).ceil() as usize;
            let (fw, fh) = (w as f32, h as f32);
            for i in first..=last {
                let r = i as f64 + 0.5;
                let n = ((std::f64::consts::TAU * r).ceil() as usize).max(8);
                let step = std::f64::consts::TAU / n as f64;
                // Points m = 0 … n − 1 at angle m·step (clockwise on screen: rows run down),
                // stepped round by rotating (cos, sin) instead of calling the (slow, in the
                // interpreter) trigonometric functions per point.
                let (cs, sn) = (step.cos(), step.sin());
                let (mut ca, mut sa) = (1.0f64, 0.0f64);
                samples.clear();
                for _ in 0..n {
                    let (px, py) = ((c[0] + r * ca) as f32, (c[1] + r * sa) as f32);
                    // Points well outside a transparent frame read nothing.
                    let outside = px < -1.0 || py < -1.0 || px > fw + 1.0 || py > fh + 1.0;
                    samples.push(if outside && !repeat {
                        [0.0; 4]
                    } else {
                        src.at(px, py)
                    });
                    (ca, sa) = (ca * cs - sa * sn, sa * cs + ca * sn);
                }
                prefix.fill(&samples);
                let total = prefix.sums.get(n).copied().unwrap_or([0.0; 4]);
                // Around the ring: the integral wraps, adding the whole ring per turn.
                let integral = |a: f64| {
                    let turns = (a / n as f64).floor();
                    let rest = prefix.integral(&samples, a - turns * n as f64, [0.0; 4], [0.0; 4]);
                    [
                        rest[0] + total[0] * turns,
                        rest[1] + total[1] * turns,
                        rest[2] + total[2] * turns,
                        rest[3] + total[3] * turns,
                    ]
                };
                let (u0, u1) = (lo / step, (lo + span) / step);
                let inv = 1.0 / (u1 - u0).max(1e-9);
                // Point m covers the cell m … m + 1; its centre is at angle (m + ½)·step.
                let (ch, sh) = ((0.5 * step).cos(), (0.5 * step).sin());
                let (mut ca, mut sa) = (ch, sh);
                for m in 0..n {
                    let (px, py) = ((c[0] + r * ca) as f32, (c[1] + r * sa) as f32);
                    (ca, sa) = (ca * cs - sa * sn, sa * cs + ca * sn);
                    if px < -0.5 || py < -0.5 || px > fw + 0.5 || py > fh + 0.5 {
                        continue;
                    }
                    let mc = m as f64 + 0.5;
                    let (a, b) = (integral(mc + u0), integral(mc + u1));
                    let v = [
                        ((b[0] - a[0]) * inv) as f32,
                        ((b[1] - a[1]) * inv) as f32,
                        ((b[2] - a[2]) * inv) as f32,
                        ((b[3] - a[3]) * inv) as f32,
                    ];
                    splat.add(px, py, v);
                }
            }
        }
        Motion::Zoom(c) => {
            let (_, r_max) = radii(c, w as f64, h as f64);
            let (f_lo, f_hi) = (lo.exp(), hi.exp());
            // Rays: a power of two, at least one per pixel of the outermost circumference.
            let need = (std::f64::consts::TAU * (r_max + 1.0)).max(8.0);
            let mut rays = 8usize;
            while (rays as f64) < need && rays < (1 << 24) {
                rays *= 2;
            }
            for j in 0..rays {
                let theta = std::f64::consts::TAU * j as f64 / rays as f64;
                let (dx, dy) = (theta.cos(), theta.sin());
                // Rays whose index has at least t trailing zero bits form a set of rays / 2^t
                // evenly spaced rays; at radius r they are 2πr·2^t / rays pixels apart. A ray
                // with exactly t trailing zeros is needed once the next coarser set (2^(t+1))
                // spreads more than a pixel apart: from r = rays / (2π·2^(t+1)). The 8
                // coarsest rays run from the centre.
                let t = if j == 0 {
                    rays.trailing_zeros()
                } else {
                    j.trailing_zeros()
                };
                let members = rays >> t;
                let start = if members <= 8 {
                    0.0
                } else {
                    (members / 2) as f64 / std::f64::consts::TAU
                };
                // Output points from `start` to just past where the ray leaves the frame.
                let exit = exit_distance(c, [dx, dy], w as f64, h as f64);
                let outer = exit + 1.5;
                if start > outer {
                    continue;
                }
                // Read the ray from start·f_lo to outer·f_hi, one pixel apart, stopping a
                // little past the frame (beyond that it is the transparent outside, or the
                // edge pixel repeated).
                let r_in = (start * f_lo).floor();
                let r_out = (outer * f_hi).min(exit + 2.0).max(r_in + 1.0);
                let count = (r_out - r_in).ceil() as usize + 1;
                samples.clear();
                samples.extend((0..count).map(|k| {
                    let r = r_in + k as f64;
                    src.at((c[0] + r * dx) as f32, (c[1] + r * dy) as f32)
                }));
                prefix.fill(&samples);
                let tail = if repeat {
                    samples.last().copied().unwrap_or([0.0; 4])
                } else {
                    [0.0; 4]
                };
                let head = samples.first().copied().unwrap_or([0.0; 4]);
                // Output points every pixel from `start` out, each the average over
                // r·f_lo … r·f_hi. Sample k covers r_in + k − ½ … r_in + k + ½.
                let mut r = start.max(0.25);
                while r <= outer {
                    let (a0, a1) = (r * f_lo - r_in + 0.5, r * f_hi - r_in + 0.5);
                    let (px, py) = ((c[0] + r * dx) as f32, (c[1] + r * dy) as f32);
                    let v = if a1 - a0 < 1e-6 {
                        src.at(px, py)
                    } else {
                        let (a, b) = (
                            prefix.integral(&samples, a0, head, tail),
                            prefix.integral(&samples, a1, head, tail),
                        );
                        let inv = 1.0 / (a1 - a0);
                        [
                            ((b[0] - a[0]) * inv) as f32,
                            ((b[1] - a[1]) * inv) as f32,
                            ((b[2] - a[2]) * inv) as f32,
                            ((b[3] - a[3]) * inv) as f32,
                        ]
                    };
                    splat.add(px, py, v);
                    r += 1.0;
                }
            }
        }
        Motion::Directional(_) => return img.clone(),
    }
    splat.finish(img)
}

/// How far from `c` along unit direction `d` a ray leaves the `w × h` frame (0 if it starts
/// outside and never enters).
fn exit_distance(c: [f64; 2], d: [f64; 2], w: f64, h: f64) -> f64 {
    let mut t_exit = f64::INFINITY;
    for (p, v, size) in [(c[0], d[0], w), (c[1], d[1], h)] {
        if v.abs() < 1e-12 {
            continue;
        }
        let t = if v > 0.0 { (size - p) / v } else { -p / v };
        t_exit = t_exit.min(t);
    }
    if t_exit.is_finite() {
        t_exit.max(0.0)
    } else {
        0.0
    }
}
