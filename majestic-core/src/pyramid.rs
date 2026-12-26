//! An image **pyramid**: the picture at half, quarter, eighth… resolution.
//!
//! A wide blur doesn't need every pixel: once the picture is blurred by several pixels, it has
//! no detail finer than that left, so it can be computed on a smaller image and scaled back up
//! without visible loss. Blurring by σ at full resolution and by σ / 2^l at level `l` (2^l times
//! smaller each way) give the same picture, but level `l` has 4^l times fewer pixels. Glows
//! and bloom in games and compositors are built this way (a "mip chain").
//!
//! The resampling itself blurs a little, and that has to be accounted for so the sizes stay
//! right. Variances of blurs add, so it is subtracted from the blur done at the level:
//!
//! * going **down** to level 1 averages 2 × 2 pixels ([`down2`]): a box of width 2, variance
//!   (2² − 1) / 12 = 1/4 (in full-resolution pixels);
//! * going down to deeper levels uses the smoother 4-tap kernel `[1, 3, 3, 1] / 8` per axis
//!   ([`down2_smooth`]), variance 3/4 (in pixels of the finer level). A plain box makes a small
//!   bright spot's glow wider or narrower depending on where the spot falls on the coarse grid,
//!   which shimmers as it moves; the overlapping kernel keeps that variation to a few percent;
//! * going **up** one level interpolates bilinearly ([`up2`]): a "tent" of half-width 2 fine
//!   pixels, variance 2² / 6 = 2/3 fine pixels².
//!
//! [`resample_variance`] adds these up over `l` levels, measured in pixels of level `l`.
//! [`down_to`] picks the right kernel for each level.

use crate::{Image, Px};

/// The image at half resolution (rounded up): each pixel is the average of the 2 × 2 pixels
/// it covers. On an odd edge it covers only the pixels that exist and averages those.
pub fn down2(img: &Image) -> Image {
    down2_map(&img.data, img.width, img.height, |p| p)
}

/// [`down2`] of `f` applied to every pixel of `src` (`width × height`), without making the
/// full-resolution image of `f` first: one pass over the full-resolution pixels instead of two.
#[inline(always)]
pub fn down2_map(src: &[Px], width: usize, height: usize, f: impl Fn(Px) -> Px + Sync) -> Image {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let mut out = Image::new(cw, ch);
    if width == 0 || height == 0 || src.len() < width * height {
        return out;
    }
    // How many full-resolution pixels each coarse pixel averages: 4, or fewer on an odd edge.
    let count = |cx: usize, cy: usize| ((width - 2 * cx).min(2) * (height - 2 * cy).min(2)) as f32;
    // Each coarse row sums its two fine rows (in the same order as a serial pass, so the
    // result doesn't depend on the number of threads), then divides by the count.
    crate::par::rows(&mut out.data, cw, |cy0, band| {
        for (i, dst) in band.chunks_exact_mut(cw).enumerate() {
            let cy = cy0 + i;
            for y in [2 * cy, 2 * cy + 1] {
                if y >= height {
                    continue;
                }
                let Some(row) = src.get(y * width..y * width + width) else {
                    continue;
                };
                // Two at a time, added in the order they lie in.
                for (o, two) in dst.iter_mut().zip(row.chunks(2)) {
                    let mut sum = *o;
                    let a = f(two[0]);
                    for c in 0..4 {
                        sum[c] += a[c];
                    }
                    if let Some(q) = two.get(1) {
                        let b = f(*q);
                        for c in 0..4 {
                            sum[c] += b[c];
                        }
                    }
                    *o = sum;
                }
            }
            // Only the last one of an odd row covers fewer.
            let inv = 1.0 / count(0, cy);
            let whole = width / 2;
            for o in &mut dst[..whole] {
                *o = [o[0] * inv, o[1] * inv, o[2] * inv, o[3] * inv];
            }
            for (cx, o) in dst.iter_mut().enumerate().skip(whole) {
                let inv = 1.0 / count(cx, cy);
                *o = o.map(|v| v * inv);
            }
        }
    });
    out
}

/// The image at half resolution with the 4-tap kernel `[1, 3, 3, 1] / 8` along each axis:
/// coarse pixel `i` covers fine pixels `2i − 1 … 2i + 2`, the middle two weighing three times
/// the outer two. Its footprint overlaps its neighbours', so it is much less sensitive to
/// where detail falls on the coarse grid than [`down2`]. Past the edges the edge pixel repeats.
pub fn down2_smooth(img: &Image) -> Image {
    // Rows first, then the columns: each new row mixes four whole rows.
    let rows = down2_rows_smooth(img);
    let (cw, h) = (rows.width, rows.height);
    let mut out = Image::new(cw, h.div_ceil(2));
    if cw == 0 || h == 0 {
        return out;
    }
    crate::par::rows(&mut out.data, cw, |y0, band| {
        for (j, dst) in band.chunks_exact_mut(cw).enumerate() {
            let y = 2 * (y0 + j) as isize;
            let row = |i: isize| &rows.data[i.clamp(0, h as isize - 1) as usize * cw..][..cw];
            let (a, b, c, d) = (row(y - 1), row(y), row(y + 1), row(y + 2));
            for ((((o, a), b), c), d) in dst.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                *o = smooth4(a, b, c, d);
            }
        }
    });
    out
}

/// The kernel of [`down2_smooth`] on four pixels in a line.
#[inline(always)]
fn smooth4(a: &Px, b: &Px, c: &Px, d: &Px) -> Px {
    let v = |ch: usize| (a[ch] + d[ch]) * 0.125 + (b[ch] + c[ch]) * 0.375;
    [v(0), v(1), v(2), v(3)]
}

fn down2_rows_smooth(img: &Image) -> Image {
    let (w, h) = (img.width, img.height);
    let cw = w.div_ceil(2);
    let mut out = Image::new(cw, h);
    if w == 0 {
        return out;
    }
    crate::par::rows(&mut out.data, cw, |y0, band| {
        for (j, dst) in band.chunks_exact_mut(cw).enumerate() {
            let y = y0 + j;
            let Some(src) = img.data.get(y * w..y * w + w) else {
                continue;
            };
            let at = |i: isize| {
                src.get(i.clamp(0, w as isize - 1) as usize)
                    .copied()
                    .unwrap_or([0.0; 4])
            };
            let edge = |i: usize| {
                let x = 2 * i as isize;
                smooth4(&at(x - 1), &at(x), &at(x + 1), &at(x + 2))
            };
            dst[0] = edge(0);
            // Pixels 2i − 1 … 2i + 2 are all there for these.
            let inner = (w - 1) / 2;
            for (o, q) in dst[1..].iter_mut().zip(src[1..].windows(4).step_by(2)) {
                *o = smooth4(&q[0], &q[1], &q[2], &q[3]);
            }
            for i in inner.max(1)..cw {
                dst[i] = edge(i);
            }
        }
    });
    out
}

/// One level down, to level `to_level` (1 = half resolution): [`down2`] to level 1,
/// [`down2_smooth`] below that (see the module docs).
pub fn down_to(img: &Image, to_level: u32) -> Image {
    if to_level <= 1 {
        down2(img)
    } else {
        down2_smooth(img)
    }
}

/// `img` (level 0) taken all the way down to `level` (0 = itself), one [`down_to`] step at a
/// time: `1 << level` times smaller each way.
pub fn down_levels(img: &Image, level: u32) -> Image {
    let mut cur = img.clone();
    for l in 1..=level {
        cur = down_to(&cur, l);
    }
    cur
}

/// The two coarse indices and the weight of the first for fine index `x` of a 2× upsample of a
/// line of `n` coarse pixels.
///
/// Fine pixel `x` has its centre at `x + 0.5`; in coarse pixels that is `(x + 0.5) / 2`, i.e.
/// coarse coordinate `u = x / 2 − 0.25` measured between coarse centres. So an even `x = 2i`
/// sits a quarter of the way from coarse pixel `i` back towards `i − 1`
/// (`0.75·c[i] + 0.25·c[i−1]`), and an odd `x = 2i + 1` a quarter of the way towards `i + 1`.
/// Past the ends the edge pixel is repeated.
#[inline(always)]
fn taps(x: usize, n: usize) -> (usize, usize) {
    let i = (x / 2).min(n.saturating_sub(1));
    let other = if x.is_multiple_of(2) {
        i.saturating_sub(1)
    } else {
        (i + 1).min(n.saturating_sub(1))
    };
    (i, other)
}

/// Row `y` of [`up2`]`(img, out.len(), height)`, written into `out`: the two coarse rows
/// around it are blended (vertical step), then the result is upsampled along the row.
/// Effects call this row by row while compositing, so the full-resolution image is never
/// stored.
pub fn up2_row(img: &Image, y: usize, out: &mut [Px], scratch: &mut Vec<Px>) {
    let (cw, ch) = (img.width, img.height);
    if cw == 0 || ch == 0 {
        out.fill([0.0; 4]);
        return;
    }
    let (j, other) = taps(y, ch);
    scratch.clear();
    let (Some(a), Some(b)) = (
        img.data.get(j * cw..j * cw + cw),
        img.data.get(other * cw..other * cw + cw),
    ) else {
        return;
    };
    scratch.extend(a.iter().zip(b).map(|(p, q)| {
        [
            0.75 * p[0] + 0.25 * q[0],
            0.75 * p[1] + 0.25 * q[1],
            0.75 * p[2] + 0.25 * q[2],
            0.75 * p[3] + 0.25 * q[3],
        ]
    }));
    // Each coarse pixel gives two: a quarter of the way to its neighbour on either side.
    let Some(last) = scratch.last().copied() else { return };
    scratch.push(last);
    let mut left = scratch[0];
    for (pair, two) in out.chunks_mut(2).zip(scratch.windows(2)) {
        let (mid, right) = (two[0], two[1]);
        let m = [0.75 * mid[0], 0.75 * mid[1], 0.75 * mid[2], 0.75 * mid[3]];
        pair[0] = [m[0] + 0.25 * left[0], m[1] + 0.25 * left[1], m[2] + 0.25 * left[2], m[3] + 0.25 * left[3]];
        if let Some(o) = pair.get_mut(1) {
            *o = [m[0] + 0.25 * right[0], m[1] + 0.25 * right[1], m[2] + 0.25 * right[2], m[3] + 0.25 * right[3]];
        }
        left = mid;
    }
    // Past twice the coarse width the edge pixel repeats.
    if let Some(rest) = out.get_mut(2 * cw..) {
        rest.fill(last);
    }
}

/// `img` upsampled 2× (bilinear) to exactly `width × height` (the size it was made from by
/// [`down2`]).
pub fn up2(img: &Image, width: usize, height: usize) -> Image {
    let mut out = Image::new(width, height);
    if width == 0 {
        return out;
    }
    crate::par::rows(&mut out.data, width, |y0, band| {
        let mut scratch = Vec::with_capacity(img.width);
        for (i, row) in band.chunks_exact_mut(width).enumerate() {
            up2_row(img, y0 + i, row, &mut scratch);
        }
    });
    out
}

/// The blur (variance, in pixels² of level `level`) that going down `level` levels with
/// [`down_to`] and back up with [`up2`] adds, per axis.
///
/// In full-resolution pixels²: down, the 2 × 2 box to level 1 adds 1/4 and each smooth step to
/// level `j ≥ 2` adds `3/4 · 4^(j−1)`, together `1/4 + (4^l − 4) / 4`; up, the step from level
/// `j` adds a tent of `2/3 · 4^(j−1)`, together `(4^l − 1) · 2/9`. Divided by `4^l` to get
/// level-`l` pixels.
pub fn resample_variance(level: u32) -> f64 {
    if level == 0 {
        return 0.0;
    }
    let s = 4f64.powi(level as i32);
    let down = 0.25 + (s - 4.0) / 4.0;
    let up = (s - 1.0) * 2.0 / 9.0;
    (down + up) / s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_averages_and_keeps_flat_images_flat() {
        let img = Image {
            width: 5,
            height: 3,
            data: vec![[0.2, 0.4, 0.6, 1.0]; 15],
        };
        let d = down2(&img);
        assert_eq!((d.width, d.height), (3, 2));
        assert!(
            d.data
                .iter()
                .all(|p| (p[0] - 0.2).abs() < 1e-6 && (p[3] - 1.0).abs() < 1e-6)
        );
        let mut img = Image::new(2, 2);
        img.data[0] = [1.0; 4];
        assert_eq!(down2(&img).data[0], [0.25; 4]);
        // The mapped version applies the function before averaging.
        let m = down2_map(&img.data, 2, 2, |p| p.map(|v| v * 2.0));
        assert_eq!(m.data[0], [0.5; 4]);
        assert_eq!(down2_map(&[], 0, 0, |p| p).data.len(), 0);
    }

    #[test]
    fn smooth_down_keeps_flat_images_flat_and_light_constant() {
        let img = Image {
            width: 7,
            height: 5,
            data: vec![[0.2, 0.4, 0.6, 1.0]; 35],
        };
        let d = down2_smooth(&img);
        assert_eq!((d.width, d.height), (4, 3));
        assert!(d.data.iter().all(|p| (p[0] - 0.2).abs() < 1e-6));
        // A dot well inside keeps its total light (x 1/4 for the 4x fewer pixels).
        let mut img = Image::new(16, 16);
        img.data[7 * 16 + 9] = [1.0; 4];
        let total: f32 = down2_smooth(&img).data.iter().map(|p| p[0]).sum();
        assert!((total - 0.25).abs() < 1e-6, "{total}");
    }

    #[test]
    fn up_interpolates_between_centres() {
        let img = Image {
            width: 2,
            height: 1,
            data: vec![[0.0; 4], [1.0; 4]],
        };
        let u = up2(&img, 4, 2);
        let row: Vec<f32> = u.data[..4].iter().map(|p| p[0]).collect();
        assert_eq!(row, vec![0.0, 0.25, 0.75, 1.0]);
        assert_eq!(u.data[4..], u.data[..4], "both rows the same");
        // Odd target sizes and degenerate inputs.
        assert_eq!(up2(&img, 3, 1).data.len(), 3);
        assert_eq!(up2(&Image::new(0, 0), 4, 4).data.len(), 16);
    }

    /// Down then up spreads a point by the variance `resample_variance` predicts.
    #[test]
    fn resample_variance_matches_measurement() {
        for level in 1..=3u32 {
            let n = 96usize;
            let mut img = Image::new(n, 1);
            // A soft bump wide enough that alignment to the coarse grid doesn't matter.
            for x in 0..n {
                let d = x as f64 + 0.5 - 48.0;
                let v = (-d * d / (2.0 * 36.0)).exp() as f32;
                img.data[x] = [v; 4];
            }
            let mut levels = vec![img.clone()];
            for l in 1..=level {
                let next = down_to(levels.last().unwrap(), l);
                levels.push(next);
            }
            let mut back = levels.pop().unwrap();
            while let Some(finer) = levels.pop() {
                back = up2(&back, finer.width, finer.height);
            }
            let var = |im: &Image| {
                let t: f64 = im.data.iter().map(|p| p[0] as f64).sum();
                let m: f64 = im
                    .data
                    .iter()
                    .enumerate()
                    .map(|(x, p)| p[0] as f64 * (x as f64 + 0.5))
                    .sum::<f64>()
                    / t;
                im.data
                    .iter()
                    .enumerate()
                    .map(|(x, p)| p[0] as f64 * (x as f64 + 0.5 - m).powi(2))
                    .sum::<f64>()
                    / t
            };
            let added = var(&back) - var(&img);
            let predicted = resample_variance(level) * 4f64.powi(level as i32);
            assert!(
                (added - predicted).abs() < 0.15 * predicted + 0.05,
                "level {level}: added {added}, predicted {predicted}"
            );
        }
    }
}

#[cfg(test)]
mod down_levels_tests {
    use super::*;

    #[test]
    fn down_levels_halves_each_level_and_keeps_a_dot_in_place() {
        let mut img = Image::new(64, 64);
        img.data[40 * 64 + 40] = [1.0; 4];
        let d = down_levels(&img, 2);
        assert_eq!((d.width, d.height), (16, 16));
        let (i, _) = d.data.iter().enumerate().max_by(|a, b| a.1[0].total_cmp(&b.1[0])).unwrap();
        assert_eq!((i % 16, i / 16), (10, 10));
        assert_eq!(down_levels(&img, 0), img);
    }
}
