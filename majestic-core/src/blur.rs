//! Gaussian blur from three **extended box** passes.
//!
//! ## Why boxes approximate a Gaussian
//!
//! Blurring with a box (every pixel becomes the average of its neighbours within radius `r`) is
//! cheap: with a running or prefix sum each output pixel costs a subtraction and an addition,
//! whatever the radius. Repeating a box blur converges quickly to a Gaussian (the central limit
//! theorem: summing independent uniform variables tends to a normal distribution). Three passes
//! are already within a few percent of a true Gaussian, which is the standard trick used by
//! most real-time blurs.
//!
//! Variances add under convolution, so three passes of variance `σ²/3` each give a total
//! variance of `σ²`, the Gaussian we want.
//!
//! ## Why "extended" boxes
//!
//! A plain box only comes in odd integer widths (1, 3, 5…), so an animated blur radius would
//! jump in steps. An *extended box* (Gwosdek, Grewenig, Bruhn and Weickert, "Theoretical
//! foundations of Gaussian convolution by extended box filtering", 2011) adds one extra tap at
//! each end with a fractional weight `α` (0–1). Its variance grows continuously with `α`, so
//! any target variance can be met exactly and the blur changes smoothly frame to frame.
//!
//! For a box of integer radius `r` plus end taps of weight `α`, the weights are 1 for
//! `|k| ≤ r`, `α` for `|k| = r + 1`, and the total weight is `W = 2r + 1 + 2α`. Its variance is
//!
//! ```text
//! v(r, α) = [ r(r+1)(2r+1)/3 + 2α(r+1)² ] / W
//! ```
//!
//! [`extended_box`] picks the largest `r` whose plain box variance `r(r+1)/3` is ≤ the target
//! and solves that equation for `α`.
//!
//! ## Edges
//!
//! Pixels outside the frame count as transparent: a blurred layer fades out at the frame edge
//! instead of smearing its border pixels outward. Sums are kept in `f64` so long rows of HDR
//! values don't lose precision.

use crate::{Image, Px};

/// The radius `r` and end-tap weight `α` of one extended box with variance `variance`
/// (pixels²). `variance ≤ 0` (or not finite) gives the identity box `(0, 0.0)`.
pub fn extended_box(variance: f64) -> (usize, f64) {
    if !(variance.is_finite() && variance > 0.0) {
        return (0, 0.0);
    }
    // Plain box of width 2r + 1 has variance ((2r+1)² − 1) / 12 = r(r+1)/3. Invert that and
    // round down: r = floor((sqrt(12v + 1) − 1) / 2).
    let r = ((((12.0 * variance + 1.0).sqrt() - 1.0) / 2.0).floor()).max(0.0);
    // Cap the radius so a hostile parameter can't make the loops absurdly long (the blur is
    // O(1) per pixel anyway; this only bounds the index arithmetic).
    let r = r.min(1_000_000.0);
    let (rf, r1) = (r, r + 1.0);
    // Solve v·W = r(r+1)(2r+1)/3 + 2α(r+1)² for α (see the module docs).
    let num = (2.0 * rf + 1.0) * (rf * r1 / 3.0 - variance);
    let den = 2.0 * (variance - r1 * r1);
    let alpha = if den.abs() > 1e-12 {
        (num / den).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (r as usize, alpha)
}

/// The variance (pixels²) of an extended box, for tests and documentation.
pub fn extended_box_variance(r: usize, alpha: f64) -> f64 {
    let r = r as f64;
    let w = 2.0 * r + 1.0 + 2.0 * alpha;
    (r * (r + 1.0) * (2.0 * r + 1.0) / 3.0 + 2.0 * alpha * (r + 1.0) * (r + 1.0)) / w
}

/// One extended box over a line. `src` is the line with `r + 1` transparent pixels on each side
/// (`src.len() == dst.len() + 2r + 2`), so the window never needs an edge check.
///
/// It keeps a **running sum** `s` of the `2r + 1` pixels in the window: moving one pixel right
/// adds the pixel entering on the right and subtracts the one leaving on the left, so each output
/// pixel costs the same whatever the radius. The two fractional end taps are added on top.
/// (WebAssembly plug-ins run in an interpreter, where every instruction counts: this inner loop
/// has no branches and no bounds checks.) The sum is kept in `f64`, so adding and subtracting
/// along a long line of HDR values doesn't drift.
fn box_line(src: &[Px], dst: &mut [Px], r: usize, alpha: f32, norm: f64) {
    let n = dst.len();
    let (Some(window), Some(left), Some(first), Some(right)) = (
        src.get(1..2 * r + 2),
        src.get(..n),
        src.get(1..n + 1),
        src.get(2 * r + 2..2 * r + 2 + n),
    ) else {
        return;
    };
    // The window of output 0 is src[1 ..= 2r + 1].
    let mut s = [0.0f64; 4];
    for p in window {
        for c in 0..4 {
            s[c] += p[c] as f64;
        }
    }
    // Output i: window src[i + 1 ..= i + 2r + 1], end taps src[i] and src[i + 2r + 2].
    for (((o, l), f), rt) in dst.iter_mut().zip(left).zip(first).zip(right) {
        for c in 0..4 {
            o[c] = ((s[c] + (alpha * (l[c] + rt[c])) as f64) * norm) as f32;
            s[c] += (rt[c] - f[c]) as f64;
        }
    }
}

/// What a blur reads past the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Past {
    /// Transparent: the blurred layer fades out at the frame edge.
    Nothing,
    /// The edge pixels, repeated.
    Edge,
    /// The picture again, side by side.
    Tile,
    /// The picture mirrored.
    Mirror,
}

impl Past {
    /// Fills the `m` values on each side of the line in the middle of `line`.
    fn fill(self, line: &mut [Px], m: usize) {
        let n = line.len().saturating_sub(2 * m);
        if m == 0 || n == 0 || self == Past::Nothing {
            return;
        }
        for i in (0..m).chain(m + n..2 * m + n) {
            let v = i as isize - m as isize;
            let from = match self {
                Past::Tile => v.rem_euclid(n as isize) as usize,
                Past::Mirror => {
                    let u = v.rem_euclid(2 * n as isize) as usize;
                    if u >= n { 2 * n - 1 - u } else { u }
                }
                _ => v.clamp(0, n as isize - 1) as usize,
            };
            line[i] = line[m + from];
        }
    }
}

/// Blurs each line (`len` long) of `lines` by `variance` in `passes` extended boxes
/// ([`PASSES`] make a Gaussian, for which a small blur takes 3-tap passes instead). All passes
/// over a line happen in two short scratch lines, which also hold what lies `past` its ends, as
/// far as the blur reaches (3σ).
fn blur_lines(lines: &mut [Px], len: usize, variance: f64, past: Past, passes: usize) {
    if len == 0 {
        return;
    }
    let m = if past == Past::Nothing { 0 } else { ((3.0 * variance.sqrt()).ceil() as usize).min(4096) };
    let full = len + 2 * m;
    if passes == PASSES && variance <= SMALL_PASSES as f64 * SMALL_VARIANCE {
        let passes = small_passes(variance);
        let (a, mid) = three_tap_weights(variance / passes as f64);
        // A transparent pixel at each end, never written.
        let mut from = vec![[0.0f32; 4]; full + 2];
        let mut to = from.clone();
        for row in lines.chunks_exact_mut(len) {
            from[1 + m..=m + len].copy_from_slice(row);
            past.fill(&mut from[1..=full], m);
            for _ in 0..passes {
                for (o, win) in to[1..=full].iter_mut().zip(from.windows(3)) {
                    if let [l, m, r] = win {
                        for c in 0..4 {
                            o[c] = mid * m[c] + a * (l[c] + r[c]);
                        }
                    }
                }
                std::mem::swap(&mut from, &mut to);
            }
            row.copy_from_slice(&from[1 + m..=m + len]);
        }
        return;
    }
    let (r, alpha) = extended_box(variance / passes as f64);
    let norm = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * alpha);
    // A window wider than the line sees only the line (the rest is transparent), so clamping
    // the radius changes nothing but keeps the scratch lines short. Past the line the end taps
    // read the transparent padding.
    let r = r.min(full);
    let pad = r + 1;
    let mut a = vec![[0.0f32; 4]; full + 2 * pad];
    let mut b = a.clone();
    for row in lines.chunks_exact_mut(len) {
        a[pad + m..pad + m + len].copy_from_slice(row);
        past.fill(&mut a[pad..pad + full], m);
        // Ping-pong between two padded lines; their padding is never written, so it stays 0.
        for _ in 0..passes {
            box_line(&a, &mut b[pad..pad + full], r, alpha as f32, norm);
            std::mem::swap(&mut a, &mut b);
        }
        row.copy_from_slice(&a[pad + m..pad + m + len]);
    }
}

/// The transpose of `img` (rows become columns), so a vertical blur can run as a fast
/// horizontal one.
pub fn transpose(img: &Image) -> Image {
    Image { width: img.height, height: img.width, data: transposed(&img.data, img.width, img.height) }
}

/// The transpose of `src` (`w × h`, row-major). Works in blocks of eight source rows, so the
/// neighbouring values of a cache line are used while it is still in the cache.
pub fn transposed<T: Copy + Default + Send + Sync>(src: &[T], w: usize, h: usize) -> Vec<T> {
    let mut out = vec![T::default(); w * h];
    if w == 0 || h == 0 || src.len() < w * h {
        return out;
    }
    // Output row x is input column x: bands of output rows in parallel.
    crate::par::rows(&mut out, h, |x0, band| {
        for y0 in (0..h).step_by(8) {
            let y1 = (y0 + 8).min(h);
            for (i, orow) in band.chunks_exact_mut(h).enumerate() {
                for (o, p) in orow[y0..y1].iter_mut().zip(src[y0 * w + x0 + i..].iter().step_by(w)) {
                    *o = *p;
                }
            }
        }
    });
    out
}

/// Number of box passes per axis.
pub const PASSES: usize = 3;

/// Gaussian blur of standard deviation `sigma_x` / `sigma_y` (pixels), in place. A sigma of 0
/// leaves that axis untouched.
pub fn gaussian(img: &mut Image, sigma_x: f64, sigma_y: f64) {
    boxes(img, sigma_x, sigma_y, Past::Nothing, PASSES);
}

/// `passes` extended boxes of standard deviation `sigma_x` / `sigma_y` in all, in place: 1 a
/// plain box, 2 a triangle, [`PASSES`] a Gaussian. `past` is what they read outside the frame.
pub fn boxes(img: &mut Image, sigma_x: f64, sigma_y: f64, past: Past, passes: usize) {
    let var = |s: f64| if s.is_finite() && s > 0.0 { s * s } else { 0.0 };
    let (vx, vy) = (var(sigma_x), var(sigma_y));
    let (w, h) = (img.width, img.height);
    let passes = passes.clamp(1, PASSES);
    if vx > 0.0 {
        crate::par::rows(&mut img.data, w, |_, band| blur_lines(band, w, vx, past, passes));
    }
    if vy > 0.0 && h > 1 {
        crate::par::columns(&mut img.data, w, |lines| blur_lines(lines, h, vy, past, passes));
    }
}

/// The most variance (σ ≈ 0.82 px) one 3-tap pass can give.
pub const SMALL_VARIANCE: f64 = 2.0 / 3.0;
/// Blurs up to this many 3-tap passes' worth of variance (σ ≈ 1.63 px) are done with 3-tap
/// passes: cheaper than three box passes and a transpose for such small blurs.
pub const SMALL_PASSES: usize = 4;

/// How many 3-tap passes a small blur of `variance` takes (each at most [`SMALL_VARIANCE`]).
fn small_passes(variance: f64) -> usize {
    ((variance / SMALL_VARIANCE).ceil() as usize).clamp(1, SMALL_PASSES)
}

/// The 3-tap kernel `[a, 1 − 2a, a]` for `variance`. Its variance is `2a` (the outer taps sit
/// 1 pixel away), so `a = v / 2` matches any variance up to [`SMALL_VARIANCE`] exactly; at the
/// limit `a = 1/3` it is a plain 3-pixel box. Repeated passes add their variances, like boxes.
fn three_tap_weights(variance: f64) -> (f32, f32) {
    let a = (variance.clamp(0.0, SMALL_VARIANCE) / 2.0) as f32;
    (a, 1.0 - 2.0 * a)
}

/// How far (pixels) a Gaussian of `sigma` visibly reaches: 3σ holds 99.7 % of its weight.
pub fn reach(sigma: f64) -> f64 {
    3.0 * sigma.max(0.0)
}

/// [`gaussian`] with a choice of what lies past the frame: with [`Edge::Repeat`] the edge pixels
/// go on, so the border doesn't fade towards transparent (footage that fills the frame); with
/// [`Edge::Transparent`] it blurs as it is (text and shapes).
///
/// [`Edge::Repeat`]: crate::sample::Edge::Repeat
/// [`Edge::Transparent`]: crate::sample::Edge::Transparent
pub fn gaussian_edges(img: &Image, sigma_x: f64, sigma_y: f64, edge: crate::sample::Edge) -> Image {
    let mut b = Image { width: img.width, height: img.height, data: crate::par::to_vec(&img.data) };
    let past = if edge == crate::sample::Edge::Repeat { Past::Edge } else { Past::Nothing };
    boxes(&mut b, sigma_x, sigma_y, past, PASSES);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_box_meets_any_variance_exactly() {
        for v in [0.01, 0.2, 0.666, 1.0, 2.5, 10.0, 123.4, 5000.0] {
            let (r, a) = extended_box(v);
            assert!((0.0..=1.0).contains(&a), "v {v}: alpha {a}");
            let got = extended_box_variance(r, a);
            assert!(
                (got - v).abs() < 1e-9 * v.max(1.0),
                "v {v}: r {r} alpha {a} gives {got}"
            );
        }
        assert_eq!(extended_box(0.0), (0, 0.0));
        assert_eq!(extended_box(f64::NAN), (0, 0.0));
        assert_eq!(extended_box(-3.0), (0, 0.0));
    }

    /// The box's variance grows continuously, so an animated radius never jumps.
    #[test]
    fn extended_box_is_continuous() {
        let mut last = 0.0;
        for i in 1..2000 {
            let v = i as f64 * 0.01;
            let (r, a) = extended_box(v);
            let got = extended_box_variance(r, a);
            assert!(got > last, "variance must increase");
            last = got;
        }
    }

    /// Tiled and mirrored edges blur as if the picture had been enlarged by hand.
    #[test]
    fn edges_match_a_picture_extended_by_hand() {
        use crate::sample::{Wrap, extended};
        let (w, h, m) = (19usize, 11usize, 40usize);
        let px: Vec<Px> = (0..w * h).map(|i| [((i * 7919) % 101) as f32 / 100.0, 0.2, 0.0, 1.0]).collect();
        for (past, wrap) in [(Past::Tile, Wrap::Tile), (Past::Mirror, Wrap::Reflect)] {
            for (sigma, passes) in [(1.0, 3), (6.0, 3), (6.0, 2), (6.0, 1)] {
                let mut big = extended(&px, w, h, m, m, wrap);
                boxes(&mut big, sigma, sigma, Past::Nothing, passes);
                let mut one = Image { width: w, height: h, data: px.clone() };
                boxes(&mut one, sigma, sigma, past, passes);
                for (i, p) in one.data.iter().enumerate() {
                    let q = big.data[(i / w + m) * (w + 2 * m) + i % w + m];
                    assert!((p[0] - q[0]).abs() < 2e-3 && (p[3] - q[3]).abs() < 2e-3, "{past:?} {sigma} {passes}: {p:?} {q:?}");
                }
            }
        }
    }

    fn impulse(w: usize, h: usize) -> Image {
        let mut img = Image::new(w, h);
        if let Some(p) = img.data.get_mut((h / 2) * w + w / 2) {
            *p = [1.0, 0.5, 0.25, 1.0];
        }
        img
    }

    /// Blurring keeps the total "light" (far from the edges) and spreads an impulse into a
    /// symmetric bump whose measured standard deviation is the one asked for.
    #[test]
    fn blur_conserves_energy_and_has_the_requested_sigma() {
        for sigma in [0.7, 2.0, 5.5, 12.0] {
            let (w, h) = (161, 161);
            let mut img = impulse(w, h);
            gaussian(&mut img, sigma, sigma);
            let total: f64 = img.data.iter().map(|p| p[3] as f64).sum();
            assert!((total - 1.0).abs() < 1e-4, "sigma {sigma}: total {total}");
            // Second moment along x of the middle row's marginal.
            let (cx, cy) = (w / 2, h / 2);
            let mut m2 = 0.0;
            for y in 0..h {
                for x in 0..w {
                    let a = img.data[y * w + x][3] as f64;
                    m2 += a * ((x as f64 - cx as f64).powi(2));
                }
            }
            assert!(
                (m2.sqrt() - sigma).abs() < 0.02 * sigma + 0.01,
                "sigma {sigma}: measured {}",
                m2.sqrt()
            );
            // Symmetry.
            for d in 1..10 {
                let l = img.data[cy * w + cx - d][3];
                let r = img.data[cy * w + cx + d][3];
                assert!((l - r).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn zero_sigma_is_identity_and_flat_colour_stays_flat_inside() {
        let mut img = impulse(9, 9);
        let before = img.clone();
        gaussian(&mut img, 0.0, 0.0);
        assert_eq!(img, before);
        let mut flat = Image {
            width: 64,
            height: 64,
            data: vec![[0.3, 0.6, 0.9, 1.0]; 64 * 64],
        };
        gaussian(&mut flat, 3.0, 3.0);
        // Far from the (transparent) outside, a flat image stays flat.
        let p = flat.data[32 * 64 + 32];
        assert!(
            (p[0] - 0.3).abs() < 1e-5 && (p[3] - 1.0).abs() < 1e-5,
            "{p:?}"
        );
        // At the edge it fades towards the transparent outside.
        assert!(flat.data[0][3] < 0.9);
    }

    #[test]
    fn degenerate_sizes_do_not_panic() {
        for (w, h) in [(0, 0), (1, 0), (0, 5), (1, 1), (1, 40), (40, 1)] {
            let mut img = Image::new(w, h);
            gaussian(&mut img, 4.0, 4.0);
            gaussian(&mut img, 1e12, f64::INFINITY);
        }
    }
}

/// [`gaussian`] for a single channel (`v`, `w × h`, row-major): the same extended-box passes
/// (or 3-tap passes for small blurs) on plain `f32`s, about a quarter of the work of blurring a
/// four-channel image when only one value per pixel matters (heights, mattes, brightness).
/// Outside the frame is 0.
pub fn gaussian1(v: &mut [f32], w: usize, h: usize, sigma_x: f64, sigma_y: f64) {
    if w == 0 || h == 0 || v.len() != w * h {
        return;
    }
    let var = |s: f64| if s.is_finite() && s > 0.0 { s * s } else { 0.0 };
    let (vx, vy) = (var(sigma_x), var(sigma_y));
    if vx > 0.0 {
        crate::par::rows(v, w, |_, band| lines1(band, w, vx));
    }
    if vy > 0.0 && h > 1 {
        crate::par::columns(v, w, |lines| lines1(lines, h, vy));
    }
}

/// Blurs every line (`len` long) of `v` by `variance`, as [`gaussian`] does along rows.
fn lines1(v: &mut [f32], len: usize, variance: f64) {
    if variance <= SMALL_PASSES as f64 * SMALL_VARIANCE {
        let passes = small_passes(variance);
        let (a, mid) = three_tap_weights(variance / passes as f64);
        let mut line = vec![0.0f32; len + 2];
        for row in v.chunks_exact_mut(len) {
            for _ in 0..passes {
                line[1..=len].copy_from_slice(row);
                for (o, win) in row.iter_mut().zip(line.windows(3)) {
                    *o = mid * win[1] + a * (win[0] + win[2]);
                }
            }
        }
        return;
    }
    let (r, alpha) = extended_box(variance / PASSES as f64);
    let norm = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * alpha);
    let r = r.min(len);
    let pad = r + 1;
    let alpha = alpha as f32;
    let mut a = vec![0.0f32; len + 2 * pad];
    let mut b = a.clone();
    for row in v.chunks_exact_mut(len) {
        a[pad..pad + len].copy_from_slice(row);
        for _ in 0..PASSES {
            // Running sum over the window, plus the fractional end taps.
            let mut s: f64 = a[1..2 * r + 2].iter().map(|x| f64::from(*x)).sum();
            for i in 0..len {
                b[pad + i] = ((s + f64::from(alpha * (a[i] + a[i + 2 * r + 2]))) * norm) as f32;
                s += f64::from(a[i + 2 * r + 2] - a[i + 1]);
            }
            std::mem::swap(&mut a, &mut b);
        }
        row.copy_from_slice(&a[pad..pad + len]);
    }
}

#[cfg(test)]
mod gaussian1_tests {
    use super::*;

    #[test]
    fn matches_the_four_channel_blur() {
        let (w, h) = (37usize, 23usize);
        let v: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 101) as f32 / 100.0).collect();
        for sigma in [0.6, 1.5, 4.0, 11.0] {
            let mut img = Image::new(w, h);
            for (o, x) in img.data.iter_mut().zip(&v) {
                *o = [*x, 0.0, 0.0, 0.0];
            }
            gaussian(&mut img, sigma, sigma * 0.7);
            let mut one = v.clone();
            gaussian1(&mut one, w, h, sigma, sigma * 0.7);
            let worst = img.data.iter().zip(&one).map(|(a, b)| (a[0] - b).abs()).fold(0.0, f32::max);
            assert!(worst < 1e-4, "sigma {sigma}: {worst}");
        }
    }
}
