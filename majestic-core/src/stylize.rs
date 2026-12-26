//! Stylize building blocks shared by several effects: the Kuwahara filter (M_PaintStyle,
//! M_Dissolve's Paint) and pixel sorting (M_PixelSort, M_Dissolve's Pixel Sort).

use crate::Px;
use crate::color::LUMA_709;

fn luma(c: [f32; 3]) -> f32 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

/// Box means of (r, g, b, luma, luma²) over the `k × k` window whose top-left corner is each
/// pixel (edges repeated), from running sums along rows then columns.
pub fn box_means(c: &[[f32; 3]], w: usize, h: usize, k: usize) -> Vec<[f32; 5]> {
    let vals = crate::par::map(w * h, |i| {
        let v = c[i];
        let l = luma(v);
        [v[0], v[1], v[2], l, l * l]
    });
    // Rows, then columns as the rows of the transpose.
    let rows = crate::blur::transposed(&line_means(&vals, w, k), w, h);
    crate::blur::transposed(&line_means(&rows, h, k), h, w)
}

/// The mean of `x .. x + k` at every `x` of every line (`len` long, the last value repeated).
fn line_means(src: &[[f32; 5]], len: usize, k: usize) -> Vec<[f32; 5]> {
    let mut out = vec![[0.0f32; 5]; src.len()];
    let inv = 1.0 / k as f64;
    crate::par::rows(&mut out, len, |y0, band| {
        for (i, row) in band.chunks_exact_mut(len).enumerate() {
            let line = &src[(y0 + i) * len..(y0 + i + 1) * len];
            let mut acc = [0.0f64; 5];
            for x in 0..k {
                let v = line[x.min(len - 1)];
                for c in 0..5 {
                    acc[c] += f64::from(v[c]);
                }
            }
            let mut step = |o: &mut [f32; 5], add: &[f32; 5], sub: &[f32; 5]| {
                for c in 0..5 {
                    o[c] = (acc[c] * inv) as f32;
                    acc[c] += f64::from(add[c]) - f64::from(sub[c]);
                }
            };
            let (whole, rest) = row.split_at_mut(len.saturating_sub(k));
            for ((o, sub), add) in whole.iter_mut().zip(line).zip(&line[k.min(len)..]) {
                step(o, add, sub);
            }
            for (o, sub) in rest.iter_mut().zip(&line[len.saturating_sub(k)..]) {
                step(o, &line[len - 1], sub);
            }
        }
    });
    out
}

/// The Kuwahara filter of straight colours `c` with windows of side `r + 1`.
pub fn kuwahara(c: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    let k = r + 1;
    let m = box_means(c, w, h, k);
    let mut out = vec![[0.0f32; 3]; w * h];
    crate::par::rows(&mut out, w, |y0, band| {
        for (i, row) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + i;
            // The windows above and below, each starting `r` to the left or at the pixel.
            let above = &m[y.saturating_sub(r) * w..][..w];
            let below = &m[y * w..][..w];
            let calmest = |o: &mut [f32; 3], q: [&[f32; 5]; 4]| {
                let mut best = (q[0], f32::INFINITY);
                for q in q {
                    let var = q[4] - q[3] * q[3];
                    if var < best.1 {
                        best = (q, var);
                    }
                }
                *o = if best.1 < f32::INFINITY { [best.0[0], best.0[1], best.0[2]] } else { [0.0; 3] };
            };
            let edge = r.min(w);
            let (first, rest) = row.split_at_mut(edge);
            for (x, o) in first.iter_mut().enumerate() {
                calmest(o, [&above[0], &above[x], &below[0], &below[x]]);
            }
            for ((((o, a), b), c), d) in rest.iter_mut().zip(above).zip(&above[edge..]).zip(below).zip(&below[edge..]) {
                calmest(o, [a, b, c, d]);
            }
        }
    });
    out
}

fn straight(p: &Px) -> [f32; 3] {
    if p[3] <= 1e-6 { [0.0; 3] } else { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] }
}

pub fn brightness(p: &Px) -> f32 {
    let c = straight(p);
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

/// The sort key of a pixel: 0 brightness, 1 hue (0–1), 2 saturation (0–1).
pub fn key(p: &Px, which: usize) -> f32 {
    let c = straight(p);
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    match which {
        1 => {
            let d = mx - mn;
            if d <= 1e-6 {
                return 0.0;
            }
            let h = if mx == c[0] {
                ((c[1] - c[2]) / d).rem_euclid(6.0)
            } else if mx == c[1] {
                (c[2] - c[0]) / d + 2.0
            } else {
                (c[0] - c[1]) / d + 4.0
            };
            h / 6.0
        }
        2 => {
            if mx <= 1e-6 { 0.0 } else { (mx - mn) / mx }
        }
        _ => brightness(p),
    }
}

/// Sorts one line in place: runs inside [lo, hi] (by brightness), at most `max_len` long.
pub fn sort_line(line: &mut [Px], lo: f32, hi: f32, which: usize, max_len: usize, descending: bool) {
    let n = line.len();
    let mut i = 0;
    let mut buf: Vec<(f32, Px)> = Vec::new();
    while i < n {
        let inside = |p: &Px| {
            let b = brightness(p);
            b >= lo && b <= hi
        };
        if !inside(&line[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && inside(&line[j]) && (max_len == 0 || j - i < max_len) {
            j += 1;
        }
        buf.clear();
        buf.extend(line[i..j].iter().map(|p| (key(p, which), *p)));
        if descending {
            buf.sort_by(|a, b| b.0.total_cmp(&a.0));
        } else {
            buf.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        for (o, (_, p)) in line[i..j].iter_mut().zip(&buf) {
            *o = *p;
        }
        i = j;
    }
}


/// The direction along the edges at every pixel of brightness `l` (`w × h`): the unit vector
/// across the smoothed structure tensor's main gradient, turned 90°, so strokes follow
/// contours. The tensor (`gx²`, `gy²`, `gx·gy` of central differences) is box-averaged over
/// `r` px each way (three passes), which steadies the direction in flat or noisy areas.
pub fn orientation(l: &[f32], w: usize, h: usize, r: usize) -> Vec<[f32; 2]> {
    let at = |x: isize, y: isize| l.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
    let mut t: Vec<[f32; 3]> = crate::par::map(w * h, |i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let (gx, gy) = ((at(x + 1, y) - at(x - 1, y)) * 0.5, (at(x, y + 1) - at(x, y - 1)) * 0.5);
            [gx * gx, gy * gy, gx * gy]
        });
    let r = r.max(1);
    for _ in 0..3 {
        t = box3(&t, w, h, r);
    }
    crate::par::map(t.len(), |i| {
            let m = t[i];
            // Main eigenvector angle of [[a, c], [c, b]]: ½·atan2(2c, a − b); the tangent is
            // 90° from it.
            let ang = 0.5 * (2.0 * m[2]).atan2(m[0] - m[1]) + std::f32::consts::FRAC_PI_2;
            [ang.cos(), ang.sin()]
        })
}

/// A box average of `src` over `(2r + 1)²`, edges repeated (running sums, any radius).
fn box3(src: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    let pass = |inp: &[[f32; 3]], len: usize| -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; inp.len()];
        let n = (2 * r + 1) as f32;
        crate::par::rows(&mut out, len, |y0, band| {
            for (j, row) in band.chunks_exact_mut(len).enumerate() {
                let line = &inp[(y0 + j) * len..(y0 + j + 1) * len];
                let mut acc = [0.0f32; 3];
                for i in -(r as isize)..=(r as isize) {
                    let v = line[i.clamp(0, len as isize - 1) as usize];
                    for c in 0..3 {
                        acc[c] += v[c];
                    }
                }
                for (i, o) in row.iter_mut().enumerate() {
                    *o = acc.map(|v| v / n);
                    let (add, sub) = (line[(i + r + 1).min(len - 1)], line[i.saturating_sub(r)]);
                    for c in 0..3 {
                        acc[c] += add[c] - sub[c];
                    }
                }
            }
        });
        out
    };
    let a = crate::blur::transposed(&pass(src, w), w, h);
    crate::blur::transposed(&pass(&a, h), h, w)
}

/// Line-integral smearing: each pixel of `img` (`w × h`, any `N` channels) averaged along its
/// own direction `dir` over `±len` px (`2n + 1` bilinear samples, nearest-edge outside). Used
/// for brush strokes and pencil lines that follow the picture's contours.
pub fn smear<const N: usize>(img: &[[f32; N]], w: usize, h: usize, dir: &[[f32; 2]], len: f32, n: usize) -> Vec<[f32; N]> {
    let sample = |x: f32, y: f32| -> [f32; N] {
        let x = (x - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (y - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |a: usize, b: usize| img[b * w + a];
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        let mut o = [0.0f32; N];
        for k in 0..N {
            o[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
        }
        o
    };
    let n = n.max(1);
    let mut out = vec![[0.0f32; N]; w * h];
    crate::par::rows(&mut out, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let d = dir[y * w + x];
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut acc = [0.0f32; N];
            for k in 0..=(2 * n) {
                let t = (k as f32 / n as f32 - 1.0) * len;
                let v = sample(cx + d[0] * t, cy + d[1] * t);
                for c in 0..N {
                    acc[c] += v[c];
                }
            }
            *o = acc.map(|v| v / (2 * n + 1) as f32);
        }
    });
    out
}

/// `img` (`w × h`) halved each way by 2 × 2 averages (odd edges repeat): `(small, sw, sh)`.
pub fn halve<const N: usize>(img: &[[f32; N]], w: usize, h: usize) -> (Vec<[f32; N]>, usize, usize) {
    let (sw, sh) = (w.div_ceil(2).max(1), h.div_ceil(2).max(1));
    let mut out = vec![[0.0f32; N]; sw * sh];
    crate::par::rows(&mut out, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % sw, y0 + i / sw);
            let mut acc = [0.0f32; N];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (xx, yy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                let v = img[yy * w + xx];
                for c in 0..N {
                    acc[c] += v[c];
                }
            }
            *o = acc.map(|v| v * 0.25);
        }
    });
    (out, sw, sh)
}

/// `small` (`sw × sh`) scaled back up to `w × h` (twice the size, bilinear, pixel centres
/// aligned).
pub fn double<const N: usize>(small: &[[f32; N]], sw: usize, sh: usize, w: usize, h: usize) -> Vec<[f32; N]> {
    let mut out = vec![[0.0f32; N]; w * h];
    crate::par::rows(&mut out, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let fx = ((x as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (sw - 1) as f32);
            let fy = ((y as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0i) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0i + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0i as f32);
            let p = |a: usize, b: usize| small[b * sw + a];
            let (a, b, c, d) = (p(x0, y0i), p(x1, y0i), p(x0, y1), p(x1, y1));
            for k in 0..N {
                o[k] = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
            }
        }
    });
    out
}

#[cfg(test)]
mod stroke_tests {
    use super::*;

    #[test]
    fn strokes_follow_a_vertical_edge() {
        // Left half dark, right half bright: the edge runs up and down, so the tangent is
        // vertical.
        let (w, h) = (20usize, 20usize);
        let l: Vec<f32> = (0..w * h).map(|i| if i % w < 10 { 0.0 } else { 1.0 }).collect();
        let d = orientation(&l, w, h, 2);
        let t = d[10 * w + 10];
        assert!(t[1].abs() > 0.99, "{t:?}");
        // Smearing along vertical lines keeps the edge sharp.
        let img: Vec<[f32; 1]> = l.iter().map(|v| [*v]).collect();
        let s = smear(&img, w, h, &d, 4.0, 4);
        assert!(s[10 * w + 5][0] < 0.01 && s[10 * w + 15][0] > 0.99);
    }
}
