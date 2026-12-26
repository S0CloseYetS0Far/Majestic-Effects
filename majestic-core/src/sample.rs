//! Bilinear sampling.
//!
//! Pixel `(x, y)` covers the square from `(x, y)` to `(x + 1, y + 1)`, so its centre is at
//! `(x + 0.5, y + 0.5)`. To read the image at an arbitrary point `(fx, fy)` we find the four
//! pixel centres around it and blend them by how close the point is to each one (linear in x,
//! then linear in y: "bi-linear"). Sampling exactly at a pixel centre returns that pixel.
//!
//! Outside the image everything is transparent, so a shifted channel slides off the frame
//! instead of repeating the border.

use crate::{Image, Px};

/// The image at point (`fx`, `fy`) (pixel units, (0, 0) = top-left corner of the frame).
pub fn bilinear(img: &Image, fx: f64, fy: f64) -> Px {
    if !(fx.is_finite() && fy.is_finite()) {
        return [0.0; 4];
    }
    // Move from "corner" coordinates to "centre" coordinates.
    let (x, y) = (fx - 0.5, fy - 0.5);
    // Far outside: avoid huge casts.
    let lim = (img.width.max(img.height) as f64) + 2.0;
    if x < -2.0 || y < -2.0 || x > lim || y > lim {
        return [0.0; 4];
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = ((x - x0) as f32, (y - y0) as f32);
    let (x0, y0) = (x0 as isize, y0 as isize);
    // Fast path: all four pixels inside the frame, read as two pairs of neighbours.
    // (WebAssembly plug-ins run in an interpreter, so the few instructions saved per sample
    // matter: effects take tens of samples per pixel.)
    if let (Some(top), Some(bottom)) = (pair(img, x0, y0), pair(img, x0, y0 + 1)) {
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let t = top[0][c] + (top[1][c] - top[0][c]) * tx;
            let b = bottom[0][c] + (bottom[1][c] - bottom[0][c]) * tx;
            out[c] = t + (b - t) * ty;
        }
        return out;
    }
    let p00 = img.get(x0, y0);
    let p10 = img.get(x0 + 1, y0);
    let p01 = img.get(x0, y0 + 1);
    let p11 = img.get(x0 + 1, y0 + 1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * tx;
        let bottom = p01[c] + (p11[c] - p01[c]) * tx;
        out[c] = top + (bottom - top) * ty;
    }
    out
}

/// Pixels `(x, y)` and `(x + 1, y)` when both are inside the frame.
#[inline(always)]
fn pair(img: &Image, x: isize, y: isize) -> Option<&[Px; 2]> {
    if x < 0 || y < 0 || x as usize + 1 >= img.width || y as usize >= img.height {
        return None;
    }
    let i = y as usize * img.width + x as usize;
    img.data.get(i..i + 2).and_then(|s| s.try_into().ok())
}

/// [`bilinear_edge`] reading only channel `ch` and alpha: `[channel, alpha]`. Cheaper when an
/// effect samples each channel at a different place.
pub fn bilinear_channel(img: &Image, fx: f64, fy: f64, ch: usize, edge: Edge) -> [f32; 2] {
    let (mut fx, mut fy) = (fx, fy);
    if edge == Edge::Repeat && img.width > 0 && img.height > 0 && fx.is_finite() && fy.is_finite() {
        fx = fx.clamp(0.5, img.width as f64 - 0.5);
        fy = fy.clamp(0.5, img.height as f64 - 0.5);
    }
    let (x, y) = (fx - 0.5, fy - 0.5);
    if x.is_finite()
        && y.is_finite()
        && x >= -1.0
        && y >= -1.0
        && x < img.width as f64
        && y < img.height as f64
    {
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = ((x - x0) as f32, (y - y0) as f32);
        if let (Some(top), Some(bottom)) = (
            pair(img, x0 as isize, y0 as isize),
            pair(img, x0 as isize, y0 as isize + 1),
        ) {
            let mut out = [0.0f32; 2];
            for (o, c) in out.iter_mut().zip([ch.min(3), 3]) {
                let t = top[0][c] + (top[1][c] - top[0][c]) * tx;
                let b = bottom[0][c] + (bottom[1][c] - bottom[0][c]) * tx;
                *o = t + (b - t) * ty;
            }
            return out;
        }
    }
    let p = bilinear_edge(img, fx, fy, edge);
    [p[ch.min(3)], p[3]]
}

/// What lies beyond a frame's edges for effects that move the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    /// Nothing (transparent).
    No,
    /// The picture again, side by side.
    Tile,
    /// The picture mirrored, so that the edges meet without a seam.
    Reflect,
}

/// The options of a *Wrap* popup, in [`Wrap::from_index`]'s order.
pub const WRAPS: &[&str] = &["No", "Tile", "Reflect"];

impl Wrap {
    pub fn from_index(i: usize) -> Wrap {
        [Wrap::No, Wrap::Tile, Wrap::Reflect][i.min(2)]
    }

    /// Where in `0..n` (pixels, edges included) the point `v` of the wrapped picture is.
    #[inline(always)]
    pub fn fold(self, v: f32, n: f32) -> f32 {
        match self {
            Wrap::No => v,
            Wrap::Tile => v - (v / n).floor() * n,
            Wrap::Reflect => {
                let u = v - (v / (2.0 * n)).floor() * 2.0 * n;
                if u > n { 2.0 * n - u } else { u }
            }
        }
    }
}

/// `pixels` (`w × h`) with `mx` and `my` more pixels on each side, filled as `wrap` says.
pub fn extended(pixels: &[Px], w: usize, h: usize, mx: usize, my: usize, wrap: Wrap) -> Image {
    let (ew, eh) = (w + 2 * mx, h + 2 * my);
    let mut out = Image::new(ew, eh);
    if w == 0 || h == 0 {
        return out;
    }
    // The source column or row of every column or row of the result.
    let from = |i: usize, m: usize, n: usize| -> Option<usize> {
        let v = i as i64 - m as i64;
        let n = n as i64;
        match wrap {
            Wrap::No => (0..n).contains(&v).then_some(v as usize),
            Wrap::Tile => Some(v.rem_euclid(n) as usize),
            Wrap::Reflect => {
                let u = v.rem_euclid(2 * n);
                Some(if u >= n { 2 * n - 1 - u } else { u } as usize)
            }
        }
    };
    let xs: Vec<Option<usize>> = (0..ew).map(|x| from(x, mx, w)).collect();
    crate::par::rows(&mut out.data, ew, |y0, band| {
        for (j, row) in band.chunks_exact_mut(ew).enumerate() {
            let Some(src) = from(y0 + j, my, h).and_then(|y| pixels.get(y * w..y * w + w)) else { continue };
            for (o, x) in row.iter_mut().zip(&xs) {
                if let Some(v) = x.and_then(|x| src.get(x)) {
                    *o = *v;
                }
            }
        }
    });
    out
}

/// What a sample outside the frame reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Transparent: content slides off the frame.
    Transparent,
    /// The nearest edge pixel: footage that fills the frame keeps filling it.
    Repeat,
}

/// [`bilinear`] with a choice of what lies outside the frame. `Repeat` clamps the point into
/// the frame's pixel centres before sampling, so the border pixels extend outward.
pub fn bilinear_edge(img: &Image, fx: f64, fy: f64, edge: Edge) -> Px {
    match edge {
        Edge::Transparent => bilinear(img, fx, fy),
        Edge::Repeat => {
            if !(fx.is_finite() && fy.is_finite()) || img.width == 0 || img.height == 0 {
                return [0.0; 4];
            }
            let fx = fx.clamp(0.5, img.width as f64 - 0.5);
            let fy = fy.clamp(0.5, img.height as f64 - 0.5);
            bilinear(img, fx, fy)
        }
    }
}

/// An image prepared for fast bilinear sampling: a copy with a one-pixel border around it
/// (transparent, or the edge pixels repeated). Any point, however far outside, clamps onto the
/// border, which reads what lies outside the frame, so a sample needs no edge cases at all.
///
/// Effects that take many samples per pixel (rays, distortions) use this. WebAssembly
/// plug-ins run in an interpreter, where [`bilinear`]'s checks for every corner case cost
/// about four times as much as the sample itself.
pub struct Padded {
    /// Padded width and height (frame + 2).
    pw: usize,
    ph: usize,
    data: Vec<Px>,
}

impl Padded {
    pub fn new(img: &Image, edge: Edge) -> Padded {
        Padded::of(img.width, img.height, &img.data, edge)
    }

    /// [`Padded::new`] straight from a frame's pixels (`w × h`): one copy instead of two.
    pub fn of(w: usize, h: usize, pixels: &[Px], edge: Edge) -> Padded {
        let (pw, ph) = (w + 2, h + 2);
        let mut data = vec![[0.0f32; 4]; pw * ph];
        if w > 0 && h > 0 {
            // Rows in parallel (each padded row is a copy of one frame row).
            crate::par::rows(&mut data, pw, |py0, band| {
                for (i, dst) in band.chunks_exact_mut(pw).enumerate() {
                    let py = py0 + i;
                    // Row of the frame this padded row shows: the border rows repeat the edge
                    // rows (only used with `Edge::Repeat`).
                    let inside = (1..=h).contains(&py);
                    if !inside && edge == Edge::Transparent {
                        continue;
                    }
                    let y = py.saturating_sub(1).min(h - 1);
                    let Some(src) = pixels.get(y * w..y * w + w) else {
                        continue;
                    };
                    if let Some(mid) = dst.get_mut(1..=w) {
                        mid.copy_from_slice(src);
                    }
                    if let (Edge::Repeat, Some(first), Some(last)) =
                        (edge, src.first(), src.last())
                    {
                        if let Some(d) = dst.first_mut() {
                            *d = *first;
                        }
                        if let Some(d) = dst.last_mut() {
                            *d = *last;
                        }
                    }
                }
            });
        }
        Padded { pw, ph, data }
    }

    /// An empty (transparent) `w × h` picture, for [`Padded::fill`].
    pub fn empty(w: usize, h: usize) -> Padded {
        Padded { pw: w + 2, ph: h + 2, data: vec![[0.0; 4]; (w + 2) * (h + 2)] }
    }

    /// Draws the picture anew in the memory it already has: `f(y, row)` sets every pixel of
    /// frame row `y`. The border then follows from `edge`.
    pub fn fill(&mut self, edge: Edge, f: impl Fn(usize, &mut [Px]) + Sync) {
        let (pw, ph) = (self.pw, self.ph);
        if pw < 3 || ph < 3 {
            return;
        }
        let border = |v: Px| if edge == Edge::Repeat { v } else { [0.0; 4] };
        crate::par::rows(&mut self.data[pw..pw * (ph - 1)], pw, |y0, band| {
            for (i, row) in band.chunks_exact_mut(pw).enumerate() {
                f(y0 + i, &mut row[1..pw - 1]);
                (row[0], row[pw - 1]) = (border(row[1]), border(row[pw - 2]));
            }
        });
        for x in 0..pw {
            self.data[x] = border(self.data[pw + x]);
            self.data[(ph - 1) * pw + x] = border(self.data[(ph - 2) * pw + x]);
        }
    }

    /// [`Padded::at`] for a point known to lie within the frame or its one-pixel border
    /// (`−0.5 ≤ fx ≤ width + 0.5`, likewise `fy`): no clamping. A point outside still reads
    /// safely (an edge pixel or transparent), just not exactly.
    #[inline(always)]
    pub fn at_inside(&self, fx: f32, fy: f32) -> Px {
        self.at_padded(fx + 0.5, fy + 0.5)
    }

    /// `sum` plus `n` samples along a straight line: the points `from − t·v` for
    /// `t = at[0], at[0] + at[1], …`, all of them inside (see [`Padded::at_inside`]).
    #[inline(always)]
    pub fn line_inside(&self, sum: Px, from: [f32; 2], v: [f32; 2], at: [f32; 2], n: usize) -> Px {
        self.line_of::<true>(sum, from, v, at, n)
    }

    /// [`Padded::line_inside`] for points anywhere (read as [`Padded::at`] does).
    #[inline(always)]
    pub fn line(&self, sum: Px, from: [f32; 2], v: [f32; 2], at: [f32; 2], n: usize) -> Px {
        self.line_of::<false>(sum, from, v, at, n)
    }

    #[inline(always)]
    fn line_of<const INSIDE: bool>(&self, sum: Px, from: [f32; 2], v: [f32; 2], at: [f32; 2], n: usize) -> Px {
        #[cfg(target_arch = "x86_64")]
        if self.data.len() > self.pw + 1 {
            use std::arch::x86_64::*;
            let (pw, last) = (self.pw, self.data.len() - self.pw - 2);
            let mut out = sum;
            // SAFETY: SSE2 is part of every x86-64 processor. `i` is at most `last`, so the
            // four pixels read, up to `i + pw + 1`, lie inside `data`.
            unsafe {
                let mut acc = _mm_loadu_ps(sum.as_ptr());
                let one = _mm_set1_ps(1.0);
                let (right, bottom) = ((self.pw - 1) as f32, (self.ph - 1) as f32);
                for k in 0..n {
                    let t = at[0] + k as f32 * at[1];
                    let (mut x, mut y) = (from[0] + 0.5 - t * v[0], from[1] + 0.5 - t * v[1]);
                    if !INSIDE {
                        (x, y) = (crate::fast::clamp(x, 0.0, right), crate::fast::clamp(y, 0.0, bottom));
                    }
                    let (x0, y0) = (whole(x).min(pw as u32 - 2), whole(y).min(self.ph as u32 - 2));
                    let i = (y0 as usize * pw + x0 as usize).min(last);
                    let (tx, ty) = (_mm_set1_ps(x - x0 as f32), _mm_set1_ps(y - y0 as f32));
                    let (sx, sy) = (_mm_sub_ps(one, tx), _mm_sub_ps(one, ty));
                    let p = self.data.as_ptr().add(i).cast::<f32>();
                    let q = p.add(pw * 4);
                    let top = _mm_add_ps(_mm_mul_ps(_mm_loadu_ps(p), sx), _mm_mul_ps(_mm_loadu_ps(p.add(4)), tx));
                    let low = _mm_add_ps(_mm_mul_ps(_mm_loadu_ps(q), sx), _mm_mul_ps(_mm_loadu_ps(q.add(4)), tx));
                    acc = _mm_add_ps(acc, _mm_add_ps(_mm_mul_ps(top, sy), _mm_mul_ps(low, ty)));
                }
                _mm_storeu_ps(out.as_mut_ptr(), acc);
            }
            return out;
        }
        (0..n).fold(sum, |mut acc, k| {
            let t = at[0] + k as f32 * at[1];
            let (x, y) = (from[0] - t * v[0], from[1] - t * v[1]);
            let q = if INSIDE { self.at_inside(x, y) } else { self.at(x, y) };
            (0..4).for_each(|c| acc[c] += q[c]);
            acc
        })
    }

    /// Channel `c` and alpha of [`Padded::at_inside`], for effects that read each colour at a
    /// place of its own.
    #[inline(always)]
    pub fn pair_inside(&self, fx: f32, fy: f32, c: usize) -> [f32; 2] {
        #[cfg(target_arch = "x86_64")]
        {
            let q = self.at_inside(fx, fy);
            [q[c & 3], q[3]]
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            let (x, y) = (fx + 0.5, fy + 0.5);
            let (x0, y0) = (whole(x).min(self.pw as u32 - 2), whole(y).min(self.ph as u32 - 2));
            let (tx, ty) = (x - x0 as f32, y - y0 as f32);
            let i = y0 as usize * self.pw + x0 as usize;
            let (Some([a, b]), Some([d, e])) = (self.data.get(i..i + 2), self.data.get(i + self.pw..i + self.pw + 2)) else {
                return [0.0; 2];
            };
            let (sx, sy) = (1.0 - tx, 1.0 - ty);
            let k = [sx * sy, tx * sy, sx * ty, tx * ty];
            [c & 3, 3].map(|c| a[c] * k[0] + b[c] * k[1] + d[c] * k[2] + e[c] * k[3])
        }
    }

    /// The level line at frame height `fy`, to read many points of: what depends on the height
    /// alone is worked out once. `gain` multiplies everything read.
    pub fn level_line(&self, fy: f32, gain: f32) -> LevelLine<'_> {
        let y = fy + 0.5;
        let y0 = whole(y).min(self.ph as u32 - 2);
        let ty = y - y0 as f32;
        let row = |j: usize| self.data.get(j * self.pw..(j + 1) * self.pw).unwrap_or(&[]);
        LevelLine { top: row(y0 as usize), low: row(y0 as usize + 1), k: [(1.0 - ty) * gain, ty * gain] }
    }

    /// Whether `(fx, fy)` is a point [`Padded::at_inside`] reads exactly.
    pub fn inside(&self, fx: f32, fy: f32) -> bool {
        (-0.5..=(self.pw - 1) as f32 - 0.5).contains(&fx)
            && (-0.5..=(self.ph - 1) as f32 - 0.5).contains(&fy)
    }

    /// Frame point `(fx, fy)` (pixels, (0, 0) = top-left corner), bilinear. Not-a-number
    /// coordinates read the top-left border.
    #[inline(always)]
    pub fn at(&self, fx: f32, fy: f32) -> Px {
        // Padded pixel centres: frame pixel x has its centre at x + 0.5, and sits at padded
        // column x + 1, so the padded centre coordinate is fx − 0.5 + 1.
        // `max` turns NaN into 0; the clamps keep x0 + 1 and y0 + 1 inside the padded image.
        let x = crate::fast::clamp(fx + 0.5, 0.0, (self.pw - 1) as f32);
        let y = crate::fast::clamp(fy + 0.5, 0.0, (self.ph - 1) as f32);
        self.at_padded(x, y)
    }

    /// Bilinear sample at padded centre coordinates `x` in `0 ..= pw − 1`, `y` in
    /// `0 ..= ph − 1` (frame point + 0.5). Callers that know their points are inside (such as
    /// [`Padded::at_inside`]) skip the clamping in [`Padded::at`]. Coordinates outside that
    /// range (or not-a-number) still read inside the image, just not exactly.
    #[inline(always)]
    fn at_padded(&self, x: f32, y: f32) -> Px {
        // `whole` gives 0 for negative numbers and NaN, and the `min`s keep the 2 × 2 block
        // inside the padded image, so the four reads below are always in bounds.
        let (x0, y0) = (
            whole(x).min(self.pw as u32 - 2),
            whole(y).min(self.ph as u32 - 2),
        );
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let i = y0 as usize * self.pw + x0 as usize;
        if i + self.pw + 1 >= self.data.len() {
            return [0.0; 4]; // an empty image (never taken otherwise)
        }
        // SAFETY: i + pw + 1 < data.len() was just checked, and i, i + 1, i + pw are smaller.
        // (Unchecked reads matter here: WebAssembly plug-ins run in an interpreter, where the
        // four bounds checks cost about as much as the arithmetic.)
        let (a, b, c, d) = unsafe {
            (
                *self.data.get_unchecked(i),
                *self.data.get_unchecked(i + 1),
                *self.data.get_unchecked(i + self.pw),
                *self.data.get_unchecked(i + self.pw + 1),
            )
        };
        // The four corner weights once, then one multiply-add per corner and channel: fewer
        // instructions than three lerps per channel.
        let (sx, sy) = (1.0 - tx, 1.0 - ty);
        weighted([a, b, c, d], [sx * sy, tx * sy, sx * ty, tx * ty])
    }
}

/// A level line through a [`Padded`] picture (see [`Padded::level_line`]).
pub struct LevelLine<'a> {
    top: &'a [Px],
    low: &'a [Px],
    k: [f32; 2],
}

impl LevelLine<'_> {
    /// The colours at the pixels' own columns, the border's included: `line[i]` is what
    /// [`LevelLine::rgb`] reads at `i − ½`.
    pub fn mixed(&self, line: &mut Vec<[f32; 3]>) {
        line.clear();
        let k = self.k;
        line.extend(self.top.iter().zip(self.low).map(|(a, b)| [0, 1, 2].map(|c| a[c] * k[0] + b[c] * k[1])));
    }

    /// The colour at frame column `fx`, as [`Padded::at_inside`] reads it, without alpha.
    #[inline(always)]
    pub fn rgb(&self, fx: f32) -> [f32; 3] {
        let x = fx + 0.5;
        let x0 = (whole(x) as usize).min(self.top.len().saturating_sub(2));
        let (Some([a, b]), Some([c, d])) = (self.top.get(x0..x0 + 2), self.low.get(x0..x0 + 2)) else {
            return [0.0; 3];
        };
        let tx = x - x0 as f32;
        let sx = 1.0 - tx;
        let k = [sx * self.k[0], tx * self.k[0], sx * self.k[1], tx * self.k[1]];
        let at = |i: usize| a[i] * k[0] + b[i] * k[1] + c[i] * k[2] + d[i] * k[3];
        [at(0), at(1), at(2)]
    }
}

/// `x` without its fraction; 0 for negative numbers and NaN.
#[inline(always)]
fn whole(x: f32) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{_mm_cvttss_si32, _mm_set_ss};
        // SAFETY: SSE is part of every x86-64 processor. Out of range and NaN give i32::MIN.
        // (Far fewer instructions than `as u32`, which has to saturate.)
        unsafe { _mm_cvttss_si32(_mm_set_ss(x)) }.max(0) as u32
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        x as u32
    }
}

/// `p[0]·w[0] + p[1]·w[1] + p[2]·w[2] + p[3]·w[3]`, channel by channel.
#[inline(always)]
pub fn weighted(p: [Px; 4], w: [f32; 4]) -> Px {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set1_ps, _mm_storeu_ps};
        let mut out = [0.0f32; 4];
        // SAFETY: SSE is part of every x86-64 processor; each load and the store cover one
        // `[f32; 4]`. The same operations in the same order as below, four channels at once.
        unsafe {
            let part = |i: usize| _mm_mul_ps(_mm_loadu_ps(p[i].as_ptr()), _mm_set1_ps(w[i]));
            let sum = _mm_add_ps(_mm_add_ps(_mm_add_ps(part(0), part(1)), part(2)), part(3));
            _mm_storeu_ps(out.as_mut_ptr(), sum);
        }
        out
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let [a, b, c, d] = p;
        let at = |i: usize| a[i] * w[0] + b[i] * w[1] + c[i] * w[2] + d[i] * w[3];
        [at(0), at(1), at(2), at(3)]
    }
}

#[cfg(test)]
mod line_tests {
    use super::*;

    #[test]
    fn a_level_line_reads_like_single_points() {
        let px: Vec<Px> = (0..70).map(|i| [i as f32, (i * i % 13) as f32, 1.0, 0.5]).collect();
        let src = Padded::of(10, 7, &px, Edge::Transparent);
        for y in [-0.5, 0.0, 0.5, 3.2, 6.9, 7.5] {
            let line = src.level_line(y, 0.5);
            for x in [-0.5, 0.0, 0.5, 4.7, 9.9, 10.5] {
                let (a, b) = (line.rgb(x), src.at(x, y));
                assert!((0..3).all(|c| (a[c] - 0.5 * b[c]).abs() < 1e-4), "{x} {y}: {a:?} {b:?}");
            }
            let mut all = vec![];
            line.mixed(&mut all);
            assert_eq!(all.len(), 12);
            for (i, a) in all.iter().enumerate() {
                let b = line.rgb(i as f32 - 0.5);
                assert!((0..3).all(|c| (a[c] - b[c]).abs() < 1e-4), "{i} {y}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_line_is_the_sum_of_its_samples() {
        let px: Vec<Px> = (0..70).map(|i| [i as f32, (i * i % 13) as f32, 1.0, 0.5]).collect();
        for edge in [Edge::Repeat, Edge::Transparent] {
            let src = Padded::of(10, 7, &px, edge);
            for (from, v, at, n) in [
                ([5.0, 3.5], [1.0, 0.5], [-2.0, 0.7], 6),
                ([1.0, 1.0], [-3.0, 2.0], [-4.0, 1.3], 9),
                ([9.9, 6.9], [f32::NAN, 1e9], [0.0, 1.0], 3),
                ([-0.5, -0.5], [0.0, 0.0], [0.0, 0.0], 1),
                ([10.5, 7.5], [0.0, 0.0], [0.0, 0.0], 1),
            ] {
                let mut sum = [1.0f32; 4];
                let mut inside = true;
                for k in 0..n {
                    let t = at[0] + k as f32 * at[1];
                    let (x, y) = (from[0] - t * v[0], from[1] - t * v[1]);
                    inside &= src.inside(x, y);
                    let q = src.at(x, y);
                    (0..4).for_each(|c| sum[c] += q[c]);
                }
                let near = |a: Px| (0..4).all(|c| (a[c] - sum[c]).abs() < 1e-3);
                assert!(near(src.line([1.0; 4], from, v, at, n)), "{from:?} {v:?}");
                assert!(!inside || near(src.line_inside([1.0; 4], from, v, at, n)), "{from:?} {v:?}");
            }
        }
        // A picture drawn in place is the same as a new one, border included.
        for edge in [Edge::Repeat, Edge::Transparent] {
            let mut own = Padded::empty(10, 7);
            own.fill(edge, |y, row| row.copy_from_slice(&px[y * 10..y * 10 + 10]));
            assert_eq!(own.data, Padded::of(10, 7, &px, edge).data);
        }
        Padded::empty(0, 0).fill(Edge::Repeat, |_, _| ());
    }
}

#[cfg(test)]
mod wrap_tests {
    use super::*;

    #[test]
    fn wraps_tile_and_mirror() {
        assert_eq!([-1.0, 5.0, 9.0].map(|v| Wrap::Tile.fold(v, 4.0)), [3.0, 1.0, 1.0]);
        assert_eq!([-1.0, 5.0, 9.0].map(|v| Wrap::Reflect.fold(v, 4.0)), [1.0, 3.0, 1.0]);
        let px: Vec<Px> = (0..3).map(|i| [i as f32; 4]).collect();
        let row = |w| extended(&px, 3, 1, 2, 0, w).data.iter().map(|p| p[0]).collect::<Vec<_>>();
        assert_eq!(row(Wrap::Tile), [1.0, 2.0, 0.0, 1.0, 2.0, 0.0, 1.0]);
        assert_eq!(row(Wrap::Reflect), [1.0, 0.0, 0.0, 1.0, 2.0, 2.0, 1.0]);
        assert_eq!(row(Wrap::No), [0.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Image {
        let mut img = Image::new(4, 3);
        for y in 0..3 {
            for x in 0..4 {
                img.data[y * 4 + x] = [x as f32, y as f32, 0.0, 1.0];
            }
        }
        img
    }

    #[test]
    fn centres_return_the_pixel_and_midpoints_average() {
        let img = ramp();
        assert_eq!(bilinear(&img, 1.5, 2.5), [1.0, 2.0, 0.0, 1.0]);
        let mid = bilinear(&img, 2.0, 1.5);
        assert!((mid[0] - 1.5).abs() < 1e-6 && (mid[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn outside_is_transparent() {
        let img = ramp();
        assert_eq!(bilinear(&img, -10.0, 1.0), [0.0; 4]);
        assert_eq!(bilinear(&img, 1.0, 1e300), [0.0; 4]);
        assert_eq!(bilinear(&img, f64::NAN, 1.0), [0.0; 4]);
        // Half a pixel past the edge: half the edge pixel.
        let edge = bilinear(&img, 0.0, 0.5);
        assert!((edge[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn repeat_extends_the_border() {
        let img = ramp();
        assert_eq!(
            bilinear_edge(&img, -50.0, 2.5, Edge::Repeat),
            [0.0, 2.0, 0.0, 1.0]
        );
        assert_eq!(
            bilinear_edge(&img, 99.0, 99.0, Edge::Repeat),
            [3.0, 2.0, 0.0, 1.0]
        );
        assert_eq!(bilinear_edge(&img, -50.0, 2.5, Edge::Transparent), [0.0; 4]);
        assert_eq!(
            bilinear_edge(&Image::new(0, 0), 0.0, 0.0, Edge::Repeat),
            [0.0; 4]
        );
    }

    #[test]
    fn channel_sampler_matches_the_full_one() {
        let img = ramp();
        for (fx, fy) in [
            (1.3, 1.7),
            (0.1, 0.2),
            (3.9, 2.9),
            (-0.7, 1.0),
            (5.0, 1.0),
            (2.0, -3.0),
            (f64::NAN, 1.0),
        ] {
            for edge in [Edge::Transparent, Edge::Repeat] {
                let full = bilinear_edge(&img, fx, fy, edge);
                for ch in 0..4 {
                    let got = bilinear_channel(&img, fx, fy, ch, edge);
                    assert!(
                        (got[0] - full[ch]).abs() < 1e-6 && (got[1] - full[3]).abs() < 1e-6,
                        "({fx}, {fy}) {edge:?} ch {ch}: {got:?} vs {full:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn padded_sampler_matches_bilinear() {
        let img = ramp();
        for edge in [Edge::Transparent, Edge::Repeat] {
            let p = Padded::new(&img, edge);
            for i in -30..=70 {
                for j in -20..=50 {
                    let (fx, fy) = (i as f64 * 0.13 - 0.7, j as f64 * 0.11 - 0.9);
                    let a = p.at(fx as f32, fy as f32);
                    let b = bilinear_edge(&img, fx, fy, edge);
                    for c in 0..4 {
                        assert!(
                            (a[c] - b[c]).abs() < 1e-4,
                            "({fx}, {fy}) {edge:?}: {a:?} vs {b:?}"
                        );
                    }
                }
            }
            // Far away and not-a-number.
            assert_eq!(p.at(1e30, -1e30), bilinear_edge(&img, 1e30, -1e30, edge));
            assert!(p.at(f32::NAN, 1.0).iter().all(|v| v.is_finite()));
        }
        let empty = Padded::new(&Image::new(0, 0), Edge::Repeat);
        assert_eq!(empty.at(0.5, 0.5), [0.0; 4]);
    }
}
