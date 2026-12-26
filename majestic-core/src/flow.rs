//! Dense optical flow (where every pixel moved between two frames), the motion-path blur that
//! follows it, and a colour view of the vectors.
//!
//! ## The flow: coarse-to-fine Lucas–Kanade
//!
//! The method is the textbook one (Lucas & Kanade 1981, made coarse-to-fine as in Bouguet's
//! pyramidal tracker, and evaluated densely, for every pixel, with box-filtered sums).
//!
//! 1. **Feature picture.** Each frame becomes one grey channel, `0.7 · luma + 0.3 · alpha` of
//!    the premultiplied pixels, so a shape moving over transparency is tracked too.
//! 2. **Pyramid.** The feature picture is halved (a [1, 3, 3, 1] filter, so fine texture
//!    doesn't alias) until it is about 16 pixels
//!    small. Motion of 100 pixels is only 3 pixels five levels up, where the method (which
//!    assumes small motion) works; each finer level then refines what the coarser one found.
//! 3. **Brightness constancy.** A point keeps its brightness as it moves:
//!    `B(x + d) = A(x)`. Linearised around the current guess `d` (with `B` warped by `d`):
//!
//!    ```text
//!    Ix·du + Iy·dv + It = 0,   It = B(x + d) − A(x),  (Ix, Iy) = gradient of (A + B(x + d)) / 2
//!    ```
//!
//!    One equation, two unknowns: the "aperture problem". Lucas–Kanade assumes the motion is
//!    the same over a small window and solves the window's equations by least squares:
//!
//!    ```text
//!    | ΣIx²+λ  ΣIxIy  | |du|     |ΣIxIt|
//!    | ΣIxIy  ΣIy²+λ  | |dv| = − |ΣIyIt|
//!    ```
//!
//!    The sums are window means (a separable box filter, so their cost doesn't depend on the
//!    window). `λ` is a small Tikhonov term, 3 % of the level's mean gradient energy: where
//!    the picture is flat the matrix is nearly singular, and `λ` makes the update small there, so flat areas keep the motion that the
//!    coarser levels and the neighbourhood gave them instead of picking up noise.
//! 4. **Iterate.** Each level runs a few warp-and-solve rounds, then a 3 × 3 median of the
//!    vectors (it removes overshoots before they spread; Sun, Roth & Black, "Secrets of Optical
//!    Flow Estimation", 2010). Then the vectors are doubled and carried down to the next finer
//!    level (bilinear upsampling).
//!
//! *Vector Detail* stops the refinement one or two levels above full resolution (half or
//! quarter resolution, 4 or 16 times less work) and upsamples the result. It is also a pixel
//! budget ([`DETAIL_PIXELS`]): Full, Half and Quarter refine at no more than about 1080p,
//! 960 × 540 and 480 × 270 pixels, so a 4K frame starts a level further up and costs what
//! 1080p does. *Smoothness* is the
//! window radius: larger windows give steadier, softer vectors.
//!
//! ## The motion-path blur
//!
//! A camera with its shutter open for a fraction `s` of a frame records, at pixel `x`, what
//! passes over `x` during that time. With `F⁺` the motion to the next frame and `F⁻` to the
//! previous one, the point seen at `x` a time `τ` (in frames) after the centre of the shutter
//! was at `x − τ·F⁺` (`x − |τ|·F⁻` before it). [`path_blur`] averages the picture at those
//! points for `τ` spread evenly over `[−s/2, s/2]`, with as many samples as the path is
//! pixels long (up to a limit), so still areas cost one sample and stay perfectly sharp. Using
//! both vectors lets a curved or accelerating path bend. Like any blur from estimated vectors it
//! works best on moderate motion; edges of fast objects over a still background can look cut.

use crate::sample::{Edge, Padded};
use crate::{Image, Px, fast, par};

/// A motion field: for each pixel, how far (in pixels) it moves, `[dx, dy]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub width: usize,
    pub height: usize,
    pub d: Vec<[f32; 2]>,
}

impl Flow {
    /// No motion anywhere.
    pub fn zero(width: usize, height: usize) -> Flow {
        Flow {
            width,
            height,
            d: vec![[0.0; 2]; width * height],
        }
    }

    /// The field reversed (`−d`): an approximation of the motion the other way.
    pub fn negated(&self) -> Flow {
        Flow {
            width: self.width,
            height: self.height,
            d: par::map(self.d.len(), |i| [-self.d[i][0], -self.d[i][1]]),
        }
    }

    /// A copy with every vector times `k`.
    pub fn scaled(&self, k: f32) -> Flow {
        Flow {
            width: self.width,
            height: self.height,
            d: par::map(self.d.len(), |i| [self.d[i][0] * k, self.d[i][1] * k]),
        }
    }

    /// The vector at a fractional point, bilinear, clamped to the edge.
    pub fn at(&self, fx: f32, fy: f32) -> [f32; 2] {
        bilerp2(&self.d, self.width, self.height, fx - 0.5, fy - 0.5)
    }
}

/// How the flow is estimated.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Pyramid levels left out at the fine end: 0 = full resolution, 1 = half, 2 = quarter.
    pub detail: usize,
    /// Window radius in pixels of the finest level computed.
    pub window: usize,
    /// Warp-and-solve rounds per level.
    pub iterations: usize,
    /// The longest vector kept, in full-resolution pixels (longer ones are shortened).
    pub limit: f32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            detail: 1,
            window: 3,
            iterations: 3,
            limit: 1000.0,
        }
    }
}

impl Settings {
    /// Settings from an effect's *Vector Detail* (0 Full, 1 Half, 2 Quarter), *Vector
    /// Smoothness* (window radius) and *Motion Limit* (layer pixels), for a buffer at preview
    /// `scale`. *Vector Detail* counts from the buffer being rendered, as every other size in
    /// EffectCraft does: at Half preview resolution the vectors are refined at half of the
    /// already halved buffer, so the flow (the costly part) takes a quarter of the work and the
    /// preview gets the speed-up it is asked for. (Until 1.8.0 the levels the preview had
    /// dropped were taken back, which kept the vectors' absolute detail but made a Half preview
    /// cost as much flow as Full.) Final renders at Full are unchanged.
    pub fn from_params(detail: usize, smoothness: f64, limit: f64, scale: f64) -> Settings {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let window = if smoothness.is_finite() {
            smoothness.round().clamp(1.0, 16.0) as usize
        } else {
            3
        };
        let limit = if limit.is_finite() {
            (limit * scale).max(0.0) as f32
        } else {
            1000.0
        };
        Settings {
            detail: detail.min(2),
            window,
            iterations: 3,
            limit,
        }
    }
}

/// The grey picture the flow is computed on: `0.7 · luma + 0.3 · alpha` (premultiplied).
pub fn feature(px: &[Px]) -> Vec<f32> {
    let mut out = vec![0.0f32; px.len()];
    // In runs of 4096 values on every core (each value depends on its own pixel only).
    const RUN: usize = 4096;
    par::rows(&mut out, RUN, |r0, band| {
        let start = r0 * RUN;
        if let Some(src) = px.get(start..start + band.len()) {
            for (o, p) in band.iter_mut().zip(src) {
                *o = 0.7 * (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) + 0.3 * p[3];
            }
        }
    });
    out
}

/// One pyramid level of a grey picture.
struct Level {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

/// Half size with the [1, 3, 3, 1] / 8 filter in both directions (taps at 2x − 1 … 2x + 2,
/// edges repeated): smoother than a 2 × 2 mean, so fine texture doesn't alias into false coarse
/// detail that the coarse levels would then track.
fn half(l: &Level) -> Level {
    let (w2, h2) = (l.w.div_ceil(2), l.h.div_ceil(2));
    let (w, h) = (l.w, l.h);
    const K: [f32; 4] = [0.125, 0.375, 0.375, 0.125];
    let tap = |c: usize, k: usize, n: usize| (2 * c + k).saturating_sub(1).min(n - 1);
    // Rows first (full height, half width), then columns. Output column x reads input columns
    // 2x − 1 … 2x + 2; only the first and last outputs can reach past the edge.
    let mut mid = vec![0.0f32; w2 * h];
    par::rows(&mut mid, w2, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w2)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let Some(src) = l.data.get(y * w..y * w + w) else {
                continue;
            };
            for (x, o) in row.iter_mut().enumerate() {
                *o = if x >= 1 && 2 * x + 2 < w {
                    let j = 2 * x - 1;
                    K[0] * src[j] + K[1] * src[j + 1] + K[2] * src[j + 2] + K[3] * src[j + 3]
                } else {
                    (0..4)
                        .map(|k| K[k] * src.get(tap(x, k, w)).copied().unwrap_or(0.0))
                        .sum()
                };
            }
        }
    });
    let mut data = vec![0.0f32; w2 * h2];
    par::rows(&mut data, w2, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w2)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let rows = [tap(y, 0, h), tap(y, 1, h), tap(y, 2, h), tap(y, 3, h)];
            let (Some(r0), Some(r1), Some(r2), Some(r3)) = (
                mid.get(rows[0] * w2..rows[0] * w2 + w2),
                mid.get(rows[1] * w2..rows[1] * w2 + w2),
                mid.get(rows[2] * w2..rows[2] * w2 + w2),
                mid.get(rows[3] * w2..rows[3] * w2 + w2),
            ) else {
                continue;
            };
            for ((((o, a), b), c), e) in row.iter_mut().zip(r0).zip(r1).zip(r2).zip(r3) {
                *o = K[0] * a + K[1] * b + K[2] * c + K[3] * e;
            }
        }
    });
    Level { w: w2, h: h2, data }
}

/// The pyramid: level 0 is the picture, each next level half the size, down to about 16 px.
fn pyramid(data: Vec<f32>, w: usize, h: usize) -> Vec<Level> {
    let mut levels = vec![Level { w, h, data }];
    while levels.len() < 9 {
        let Some(last) = levels.last() else { break };
        if last.w.min(last.h) < 32 {
            break;
        }
        let next = half(last);
        levels.push(next);
    }
    levels
}

/// Bilinear sample of a vector field at pixel-centre coordinates (`x = 0` is the first
/// pixel's centre), clamped to the edge.
#[inline(always)]
fn bilerp2(d: &[[f32; 2]], w: usize, h: usize, x: f32, y: f32) -> [f32; 2] {
    if w == 0 || h == 0 {
        return [0.0; 2];
    }
    let x = fast::clamp(x, 0.0, (w - 1) as f32);
    let y = fast::clamp(y, 0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (x - x0 as f32, y - y0 as f32);
    let g = |xx: usize, yy: usize| d.get(yy * w + xx).copied().unwrap_or([0.0; 2]);
    let (a, b, c, e) = (g(x0, y0), g(x1, y0), g(x0, y1), g(x1, y1));
    let mut o = [0.0; 2];
    for i in 0..2 {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bot = c[i] + (e[i] - c[i]) * tx;
        o[i] = top + (bot - top) * ty;
    }
    o
}

/// Box mean of radius `r` along rows then columns (edge pixels repeated), in place; `other` is
/// a second buffer of the same size, swapped with `d`.
fn box_mean<const N: usize>(d: &mut Vec<[f32; N]>, other: &mut Vec<[f32; N]>, w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 || other.len() != d.len() {
        return;
    }
    let inv = 1.0 / (2 * r + 1) as f32;
    // Rows: a running sum over a copy of the row padded with `r` repeated edge pixels each side
    // (so the loop has no edge cases), adding the pixel entering the window and dropping the
    // one leaving.
    par::rows(d, w, |_, band| {
        let mut line = vec![[0.0f32; N]; w + 2 * r + 1];
        for row in band.chunks_exact_mut(w) {
            let (Some(first), Some(last)) = (row.first().copied(), row.last().copied()) else {
                continue;
            };
            for (i, slot) in line.iter_mut().enumerate() {
                *slot = if i < r {
                    first
                } else if i < r + w {
                    row[i - r]
                } else {
                    last
                };
            }
            let mut s = [0.0f32; N];
            for v in &line[..2 * r + 1] {
                for c in 0..N {
                    s[c] += v[c];
                }
            }
            for (x, o) in row.iter_mut().enumerate() {
                let (add, sub) = (line[x + 2 * r + 1], line[x]);
                for c in 0..N {
                    o[c] = s[c] * inv;
                    s[c] += add[c] - sub[c];
                }
            }
        }
    });
    // Columns: each band of rows starts its own window from the unfiltered-by-columns buffer.
    std::mem::swap(d, other);
    let src = &*other;
    par::rows(d, w, |y0, band| {
        let rows = band.len() / w;
        let row_at = |y: isize| {
            let y = y.clamp(0, h as isize - 1) as usize;
            src.get(y * w..y * w + w).unwrap_or(&[])
        };
        let mut s = vec![[0.0f32; N]; w];
        for i in -(r as isize)..=(r as isize) {
            for (acc, v) in s.iter_mut().zip(row_at(y0 as isize + i)) {
                for c in 0..N {
                    acc[c] += v[c];
                }
            }
        }
        for j in 0..rows {
            let y = (y0 + j) as isize;
            if let Some(out) = band.get_mut(j * w..j * w + w) {
                for (o, acc) in out.iter_mut().zip(&s) {
                    for c in 0..N {
                        o[c] = acc[c] * inv;
                    }
                }
            }
            let (add, sub) = (row_at(y + r as isize + 1), row_at(y - r as isize));
            for ((acc, a), b) in s.iter_mut().zip(add).zip(sub) {
                for c in 0..N {
                    acc[c] += a[c] - b[c];
                }
            }
        }
    });
}

/// Vectors of a `ws × hs` field carried to `wd × hd`, times `k` (2 per pyramid level).
/// Bilinear, done separably: the column positions and weights are worked out once, each source
/// row is interpolated across once (kept while consecutive output rows share it), and each
/// output pixel is one lerp between two such rows. The same values as sampling every output
/// pixel with [`bilerp2`], in far fewer instructions.
fn upsample(f: &[[f32; 2]], ws: usize, hs: usize, wd: usize, hd: usize, k: f32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; wd * hd];
    if ws == 0 || hs == 0 || f.len() != ws * hs {
        return out;
    }
    let (sx, sy) = (ws as f32 / wd as f32, hs as f32 / hd as f32);
    // Where each output column reads: (left column, right column, weight of the right one).
    let cols: Vec<(usize, usize, f32)> = (0..wd)
        .map(|x| {
            let fx = fast::clamp((x as f32 + 0.5) * sx - 0.5, 0.0, (ws - 1) as f32);
            let x0 = fx as usize;
            (x0, (x0 + 1).min(ws - 1), fx - x0 as f32)
        })
        .collect();
    let across = |y: usize, line: &mut Vec<[f32; 2]>| {
        let src = &f[y * ws..y * ws + ws];
        for (o, &(x0, x1, t)) in line.iter_mut().zip(&cols) {
            let (a, b) = (src[x0], src[x1]);
            *o = [
                (a[0] + (b[0] - a[0]) * t) * k,
                (a[1] + (b[1] - a[1]) * t) * k,
            ];
        }
    };
    par::rows(&mut out, wd, |y0, band| {
        let (mut top, mut bot) = (vec![[0.0f32; 2]; wd], vec![[0.0f32; 2]; wd]);
        let (mut have_top, mut have_bot) = (usize::MAX, usize::MAX);
        for (y, row) in band
            .chunks_exact_mut(wd)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let fy = fast::clamp((y as f32 + 0.5) * sy - 0.5, 0.0, (hs - 1) as f32);
            let ya = fy as usize;
            let (yb, t) = ((ya + 1).min(hs - 1), fy - ya as f32);
            if have_top != ya {
                if have_bot == ya {
                    std::mem::swap(&mut top, &mut bot);
                    have_bot = usize::MAX;
                } else {
                    across(ya, &mut top);
                }
                have_top = ya;
            }
            if have_bot != yb {
                across(yb, &mut bot);
                have_bot = yb;
            }
            for ((o, a), b) in row.iter_mut().zip(&top).zip(&bot) {
                *o = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            }
        }
    });
    out
}

#[inline(always)]
fn sort3(a: f32, b: f32, c: f32) -> [f32; 3] {
    let (lo, hi) = (fast::min(a, b), fast::max(a, b));
    let (mid, top) = (fast::min(hi, c), fast::max(hi, c));
    [fast::min(lo, mid), fast::max(lo, mid), top]
}

#[inline(always)]
fn med3(a: f32, b: f32, c: f32) -> f32 {
    fast::max(fast::min(a, b), fast::min(fast::max(a, b), c))
}

/// The median of a 3 × 3 block from its three columns, each already sorted (low, mid, high):
/// `med3(max of the lows, med3 of the mids, min of the highs)`. This is exact (the classic
/// column-sorting shortcut for running medians), and each column's sort is shared by the three
/// pixels that use it.
#[inline(always)]
fn med9_cols(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let lo = fast::max(fast::max(a[0], b[0]), c[0]);
    let mid = med3(a[1], b[1], c[1]);
    let hi = fast::min(fast::min(a[2], b[2]), c[2]);
    med3(lo, mid, hi)
}

/// A 3 × 3 median of each vector component (edges repeated). Lucas–Kanade's warp-and-solve
/// rounds can overshoot where the picture changes faster than the motion; a median after each
/// level removes those outliers before the next level builds on them (the key step in Sun, Roth
/// & Black, "Secrets of Optical Flow Estimation", 2010).
fn median3(d: &mut [[f32; 2]], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let src = d.to_vec();
    par::rows(d, w, |y0, band| {
        let mut cols = vec![[[0.0f32; 3]; 2]; w];
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let (ya, yb) = (y.saturating_sub(1), (y + 1).min(h - 1));
            let (Some(r0), Some(r1), Some(r2)) = (
                src.get(ya * w..ya * w + w),
                src.get(y * w..y * w + w),
                src.get(yb * w..yb * w + w),
            ) else {
                continue;
            };
            for (((c, p), q), r) in cols.iter_mut().zip(r0).zip(r1).zip(r2) {
                c[0] = sort3(p[0], q[0], r[0]);
                c[1] = sort3(p[1], q[1], r[1]);
            }
            for (x, o) in row.iter_mut().enumerate() {
                let (a, b, c) = (cols[x.saturating_sub(1)], cols[x], cols[(x + 1).min(w - 1)]);
                o[0] = med9_cols(a[0], b[0], c[0]);
                o[1] = med9_cols(a[1], b[1], c[1]);
            }
        }
    });
}

/// The regularising term λ (see the module notes), relative to the level's mean gradient
/// energy: areas with under a few percent of the picture's typical texture lean on the coarser
/// levels' motion. (A fixed λ would swamp the gentle gradients of large, smooth shapes.)
const LAMBDA: f32 = 0.03;
/// The most a single warp-and-solve round moves a vector, in pixels of its level.
const MAX_STEP: f32 = 2.0;

/// Lucas–Kanade rounds at one level: refine `d` (motion from `a` to `b`).
fn refine(a: &Level, b: &Level, d: &mut [[f32; 2]], window: usize, iterations: usize) {
    let (w, h) = (a.w, a.h);
    let mut warped = vec![0.0f32; w * h];
    let mut sums = vec![[0.0f32; 5]; w * h];
    let mut other = vec![[0.0f32; 5]; w * h];
    for _ in 0..iterations {
        // B pulled back along the current vectors: bilinear, with a plain four-pixel read when
        // the point is inside (nearly always).
        {
            let dd = &*d;
            let bd = &b.data;
            let ad = &a.data;
            let (fw, fh) = ((w - 1) as f32, (h - 1) as f32);
            par::rows(&mut warped, w, |y0, band| {
                for (y, row) in band
                    .chunks_exact_mut(w)
                    .enumerate()
                    .map(|(i, r)| (y0 + i, r))
                {
                    let Some(vs) = dd.get(y * w..y * w + w) else {
                        continue;
                    };
                    for ((x, o), v) in row.iter_mut().enumerate().zip(vs) {
                        let (sx, sy) = (x as f32 + v[0], y as f32 + v[1]);
                        *o = if sx >= 0.0 && sy >= 0.0 && sx < fw && sy < fh {
                            let (x0, y0) = (sx as usize, sy as usize);
                            let (tx, ty) = (sx - x0 as f32, sy - y0 as f32);
                            let i = y0 * w + x0;
                            let (p, q, r, t) = (bd[i], bd[i + 1], bd[i + w], bd[i + w + 1]);
                            let top = p + (q - p) * tx;
                            let bot = r + (t - r) * tx;
                            top + (bot - top) * ty
                        } else {
                            // The point is past the edge of B, where B is unknown: repeating its
                            // edge would invent a difference (and motion) that spreads through
                            // the coarse levels. Read A itself instead, so It = 0 there and the
                            // vector keeps what its neighbourhood and the coarser levels say.
                            ad.get(y * w + x).copied().unwrap_or(0.0)
                        };
                    }
                }
            });
        }
        // Per-pixel products of the gradients and the difference, from central differences of
        // the mean picture (A + warped B) / 2. Three rows of A + B roll down each band of rows
        // (the bands run in parallel; every value is computed exactly as in one pass).
        {
            let wp = &warped;
            let sum = |yy: usize, out: &mut [f32]| {
                if let (Some(ra), Some(rb)) =
                    (a.data.get(yy * w..yy * w + w), wp.get(yy * w..yy * w + w))
                {
                    for ((o, p), q) in out.iter_mut().zip(ra).zip(rb) {
                        *o = p + q;
                    }
                }
            };
            par::rows(&mut sums, w, |y0, band| {
                let (mut up, mut mid, mut down) =
                    (vec![0.0f32; w], vec![0.0f32; w], vec![0.0f32; w]);
                sum(y0.saturating_sub(1), &mut up);
                sum(y0, &mut mid);
                for (i, out) in band.chunks_exact_mut(w).enumerate() {
                    let y = y0 + i;
                    sum((y + 1).min(h - 1), &mut down);
                    let (Some(ra), Some(rb)) =
                        (a.data.get(y * w..y * w + w), wp.get(y * w..y * w + w))
                    else {
                        continue;
                    };
                    for (x, o) in out.iter_mut().enumerate() {
                        let ix = (mid[(x + 1).min(w - 1)] - mid[x.saturating_sub(1)]) * 0.25;
                        let iy = (down[x] - up[x]) * 0.25;
                        let it = rb[x] - ra[x];
                        *o = [ix * ix, ix * iy, iy * iy, ix * it, iy * it];
                    }
                    // Roll the three rows down one.
                    std::mem::swap(&mut up, &mut mid);
                    std::mem::swap(&mut mid, &mut down);
                }
            });
        }
        box_mean(&mut sums, &mut other, w, h, window);
        // Summed row by row, so any number of threads gives the same number.
        let of = |y: usize| sums[y * w..y * w + w].iter().map(|m| f64::from(m[0] + m[2])).sum::<f64>();
        let rows = par::jobs(h.div_ceil(16), |b| (b * 16..(b * 16 + 16).min(h)).map(of).collect::<Vec<_>>());
        let energy = rows.iter().flatten().sum::<f64>() / (w * h).max(1) as f64;
        let lambda = (LAMBDA as f64 * energy) as f32 + 1e-9;
        // Solve the 2 × 2 system per pixel and step the vectors (rows in parallel).
        let sm = &sums;
        par::rows(d, w, |y0, band| {
            let Some(ms) = sm.get(y0 * w..y0 * w + band.len()) else {
                return;
            };
            for (v, m) in band.iter_mut().zip(ms) {
                let (a11, a12, a22) = (m[0] + lambda, m[1], m[2] + lambda);
                let (b1, b2) = (m[3], m[4]);
                let det = a11 * a22 - a12 * a12;
                if det <= 1e-12 {
                    continue;
                }
                let inv = 1.0 / det;
                let du = (a12 * b2 - a22 * b1) * inv;
                let dv = (a12 * b1 - a11 * b2) * inv;
                v[0] += fast::clamp(du, -MAX_STEP, MAX_STEP);
                v[1] += fast::clamp(dv, -MAX_STEP, MAX_STEP);
            }
        });
    }
    median3(d, w, h);
}

/// The feature pyramid of one frame, built once and shared by every flow it takes part in.
pub struct Pyramid {
    levels: Vec<Level>,
    width: usize,
    height: usize,
}

impl Pyramid {
    pub fn new(px: &[Px], width: usize, height: usize) -> Pyramid {
        Pyramid {
            levels: pyramid(feature(px), width, height),
            width,
            height,
        }
    }

    /// Bytes the pyramid holds (for [`crate::flowcache`]'s budget).
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.data.len() * 4).sum::<usize>() + std::mem::size_of::<Pyramid>()
    }

    /// The motion from this frame to `to` (same size).
    pub fn flow_to(&self, to: &Pyramid, s: &Settings) -> Flow {
        if to.width != self.width || to.height != self.height {
            return Flow::zero(self.width, self.height);
        }
        estimate(&self.levels, &to.levels, self.width, self.height, s)
    }
}

/// Built pyramids of one frame pair, so both directions can share them.
pub struct Pair {
    a: Pyramid,
    b: Pyramid,
}

impl Pair {
    /// Feature pyramids of two `width × height` frames.
    pub fn new(a: &[Px], b: &[Px], width: usize, height: usize) -> Pair {
        Pair {
            a: Pyramid::new(a, width, height),
            b: Pyramid::new(b, width, height),
        }
    }

    /// The motion from the first frame to the second (`backward = false`) or the other way.
    pub fn flow(&self, s: &Settings, backward: bool) -> Flow {
        if backward {
            self.b.flow_to(&self.a, s)
        } else {
            self.a.flow_to(&self.b, s)
        }
    }
}

/// The most pixels the vectors are refined at. Larger frames (beyond 4K UHD) start one or more
/// levels coarser, so an 8K or larger working frame costs about what 4K does; the vectors are
/// still upsampled to the full frame, and motion blur hides the lost vector detail.
pub const MAX_FLOW_PIXELS: usize = 3840 * 2160 + 1024 * 64;

/// The most pixels the vectors are refined at for each *Vector Detail* (Full, Half, Quarter):
/// about 1080p, 960 × 540 and 480 × 270 (6 % slack, so those exact sizes fit). Up to 1080p
/// frames the detail levels alone decide, as before; a larger frame (2.5K, 4K, a 4K preview at
/// Full) starts further up its pyramid, so its vectors cost what a 1080p frame's do instead of
/// 4 to 16 times more. Motion blur and in-betweens are smooth at that density: the vectors are
/// upsampled to the whole frame either way.
pub const DETAIL_PIXELS: [usize; 3] = [2_200_000, 550_000, 140_000];

/// The finest pyramid level the vectors are refined at: `detail` levels up from full
/// resolution, and further up while that level has more than `cap` pixels.
fn finest_level(levels: &[Level], detail: usize, cap: usize) -> usize {
    let top = levels.len().saturating_sub(1);
    let mut base = detail.min(top);
    while base < top && levels[base].w.saturating_mul(levels[base].h) > cap {
        base += 1;
    }
    base
}

/// Motion from `a` to `b` over their pyramids, upsampled to `width × height`.
fn estimate(a: &[Level], b: &[Level], width: usize, height: usize, s: &Settings) -> Flow {
    if width == 0 || height == 0 || a.is_empty() || a.len() != b.len() {
        return Flow::zero(width, height);
    }
    let top = a.len() - 1;
    let cap = DETAIL_PIXELS
        .get(s.detail)
        .copied()
        .unwrap_or(DETAIL_PIXELS[2])
        .min(MAX_FLOW_PIXELS);
    let base = finest_level(a, s.detail, cap);
    let (mut w, mut h) = (a[top].w, a[top].h);
    let mut d = vec![[0.0f32; 2]; w * h];
    for lv in (base..=top).rev() {
        let (la, lb) = (&a[lv], &b[lv]);
        if la.w != w || la.h != h {
            d = upsample(&d, w, h, la.w, la.h, 2.0);
            (w, h) = (la.w, la.h);
        }
        // The finest level uses the chosen window; the coarser ones at least radius 5, because
        // that is where large motion is found and a small window there locks onto the wrong
        // match. Never more than a quarter of the level.
        let want = if lv == base {
            s.window.max(1)
        } else {
            s.window.max(5)
        };
        let r = want.min(w.min(h) / 4).max(1);
        refine(la, lb, &mut d, r, s.iterations.max(1));
    }
    let k = (1u32 << base) as f32;
    let mut d = if base == 0 {
        d
    } else {
        upsample(&d, w, h, width, height, k)
    };
    let limit = s.limit.max(0.0);
    par::rows(&mut d, width, |_, band| {
        for v in band {
            let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
            if !len.is_finite() {
                *v = [0.0; 2];
            } else if len > limit {
                let k = limit / len;
                *v = [v[0] * k, v[1] * k];
            }
        }
    });
    Flow { width, height, d }
}

/// Frames up to this many pixels (1080p) take one blur sample per pixel of streak.
const BLUR_SPACING_PIXELS: f32 = 1920.0 * 1080.0;

/// Average `img` along each pixel's motion path while a shutter is open for `shutter` frames
/// (0.5 = a 180° shutter), centred on this frame: `ahead` is the motion to the next frame,
/// `behind` to the previous one (see the module notes). Up to `max_samples` samples a pixel.
pub fn path_blur(
    img: &Image,
    ahead: &Flow,
    behind: &Flow,
    shutter: f32,
    max_samples: usize,
    edge: Edge,
) -> Vec<Px> {
    let (w, h) = (img.width, img.height);
    let mut out = par::to_vec(&img.data);
    if shutter <= 0.0 || w == 0 || h == 0 || ahead.d.len() != w * h || behind.d.len() != w * h {
        return out;
    }
    let src = Padded::new(img, edge);
    let max = max_samples.clamp(1, 256);
    let half = 0.5 * shutter;
    // One sample per `spacing` pixels of streak: 1 up to 1080p, and on larger frames as many
    // as the same streak has at 1080p (2 px apart at 4K), so a 4K frame isn't sampled 2 × 2
    // times as densely for the same look.
    let spacing = ((w * h) as f32 / BLUR_SPACING_PIXELS).sqrt().max(1.0);
    par::tiles(&mut out, w, |x, y, o| {
        let i = y * w + x;
        let (fa, fb) = (
            ahead.d.get(i).copied().unwrap_or([0.0; 2]),
            behind.d.get(i).copied().unwrap_or([0.0; 2]),
        );
        let len = half * ((fa[0] * fa[0] + fa[1] * fa[1]).sqrt() + (fb[0] * fb[0] + fb[1] * fb[1]).sqrt());
        if len < 0.25 {
            return;
        }
        let n = ((len / spacing).ceil() as usize).clamp(2, max);
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        // Both ends inside the frame: every sample is.
        let inside = src.inside(cx - half * fa[0], cy - half * fa[1]) && src.inside(cx - half * fb[0], cy - half * fb[1]);
        if inside && cfg!(target_arch = "x86_64") {
            // The same samples as below: those before the centre follow the motion behind.
            let (step, before) = (shutter / n as f32, n / 2);
            let sum = src.line_inside([0.0; 4], [cx, cy], fb, [half - 0.5 * step, -step], before);
            let sum = src.line_inside(sum, [cx, cy], fa, [step * (before as f32 + 0.5) - half, step], n - before);
            *o = sum.map(|v| v * (1.0 / n as f32));
            return;
        }
        let mut acc = [0.0f32; 4];
        for k in 0..n {
            // τ in (−s/2, s/2), evenly spaced; the half after the centre follows the
            // motion ahead, the half before it the motion behind.
            let tau = shutter * ((k as f32 + 0.5) / n as f32 - 0.5);
            let v = if tau >= 0.0 { fa } else { fb };
            let t = tau.abs();
            let (px, py) = (cx - t * v[0], cy - t * v[1]);
            let p = if inside { src.at_inside(px, py) } else { src.at(px, py) };
            for c in 0..4 {
                acc[c] += p[c];
            }
        }
        *o = acc.map(|v| v * (1.0 / n as f32));
    });
    out
}

/// A vector as a colour: the direction is the hue (right = red, down = yellow-green, left =
/// cyan, up = violet), the length the saturation, white where nothing moves. `full` is the
/// length shown fully saturated.
pub fn vector_color(v: [f32; 2], full: f32) -> Px {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    let sat = fast::clamp(len / full.max(1e-3), 0.0, 1.0);
    let hue = fast::atan2_turns(v[1], v[0]);
    let mut rgb = [0.0f32; 3];
    for (c, o) in rgb.iter_mut().enumerate() {
        // A smooth colour wheel: three cosines a third of a turn apart.
        let s = fast::sin_turns(hue - c as f32 / 3.0 + 0.25);
        *o = 1.0 - sat * (0.5 - 0.5 * s);
    }
    [rgb[0], rgb[1], rgb[2], 1.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with detail at every scale (six octaves of gradient noise, about 1/f like real
    /// footage) shifted by `(dx, dy)` pixels.
    fn texture(w: usize, h: usize, dx: f32, dy: f32) -> Vec<Px> {
        let n = crate::noise::Gradient::new(7);
        let mut v = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (u, t) = ((x as f32 - dx) / 48.0, (y as f32 - dy) / 48.0);
                let g = 0.5 + 0.5 * n.fbm(u, t, 0.0, 6.0, 0.6);
                v.push([g, g, g, 1.0]);
            }
        }
        v
    }

    fn mean_flow(f: &Flow, margin: usize) -> [f32; 2] {
        let mut s = [0.0f32; 2];
        let mut n = 0.0;
        for y in margin..f.height - margin {
            for x in margin..f.width - margin {
                let v = f.d[y * f.width + x];
                s[0] += v[0];
                s[1] += v[1];
                n += 1.0;
            }
        }
        [s[0] / n, s[1] / n]
    }

    #[test]
    fn a_shifted_texture_is_tracked_both_ways() {
        let (w, h) = (128, 96);
        let pair = Pair::new(&texture(w, h, 0.0, 0.0), &texture(w, h, 6.0, -3.5), w, h);
        for detail in 0..=2 {
            let s = Settings {
                detail,
                ..Settings::default()
            };
            let f = pair.flow(&s, false);
            let m = mean_flow(&f, 16);
            assert!(
                (m[0] - 6.0).abs() < 0.3 && (m[1] + 3.5).abs() < 0.3,
                "detail {detail}: {m:?}"
            );
            let b = mean_flow(&pair.flow(&s, true), 16);
            assert!(
                (b[0] + 6.0).abs() < 0.3 && (b[1] - 3.5).abs() < 0.3,
                "backward {b:?}"
            );
        }
    }

    #[test]
    fn large_motion_is_found_through_the_pyramid() {
        let (w, h) = (256, 192);
        let pair = Pair::new(&texture(w, h, 0.0, 0.0), &texture(w, h, 30.0, 12.0), w, h);
        for detail in 0..=2 {
            let f = pair.flow(
                &Settings {
                    detail,
                    ..Settings::default()
                },
                false,
            );
            // Away from the edges (where the shifted picture has no match), nearly every vector
            // is within a pixel of the truth (a little more at half and quarter resolution).
            let tol = 0.5 + 0.5 * (1 << detail) as f32;
            let (mut good, mut all) = (0, 0);
            for y in 48..h - 48 {
                for x in 48..w - 48 {
                    let v = f.d[y * w + x];
                    all += 1;
                    if (v[0] - 30.0).abs() < tol && (v[1] - 12.0).abs() < tol {
                        good += 1;
                    }
                }
            }
            assert!(good * 100 >= all * 90, "detail {detail}: {good} of {all}");
        }
    }

    #[test]
    fn the_column_median_is_the_true_median_of_nine() {
        let mut seed = 1u32;
        for _ in 0..2000 {
            let mut v = [0.0f32; 9];
            for x in &mut v {
                seed = crate::noise::hash32(seed);
                *x = (seed % 7) as f32;
            }
            let col = |i: usize| sort3(v[i], v[i + 3], v[i + 6]);
            let got = med9_cols(col(0), col(1), col(2));
            let mut s = v;
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(got, s[4], "{v:?}");
        }
    }

    #[test]
    fn large_frames_are_refined_no_finer_than_the_cap() {
        // 128 × 96, 64 × 48, 32 × 24.
        let lv = pyramid(vec![0.0; 128 * 96], 128, 96);
        assert_eq!(lv.len(), 3);
        // Within the cap: the chosen detail.
        assert_eq!(finest_level(&lv, 0, 128 * 96), 0);
        assert_eq!(finest_level(&lv, 1, 128 * 96), 1);
        // Over it: up until a level fits.
        assert_eq!(finest_level(&lv, 0, 4000), 1);
        assert_eq!(finest_level(&lv, 0, 1000), 2);
        assert_eq!(finest_level(&lv, 2, 4000), 2, "never finer than asked");
        assert_eq!(finest_level(&lv, 0, 0), 2, "the top level at worst");
        // An 8K-and-more working frame is solved at 4K UHD or below.
        const { assert!(MAX_FLOW_PIXELS >= 3840 * 2160 && MAX_FLOW_PIXELS < 5120 * 2880) };
    }

    #[test]
    fn vector_detail_is_a_pixel_budget_above_1080p() {
        // The levels of a w × h frame (sizes only; finest_level reads nothing else).
        let levels = |w: usize, h: usize| -> Vec<Level> {
            (0..8)
                .map(|k| Level {
                    w: (w >> k).max(1),
                    h: (h >> k).max(1),
                    data: vec![],
                })
                .collect()
        };
        let at = |w, h, detail: usize| finest_level(&levels(w, h), detail, DETAIL_PIXELS[detail]);
        // Up to 1080p the detail levels decide, as before.
        assert_eq!(at(1920, 1080, 0), 0, "1080p Full: full resolution");
        assert_eq!(at(1920, 1080, 1), 1, "1080p Half: 960 × 540");
        assert_eq!(at(1920, 1080, 2), 2, "1080p Quarter: 480 × 270");
        assert_eq!(at(1280, 720, 1), 1);
        // 4K: the vectors cost what 1080p's do.
        assert_eq!(at(3840, 2160, 0), 1, "4K Full: 1920 × 1080");
        assert_eq!(at(3840, 2160, 1), 2, "4K Half: 960 × 540");
        assert_eq!(at(3840, 2160, 2), 3, "4K Quarter: 480 × 270");
    }

    #[test]
    fn identical_frames_have_no_motion_and_the_limit_holds() {
        let (w, h) = (64, 48);
        let t = texture(w, h, 0.0, 0.0);
        let f = Pair::new(&t, &t, w, h).flow(&Settings::default(), false);
        assert!(f.d.iter().all(|v| v[0].abs() < 1e-3 && v[1].abs() < 1e-3));
        let s = Settings {
            limit: 2.0,
            ..Settings::default()
        };
        let f = Pair::new(&t, &texture(w, h, 5.0, 0.0), w, h).flow(&s, false);
        assert!(
            f.d.iter()
                .all(|v| (v[0] * v[0] + v[1] * v[1]).sqrt() <= 2.0 + 1e-4)
        );
    }

    #[test]
    fn box_mean_averages_and_keeps_constants() {
        let (w, h) = (9, 7);
        let mut d = vec![[2.0f32, -1.0]; w * h];
        let mut other = d.clone();
        box_mean(&mut d, &mut other, w, h, 2);
        assert!(
            d.iter()
                .all(|v| (v[0] - 2.0).abs() < 1e-6 && (v[1] + 1.0).abs() < 1e-6)
        );
        let mut d = vec![[0.0f32; 1]; w * h];
        d[3 * w + 4] = [25.0];
        let mut other = d.clone();
        box_mean(&mut d, &mut other, w, h, 2);
        assert!((d[3 * w + 4][0] - 1.0).abs() < 1e-6 && (d[w + 2][0] - 1.0).abs() < 1e-6);
        assert_eq!(d[0][0], 0.0);
    }

    #[test]
    fn the_path_blur_leaves_still_pixels_and_smears_moving_ones() {
        let (w, h) = (40, 10);
        let mut img = Image::new(w, h);
        for y in 0..h {
            img.data[y * w + 20] = [1.0, 1.0, 1.0, 1.0];
        }
        let still = Flow::zero(w, h);
        assert_eq!(
            path_blur(&img, &still, &still, 0.5, 32, Edge::Transparent),
            img.data
        );
        // 10 px a frame to the right, half-frame shutter: a 5 px streak of total energy 1.
        let mut ahead = Flow::zero(w, h);
        ahead.d.fill([10.0, 0.0]);
        let out = path_blur(&img, &ahead, &ahead.negated(), 0.5, 64, Edge::Transparent);
        let row: Vec<f32> = (0..w).map(|x| out[5 * w + x][0]).collect();
        let total: f32 = row.iter().sum();
        assert!((total - 1.0).abs() < 0.05, "{total} {row:?}");
        let lit = row.iter().filter(|v| **v > 0.01).count();
        assert!((4..=7).contains(&lit), "{row:?}");
    }

    #[test]
    fn vector_colours_are_white_when_still_and_differ_by_direction() {
        assert_eq!(vector_color([0.0, 0.0], 10.0), [1.0, 1.0, 1.0, 1.0]);
        let r = vector_color([10.0, 0.0], 10.0);
        let l = vector_color([-10.0, 0.0], 10.0);
        assert!(r[0] > r[2] && l[2] > l[0], "{r:?} {l:?}");
    }
}
