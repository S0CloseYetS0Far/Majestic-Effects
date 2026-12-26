//! Scene cuts: whether two frames of a clip come from different shots.
//!
//! Effects that follow or average the picture over time must not reach past a cut: optical flow
//! "finds" a motion between two shots and smears one into the other, and a brightness average
//! takes in the other scene.
//!
//! Each frame is shrunk to a [`Thumb`] of about 32 × 18 cell averages (kept at half cells). Two
//! thumbs are compared cell by cell, each cell with the best match up to two cells away (a
//! sixteenth of the frame) in half-cell steps, so ordinary motion doesn't count, and once more
//! with the whole picture shifted, for a fast pan.
//! What is left, relative to the pictures' own contrast, is near 0 within a shot. The darker
//! picture is first brightened to the other's level (clipping included), so flashes, flicker and
//! fades aren't cuts.

use crate::Px;

/// Cells along the longer side.
const CELLS: usize = 32;
/// The mismatch from which two frames count as different shots. Over real footage the
/// cuts measured 0.21 to 0.72 (one, between two views of the same place, 0.17), the fastest
/// motion within a shot 0.19 and doubled exposure 0.02.
const LIMIT: f32 = 0.2;

/// A frame shrunk to half cells (about 64 × 36), for [`Thumb::is_cut`].
#[derive(Clone, Debug)]
pub struct Thumb {
    w: usize,
    h: usize,
    d: Vec<Px>,
}

impl Thumb {
    pub fn new(px: &[Px], width: usize, height: usize) -> Thumb {
        let long = width.max(height);
        if long == 0 || px.len() != width * height {
            return Thumb { w: 0, h: 0, d: Vec::new() };
        }
        let cells = |n: usize| ((2 * CELLS * n) as f64 / long as f64).round().clamp(1.0, n.max(1) as f64) as usize;
        let (w, h) = (cells(width), cells(height));
        // At most about four samples each way in a half cell: enough for its average, and quick at 4K.
        let (sx, sy) = ((width / w / 4).max(1), (height / h / 4).max(1));
        let d = crate::par::map(w * h, |i| {
            let (cx, cy) = (i % w, i / w);
            let (mut sum, mut n) = ([0.0f32; 4], 0.0f32);
            for y in (cy * height / h..(cy + 1) * height / h).step_by(sy) {
                for x in (cx * width / w..(cx + 1) * width / w).step_by(sx) {
                    for (s, v) in sum.iter_mut().zip(px[y * width + x]) {
                        *s += if v.is_finite() { v.clamp(-1e3, 1e3) } else { 0.0 };
                    }
                    n += 1.0;
                }
            }
            sum.map(|v| v / n.max(1.0))
        });
        Thumb { w, h, d }
    }

    /// Whether the picture changes to another shot between `self` and `other`.
    pub fn is_cut(&self, other: &Thumb) -> bool {
        self.mismatch(other) > LIMIT
    }

    fn mean(d: &[Px]) -> Px {
        let mut s = [0.0f32; 4];
        d.iter().for_each(|p| (0..4).for_each(|c| s[c] += p[c]));
        s.map(|v| v / d.len().max(1) as f32)
    }

    /// The average squared distance from the average colour.
    fn spread(d: &[Px]) -> f32 {
        let m = Self::mean(d);
        d.iter().map(|p| (0..4).map(|c| (p[c] - m[c]).powi(2)).sum::<f32>()).sum::<f32>() / d.len().max(1) as f32
    }

    /// `d` as bright as `like`, clipped at white the way an overexposed picture is.
    fn brightened(d: &[Px], like: &[Px]) -> Vec<Px> {
        let level = |p: &Px| p[0] + p[1] + p[2];
        let white = d.iter().chain(like).flat_map(|p| [p[0], p[1], p[2]]).fold(1.0f32, f32::max);
        let lit = |k: f32| -> Vec<Px> { d.iter().map(|p| [(p[0] * k).min(white), (p[1] * k).min(white), (p[2] * k).min(white), p[3]]).collect() };
        let goal: f32 = like.iter().map(level).sum();
        let (mut lo, mut hi) = (1.0f32, 64.0f32);
        for _ in 0..16 {
            let k = (lo * hi).sqrt();
            if lit(k).iter().map(level).sum::<f32>() < goal { lo = k } else { hi = k }
        }
        lit(lo)
    }

    /// How much of the pictures' contrast has no match in the other one: 0 the same, about 1
    /// nothing in common.
    pub fn mismatch(&self, other: &Thumb) -> f32 {
        if (self.w, self.h) != (other.w, other.h) || self.d.is_empty() {
            return 0.0;
        }
        let light = |d: &[Px]| d.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
        let (mut a, mut b) = (self.d.clone(), other.d.clone());
        let own = Self::spread(&a).max(Self::spread(&b));
        if light(&a) < light(&b) { a = Self::brightened(&a, &b) } else { b = Self::brightened(&b, &a) }
        let contrast = own.max(Self::spread(&a)).max(Self::spread(&b));
        if contrast < 1.2e-3 {
            return 0.0; // nothing to see in either: no motion to go wrong
        }
        let (w, h) = (self.w as isize, self.h as isize);
        // Whole cells at every half-cell position, less the average colour.
        for d in [&mut a, &mut b] {
            let m = Self::mean(d);
            *d = (0..h)
                .flat_map(|y| (0..w).map(move |x| (y, x)))
                .map(|(y, x)| {
                    let at = |j: isize, i: isize| d[(j.min(h - 1) * w + i.min(w - 1)) as usize];
                    let (p, q, r, s) = (at(y, x), at(y, x + 1), at(y + 1, x), at(y + 1, x + 1));
                    [0, 1, 2, 3].map(|c| (p[c] + q[c] + r[c] + s[c]) / 4.0 - m[c])
                })
                .collect();
        }
        // The best match of every cell of `p` in `q`, up to `r` half cells around the shift `g`
        // (of the cells that a shift keeps inside the frame).
        let one_way = |p: &[Px], q: &[Px], g: [isize; 2], r: isize| -> f32 {
            let (mut sum, mut n) = (0.0, 0.0f32);
            for y in (0..h).step_by(2) {
                for x in (0..w).step_by(2) {
                    if !(0..h).contains(&(y + g[1])) || !(0..w).contains(&(x + g[0])) {
                        continue;
                    }
                    let c = p[(y * w + x) as usize];
                    let mut best = f32::INFINITY;
                    for j in g[1] - r..=g[1] + r {
                        let row = (y + j).clamp(0, h - 1) * w;
                        for i in g[0] - r..=g[0] + r {
                            let o = q[(row + (x + i).clamp(0, w - 1)) as usize];
                            best = best.min((0..4).map(|k| (c[k] - o[k]).powi(2)).sum());
                        }
                    }
                    sum += best;
                    n += 1.0;
                }
            }
            sum / n.max(1.0)
        };
        let at = |g: [isize; 2], r: isize| one_way(&a, &b, g, r).max(one_way(&b, &a, [-g[0], -g[1]], r)) / contrast;
        let near = at([0, 0], 4);
        if near <= LIMIT {
            return near;
        }
        // The whole picture moved, up to a third of the frame.
        let (nx, ny) = (w / 12, h / 12);
        let far = crate::par::jobs(((2 * nx + 1) * (2 * ny + 1)) as usize, |k| {
            let k = k as isize;
            at([(k % (2 * nx + 1) - nx) * 4, (k / (2 * nx + 1) - ny) * 4], 2)
        });
        far.into_iter().fold(near, f32::min)
    }
}

/// Whether `a` and `b`, two frames of a clip, come from different shots.
pub fn between(a: &[Px], b: &[Px], width: usize, height: usize) -> bool {
    Thumb::new(a, width, height).is_cut(&Thumb::new(b, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 160;
    const H: usize = 90;

    /// A picture of coloured blobs, `seed` picks which; shifted by `(dx, dy)`, times `gain`.
    fn shot(seed: u32, dx: f32, dy: f32, gain: f32) -> Vec<Px> {
        let blob = |k: u32| {
            let r = |j: u32| crate::noise::unit(crate::noise::hash2(k, j, seed));
            ([r(0) * 200.0 - 20.0, r(1) * 110.0 - 10.0], 8.0 + 14.0 * r(2), [r(3), r(4), r(5)])
        };
        let blobs: Vec<_> = (0..24).map(blob).collect();
        (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f32 - dx, (i / W) as f32 - dy);
                let c = blobs.iter().rev().find(|(p, r, _)| (x - p[0]).hypot(y - p[1]) < *r).map_or([0.3, 0.4, 0.5], |b| b.2);
                [(c[0] * gain).min(1.0), (c[1] * gain).min(1.0), (c[2] * gain).min(1.0), 1.0]
            })
            .collect()
    }

    #[test]
    fn different_shots_are_cuts() {
        for s in 0..12 {
            assert!(between(&shot(s, 0.0, 0.0, 1.0), &shot(s + 100, 0.0, 0.0, 1.0), W, H), "shots {s}");
        }
    }

    #[test]
    fn motion_flicker_and_fades_are_not() {
        for s in 0..12 {
            let a = shot(s, 0.0, 0.0, 1.0);
            for (dx, dy, gain) in [(0.0, 0.0, 1.0), (7.0, -4.0, 1.0), (-28.0, 6.0, 1.0), (0.0, 0.0, 2.0), (2.0, 0.0, 0.4), (0.0, 0.0, 0.02)] {
                let b = shot(s, dx, dy, gain);
                assert!(!between(&a, &b, W, H) && !between(&b, &a, W, H), "shot {s} moved {dx},{dy} × {gain}");
            }
        }
    }

    #[test]
    fn odd_pictures_are_no_cuts_and_do_not_panic() {
        let flat = vec![[0.5, 0.5, 0.5, 1.0]; W * H];
        assert!(!between(&flat, &vec![[0.1, 0.1, 0.1, 1.0]; W * H], W, H));
        for v in [f32::NAN, f32::INFINITY, -1e30] {
            between(&vec![[v; 4]; W * H], &shot(1, 0.0, 0.0, 1.0), W, H);
        }
        for (w, h) in [(0, 0), (1, 1), (1, 40), (700, 1), (3, 2)] {
            assert!(!between(&vec![[0.2; 4]; w * h], &vec![[0.9; 4]; w * h], w, h), "{w} × {h}");
        }
        assert!(!between(&flat, &flat[..10], W, H));
    }
}
