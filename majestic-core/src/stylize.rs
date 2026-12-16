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
    let vals: Vec<[f32; 5]> = c.iter().map(|v| {
        let l = luma(*v);
        [v[0], v[1], v[2], l, l * l]
    }).collect();
    let at = |v: &Vec<[f32; 5]>, x: usize, y: usize| v.get(y.min(h - 1) * w + x.min(w - 1)).copied().unwrap_or([0.0; 5]);
    // Rows: mean of x .. x + k.
    let mut rows = vec![[0.0f32; 5]; w * h];
    for y in 0..h {
        let mut acc = [0.0f64; 5];
        for x in 0..k {
            let v = at(&vals, x, y);
            for c in 0..5 {
                acc[c] += f64::from(v[c]);
            }
        }
        for x in 0..w {
            if let Some(o) = rows.get_mut(y * w + x) {
                *o = acc.map(|a| (a / k as f64) as f32);
            }
            let (add, sub) = (at(&vals, x + k, y), at(&vals, x, y));
            for c in 0..5 {
                acc[c] += f64::from(add[c]) - f64::from(sub[c]);
            }
        }
    }
    // Columns.
    let mut out = vec![[0.0f32; 5]; w * h];
    for x in 0..w {
        let mut acc = [0.0f64; 5];
        for y in 0..k {
            let v = at(&rows, x, y);
            for c in 0..5 {
                acc[c] += f64::from(v[c]);
            }
        }
        for y in 0..h {
            if let Some(o) = out.get_mut(y * w + x) {
                *o = acc.map(|a| (a / k as f64) as f32);
            }
            let (add, sub) = (at(&rows, x, y + k), at(&rows, x, y));
            for c in 0..5 {
                acc[c] += f64::from(add[c]) - f64::from(sub[c]);
            }
        }
    }
    out
}

/// The Kuwahara filter of straight colours `c` with windows of side `r + 1`.
pub fn kuwahara(c: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    let k = r + 1;
    let m = box_means(c, w, h, k);
    let get = |x: isize, y: isize| {
        let (x, y) = (x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize);
        m.get(y * w + x).copied().unwrap_or([0.0; 5])
    };
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let r = r as isize;
            let mut best = ([0.0f32; 3], f32::INFINITY);
            for (ox, oy) in [(-r, -r), (0, -r), (-r, 0), (0, 0)] {
                let q = get(x + ox, y + oy);
                let var = q[4] - q[3] * q[3];
                if var < best.1 {
                    best = ([q[0], q[1], q[2]], var);
                }
            }
            best.0
        })
        .collect()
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
    let mut t: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let (gx, gy) = ((at(x + 1, y) - at(x - 1, y)) * 0.5, (at(x, y + 1) - at(x, y - 1)) * 0.5);
            [gx * gx, gy * gy, gx * gy]
        })
        .collect();
    let r = r.max(1);
    for _ in 0..3 {
        t = box3(&t, w, h, r);
    }
    t.iter()
        .map(|m| {
            // Main eigenvector angle of [[a, c], [c, b]]: ½·atan2(2c, a − b); the tangent is
            // 90° from it.
            let ang = 0.5 * (2.0 * m[2]).atan2(m[0] - m[1]) + std::f32::consts::FRAC_PI_2;
            [ang.cos(), ang.sin()]
        })
        .collect()
}

/// A box average of `src` over `(2r + 1)²`, edges repeated (running sums, any radius).
fn box3(src: &[[f32; 3]], w: usize, h: usize, r: usize) -> Vec<[f32; 3]> {
    let pass = |inp: &[[f32; 3]], len: usize, lines: usize, idx: &dyn Fn(usize, usize) -> usize| -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; inp.len()];
        let n = (2 * r + 1) as f32;
        for line in 0..lines {
            let get = |i: isize| inp[idx(line, i.clamp(0, len as isize - 1) as usize)];
            let mut acc = [0.0f32; 3];
            for i in -(r as isize)..=(r as isize) {
                let v = get(i);
                for c in 0..3 {
                    acc[c] += v[c];
                }
            }
            for i in 0..len {
                out[idx(line, i)] = acc.map(|v| v / n);
                let (add, sub) = (get(i as isize + r as isize + 1), get(i as isize - r as isize));
                for c in 0..3 {
                    acc[c] += add[c] - sub[c];
                }
            }
        }
        out
    };
    let a = pass(src, w, h, &|line, i| line * w + i);
    pass(&a, h, w, &|line, i| i * w + line)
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

/// `img` (`w × h`) halved each way by 2 × 2 averages (odd edges repeat): `(small, sw, sh)`.
pub fn halve<const N: usize>(img: &[[f32; N]], w: usize, h: usize) -> (Vec<[f32; N]>, usize, usize) {
    let (sw, sh) = (w.div_ceil(2).max(1), h.div_ceil(2).max(1));
    let mut out = vec![[0.0f32; N]; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = [0.0f32; N];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (xx, yy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                let v = img[yy * w + xx];
                for c in 0..N {
                    acc[c] += v[c];
                }
            }
            out[y * sw + x] = acc.map(|v| v * 0.25);
        }
    }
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
