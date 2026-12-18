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

/// `passes` extended boxes along every row of `img`.
fn blur_rows(img: &mut Image, variance: f64, passes: usize) {
    let w = img.width;
    let (r, alpha) = extended_box(variance);
    if w == 0 || (r == 0 && alpha <= 0.0) {
        return;
    }
    let norm = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * alpha);
    // A window wider than the line sees only the line (the rest is transparent), so clamping
    // the radius changes nothing but keeps the scratch lines short. Past the line the end taps
    // read the transparent padding.
    let r = r.min(w);
    let pad = r + 1;
    // Rows are independent: bands of them run in parallel in the native helper.
    crate::par::rows(&mut img.data, w, |_, band| {
        let mut a = vec![[0.0f32; 4]; w + 2 * pad];
        let mut b = a.clone();
        for row in band.chunks_exact_mut(w) {
            let Some(inner) = a.get_mut(pad..pad + w) else {
                return;
            };
            inner.copy_from_slice(row);
            // Ping-pong between two padded lines; their padding is never written, so it stays 0.
            for _ in 0..passes {
                let Some(out) = b.get_mut(pad..pad + w) else {
                    return;
                };
                box_line(&a, out, r, alpha as f32, norm);
                std::mem::swap(&mut a, &mut b);
            }
            if let Some(inner) = a.get(pad..pad + w) {
                row.copy_from_slice(inner);
            }
        }
    });
}

/// The transpose of `img` (rows become columns), so a vertical blur can run as a fast
/// horizontal one.
pub fn transpose(img: &Image) -> Image {
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(h, w);
    if w == 0 {
        return out;
    }
    // Output row x is input column x: bands of output rows in parallel.
    let src = &img.data;
    crate::par::rows(&mut out.data, h, |x0, band| {
        for (i, orow) in band.chunks_exact_mut(h).enumerate() {
            let x = x0 + i;
            for (y, o) in orow.iter_mut().enumerate() {
                if let Some(p) = src.get(y * w + x) {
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
    let var = |s: f64| if s.is_finite() && s > 0.0 { s * s } else { 0.0 };
    let (vx, vy) = (var(sigma_x), var(sigma_y));
    if vx > 0.0 {
        if vx <= SMALL_PASSES as f64 * SMALL_VARIANCE {
            for _ in 0..small_passes(vx) {
                three_tap_rows(img, vx / small_passes(vx) as f64);
            }
        } else {
            blur_rows(img, vx / PASSES as f64, PASSES);
        }
    }
    if vy > 0.0 && img.height > 1 {
        if vy <= SMALL_PASSES as f64 * SMALL_VARIANCE {
            for _ in 0..small_passes(vy) {
                three_tap_columns(img, vy / small_passes(vy) as f64);
            }
        } else {
            let mut t = transpose(img);
            blur_rows(&mut t, vy / PASSES as f64, PASSES);
            *img = transpose(&t);
        }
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

/// One 3-tap pass along the rows. Pixels outside the frame are transparent.
fn three_tap_rows(img: &mut Image, variance: f64) {
    let (a, mid) = three_tap_weights(variance);
    let w = img.width;
    if w == 0 {
        return;
    }
    crate::par::rows(&mut img.data, w, |_, band| {
        // A copy of the row with a transparent pixel at each end, read in windows of three.
        let mut line = vec![[0.0f32; 4]; w + 2];
        for row in band.chunks_exact_mut(w) {
            if let Some(inner) = line.get_mut(1..=w) {
                inner.copy_from_slice(row);
            }
            for (o, win) in row.iter_mut().zip(line.windows(3)) {
                if let [l, m, r] = win {
                    for c in 0..4 {
                        o[c] = mid * m[c] + a * (l[c] + r[c]);
                    }
                }
            }
        }
    });
}

/// One 3-tap pass along the columns: each row becomes a mix of itself and the rows above and
/// below (transparent past the top and bottom). Works top to bottom in place, keeping a copy of
/// the original row above.
fn three_tap_columns(img: &mut Image, variance: f64) {
    let (a, mid) = three_tap_weights(variance);
    let (w, h) = (img.width, img.height);
    if w == 0 || h == 0 {
        return;
    }
    let mut above = vec![[0.0f32; 4]; w];
    let mut this = vec![[0.0f32; 4]; w];
    let zero = vec![[0.0f32; 4]; w];
    for y in 0..h {
        let Some(row) = img.data.get(y * w..y * w + w) else {
            return;
        };
        this.copy_from_slice(row);
        // The row below is still the original: rows are only written once we are past them.
        let (head, tail) = img.data.split_at_mut((y + 1) * w);
        let below: &[Px] = tail.get(..w).unwrap_or(&zero);
        let Some(out) = head.get_mut(y * w..) else {
            return;
        };
        for (((o, u), m), d) in out.iter_mut().zip(&above).zip(&this).zip(below) {
            for c in 0..4 {
                o[c] = mid * m[c] + a * (u[c] + d[c]);
            }
        }
        std::mem::swap(&mut above, &mut this);
    }
}

/// How far (pixels) a Gaussian of `sigma` visibly reaches: 3σ holds 99.7 % of its weight.
pub fn reach(sigma: f64) -> f64 {
    3.0 * sigma.max(0.0)
}

/// [`gaussian`] with a choice of what lies past the frame: with [`Edge::Repeat`] the picture is
/// first extended by its edge pixels as far as the blur reaches (3σ), so the border doesn't fade
/// towards transparent (footage that fills the frame); with [`Edge::Transparent`] it blurs as it
/// is (text and shapes).
///
/// [`Edge::Repeat`]: crate::sample::Edge::Repeat
/// [`Edge::Transparent`]: crate::sample::Edge::Transparent
pub fn gaussian_edges(img: &Image, sigma_x: f64, sigma_y: f64, edge: crate::sample::Edge) -> Image {
    let (w, h) = (img.width, img.height);
    if edge == crate::sample::Edge::Transparent || w == 0 || h == 0 {
        let mut b = img.clone();
        gaussian(&mut b, sigma_x, sigma_y);
        return b;
    }
    let reach = |s: f64| if s.is_finite() && s > 0.0 { ((3.0 * s).ceil() as usize).min(4096) } else { 0 };
    let (mx, my) = (reach(sigma_x), reach(sigma_y));
    let (pw, ph) = (w + 2 * mx, h + 2 * my);
    let mut big = Image::new(pw, ph);
    crate::par::rows(&mut big.data, pw, |y0, band| {
        for (i, row) in band.chunks_exact_mut(pw).enumerate() {
            let sy = (y0 + i).saturating_sub(my).min(h - 1);
            let Some(src) = img.data.get(sy * w..sy * w + w) else { continue };
            for (x, o) in row.iter_mut().enumerate() {
                if let Some(p) = src.get(x.saturating_sub(mx).min(w - 1)) {
                    *o = *p;
                }
            }
        }
    });
    gaussian(&mut big, sigma_x, sigma_y);
    let mut out = Image::new(w, h);
    for y in 0..h {
        if let (Some(src), Some(dst)) = (big.data.get((y + my) * pw + mx..(y + my) * pw + mx + w), out.data.get_mut(y * w..y * w + w)) {
            dst.copy_from_slice(src);
        }
    }
    out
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
        lines1(v, w, vx);
    }
    if vy > 0.0 && h > 1 {
        let mut t = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                t[x * h + y] = v[y * w + x];
            }
        }
        lines1(&mut t, h, vy);
        for y in 0..h {
            for x in 0..w {
                v[y * w + x] = t[x * h + y];
            }
        }
    }
}

/// Blurs every line (`len` long) of `v` by `variance`, as [`gaussian`] does along rows.
fn lines1(v: &mut [f32], len: usize, variance: f64) {
    if variance <= SMALL_PASSES as f64 * SMALL_VARIANCE {
        let passes = small_passes(variance);
        let (a, mid) = three_tap_weights(variance / passes as f64);
        crate::par::rows(v, len, |_, band| {
            let mut line = vec![0.0f32; len + 2];
            for row in band.chunks_exact_mut(len) {
                for _ in 0..passes {
                    line[1..=len].copy_from_slice(row);
                    for (o, win) in row.iter_mut().zip(line.windows(3)) {
                        *o = mid * win[1] + a * (win[0] + win[2]);
                    }
                }
            }
        });
        return;
    }
    let (r, alpha) = extended_box(variance / PASSES as f64);
    let norm = 1.0 / (2.0 * r as f64 + 1.0 + 2.0 * alpha);
    let r = r.min(len);
    let pad = r + 1;
    let alpha = alpha as f32;
    crate::par::rows(v, len, |_, band| {
        let mut a = vec![0.0f32; len + 2 * pad];
        let mut b = a.clone();
        for row in band.chunks_exact_mut(len) {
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
    });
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
