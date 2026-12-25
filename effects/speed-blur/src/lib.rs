//! # M_SpeedBlur
//!
//! Motion blur along a path: **Directional** (a straight streak, as from a fast pan),
//! **Zoom** (streaks running to and from a centre, as from a fast push in) or **Spin** (arcs
//! around a centre, as from a spinning wheel).
//!
//! ## How it works
//!
//! A camera shutter that stays open while the picture moves records the average of every
//! position the picture passed through. So each output pixel is the average of the source at
//! `N` evenly spaced points of its path:
//!
//! ```text
//! out(p) = (1/N) · Σ_n src(T(t₀ + n·δ) p),   n = 0 … N − 1
//! ```
//!
//! where `T(t)` moves a point by "amount `t`" of the motion:
//!
//! | Blur Type | `T(t) p` | `t` is |
//! |---|---|---|
//! | Directional | `p + t · d` (`d` the unit direction) | a distance in pixels |
//! | Zoom | `c + (p − c) · e^t` | a log scale factor |
//! | Spin | `c + R(t) (p − c)` (`R` a rotation) | an angle in radians |
//!
//! *Centered* spreads the samples evenly before and after the pixel's own position; *Trailing*
//! puts them all on one side (see [`plan`]), so the streak trails behind the motion.
//!
//! **Directional: running sums.** Straight streaks are all parallel, so the picture is first
//! resampled along lines in the streak direction (a shear), each line is averaged with a
//! running sum (two lookups per pixel at any length, see [`directional_blur`]), and the result
//! is sheared back. The cost doesn't depend on the length at all.
//!
//! **Zoom and Spin: rings and rays.** These streaks run along circles around the centre
//! (Spin) or rays out of it (Zoom). The picture is read along rings or rays about a pixel
//! apart, each is averaged with running sums in the same way, and the result is spread back
//! onto the pixels (see [`polar`]). Again the cost doesn't depend on the length. (Zoom
//! averages uniformly in distance along the ray, as for a zoom at a steady speed.)
//!
//! **Fallback: passes.** With the centre far outside the frame, rings and rays would mostly
//! miss it, so Zoom and Spin use a different method there: `T(a) ∘ T(b) = T(a + b)` (scale
//! factors multiply, rotations add), so the average of `4^m` samples can be built in `m`
//! passes of 4: pass `j` averages the previous pass at `T(k · 4^j · δ)`, `k = 0 … 3`, which
//! reads the source at every `T(n·δ)`, `n = k₀ + 4k₁ + 16k₂ + …`, exactly once
//! ([`speed_blur`]).
//!
//! Outside the frame the picture is transparent (or the edge pixels, with *Repeat Edge
//! Pixels*). The blur is done on premultiplied colour, so transparent areas don't darken the
//! streaks.
//!
//! ## Bounds
//!
//! Streaks stay inside the layer's buffer. On text and shape layers it is the whole
//! composition; on footage and solids, use *Repeat Edge Pixels* so the frame's edges don't
//! fade, or put M_SpeedBlur on an adjustment layer.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::mix;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider,
};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    popup("type", "Blur Type", &["Directional", "Zoom", "Spin"], 0),
    // Directional: layer pixels the picture moves while the shutter is open.
    slider("length", "Length", 40.0, 0.0, 4000.0, 0.0, 400.0, 1),
    angle("direction", "Direction", 90.0),
    // Zoom and Spin.
    point("center", "Center", [0.5, 0.5]),
    slider("zoom", "Zoom Amount", 20.0, 0.0, 95.0, 0.0, 80.0, 1),
    slider("spin", "Spin Angle", 10.0, 0.0, 360.0, 0.0, 90.0, 1),
    popup("smear", "Smear", &["Centered", "Trailing"], 0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.speedblur",
    name: "M_SpeedBlur",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Motion blur: directional streaks, zoom streaks to and from a centre, or spin arcs around it, centred or trailing.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub mod polar;

/// Samples per pass.
pub const TAPS: usize = 4;
/// Most passes: 4^6 = 4096 samples along a path.
pub const MAX_PASSES: usize = 6;

/// The kind of motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Unit direction `d`; `t` in pixels.
    Directional([f64; 2]),
    /// Centre; `t` a log scale.
    Zoom([f64; 2]),
    /// Centre; `t` in radians (positive = clockwise on screen).
    Spin([f64; 2]),
}

/// One sample's transform `s = c + M (p − c) + o`, as `[m00, m01, m10, m11, ox, oy]` with the
/// centre `c` kept separately.
type Affine = [f32; 6];

impl Motion {
    /// The transform `T(t)`.
    fn affine(self, t: f64) -> Affine {
        match self {
            Motion::Directional(d) => [1.0, 0.0, 0.0, 1.0, (d[0] * t) as f32, (d[1] * t) as f32],
            Motion::Zoom(_) => {
                let s = t.exp() as f32;
                [s, 0.0, 0.0, s, 0.0, 0.0]
            }
            Motion::Spin(_) => {
                // Image rows run downward, so this standard rotation matrix turns clockwise on
                // screen for positive angles.
                let (sin, cos) = (t.sin() as f32, t.cos() as f32);
                [cos, -sin, sin, cos, 0.0, 0.0]
            }
        }
    }

    fn center(self) -> [f64; 2] {
        match self {
            Motion::Directional(_) => [0.0, 0.0],
            Motion::Zoom(c) | Motion::Spin(c) => c,
        }
    }
}

/// The unit direction of an EffectCraft angle (0° = up, 90° = right, clockwise).
pub fn direction(deg: f64) -> [f64; 2] {
    let a = deg.to_radians();
    [a.sin(), -a.cos()]
}

/// The distance from `c` to the farthest corner of a `w × h` frame.
pub fn farthest_corner(c: [f64; 2], w: f64, h: f64) -> f64 {
    [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]]
        .iter()
        .map(|q: &[f64; 2]| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt())
        .fold(0.0, f64::max)
}

/// How many passes give samples at most a pixel apart along a path of `px` pixels: the
/// smallest `m` with `4^m ≥ px`, between 1 and [`MAX_PASSES`].
pub fn passes_for(px: f64) -> usize {
    let mut m = 1;
    let mut n = TAPS as f64;
    while n < px && m < MAX_PASSES {
        m += 1;
        n *= TAPS as f64;
    }
    m
}

/// One pass: every pixel becomes the average of `img` at its 4 transformed positions.
///
/// Written for the plug-in interpreter, which charges for every WebAssembly instruction: the
/// four sample points move linearly along a row (`s = base + step · x`), so each costs one
/// multiply-add per coordinate instead of a full matrix product, and rows whose samples all
/// fall inside the padded frame skip the clamping.
fn gather_pass(img: &Padded, w: usize, h: usize, c: [f64; 2], taps: &[Affine; TAPS]) -> Image {
    let mut out = Image::new(w, h);
    if w == 0 {
        return out;
    }
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    majestic_core::par::rows(&mut out.data, w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let dy = y as f32 + 0.5 - cy;
            // Sample point of tap k at column x: base[k] + step[k] · x.
            let dx0 = 0.5 - cx;
            let bx: [f32; TAPS] =
                std::array::from_fn(|k| cx + taps[k][0] * dx0 + taps[k][1] * dy + taps[k][4]);
            let by: [f32; TAPS] =
                std::array::from_fn(|k| cy + taps[k][2] * dx0 + taps[k][3] * dy + taps[k][5]);
            let sx: [f32; TAPS] = std::array::from_fn(|k| taps[k][0]);
            let sy: [f32; TAPS] = std::array::from_fn(|k| taps[k][2]);
            let last = (w - 1) as f32;
            let inside = (0..TAPS).all(|k| {
                img.inside(bx[k], by[k]) && img.inside(bx[k] + sx[k] * last, by[k] + sy[k] * last)
            });
            if inside {
                gather_row::<true>(img, row, &bx, &by, &sx, &sy);
            } else {
                gather_row::<false>(img, row, &bx, &by, &sx, &sy);
            }
        }
    });
    out
}

#[inline(always)]
fn gather_row<const INSIDE: bool>(
    img: &Padded,
    row: &mut [[f32; 4]],
    bx: &[f32; TAPS],
    by: &[f32; TAPS],
    sx: &[f32; TAPS],
    sy: &[f32; TAPS],
) {
    let at = |x: f32, y: f32| {
        if INSIDE {
            img.at_inside(x, y)
        } else {
            img.at(x, y)
        }
    };
    let mut xf = 0.0f32;
    for o in row.iter_mut() {
        let a = at(bx[0] + sx[0] * xf, by[0] + sy[0] * xf);
        let b = at(bx[1] + sx[1] * xf, by[1] + sy[1] * xf);
        let c = at(bx[2] + sx[2] * xf, by[2] + sy[2] * xf);
        let d = at(bx[3] + sx[3] * xf, by[3] + sy[3] * xf);
        *o = [
            (a[0] + b[0] + c[0] + d[0]) * 0.25,
            (a[1] + b[1] + c[1] + d[1]) * 0.25,
            (a[2] + b[2] + c[2] + d[2]) * 0.25,
            (a[3] + b[3] + c[3] + d[3]) * 0.25,
        ];
        xf += 1.0;
    }
}

/// The motion blur of `img`: the average of `img` at `T(lo + n·δ)` for `n = 0 … 4^m − 1`
/// (`δ = (hi − lo) / (4^m − 1)`), in `m` passes (see the module docs).
///
/// The start offset `lo` is shared out over the passes in proportion to their spans: pass `j`
/// covers `3 · 4^j · δ` of the total `hi − lo`, so it starts at `lo / (hi − lo)` times that.
/// For a centred blur every pass is then centred on its pixel, so each intermediate image only
/// needs the picture around its own pixels and reads past the frame's edges are as short as
/// they can be.
pub fn speed_blur(
    img: &Image,
    motion: Motion,
    lo: f64,
    hi: f64,
    passes: usize,
    edge: Edge,
) -> Image {
    let (w, h) = (img.width, img.height);
    let passes = passes.clamp(1, MAX_PASSES);
    let n = (TAPS as f64).powi(passes as i32);
    let span = hi - lo;
    let delta = span / (n - 1.0);
    let lead = if span > 0.0 { lo / span } else { 0.0 };
    let c = motion.center();
    let mut cur = Padded::new(img, edge);
    let mut out = img.clone();
    let mut step = delta;
    for j in 0..passes {
        let start = lead * 3.0 * step;
        let taps: [Affine; TAPS] = std::array::from_fn(|k| motion.affine(start + k as f64 * step));
        out = gather_pass(&cur, w, h, c, &taps);
        step *= TAPS as f64;
        if j + 1 < passes {
            cur = Padded::new(&out, edge);
        }
    }
    out
}

/// Directional blur by running sums: the exact average of `img` along `p + t·d`,
/// `t ∈ [lo, hi]` (buffer pixels, `d` a unit vector), in constant time per pixel whatever the
/// length.
///
/// For a mostly horizontal `d` (`|d_x| ≥ |d_y|`; otherwise the image is transposed first),
/// the streak through a pixel is the line `y = v + s·x` with slope `s = d_y / d_x`, `|s| ≤ 1`,
/// and `v` the line's height at `x = 0`. Measured by `x`, the streak covers
/// `x + u` for `u` between `lo·d_x` and `hi·d_x` (averaging over `x` or over `t` is the same,
/// as `dt = du / |d_x|` is constant along a line). So:
///
/// 1. **Shear.** For each integer `r`, resample the line `v = v₀ + r` at every pixel column:
///    `S_r(x) = img(x, v + s·x)`, interpolating between the two rows around it. `S_r` is the
///    picture along one streak line, laid out as a plain row.
/// 2. **Box by running sums.** With `F` the running sum of `S_r` (the integral of the row, as
///    if each pixel were a solid cell), the average over `[a, b]` is `(F(b) − F(a)) / (b − a)`:
///    two lookups per pixel at any length. `B_r(x)` is that average over the streak.
/// 3. **Unshear.** Pixel (`x`, `y`) lies on the line `v = y_c − s·x_c` (pixel centres), between
///    rows `r` and `r + 1` of the sheared picture; it gets their blend `(1 − f)·B_r + f·B_{r+1}`.
///    This is done as a scatter while each row `B_r` is made, so only one row is ever stored.
///
/// The two interpolations across the lines soften the picture across the streak by at most
/// about half a pixel; horizontal and vertical streaks are exact.
pub fn directional_blur(img: &Image, d: [f64; 2], lo: f64, hi: f64, edge: Edge) -> Image {
    if d[1].abs() > d[0].abs() {
        // Mostly vertical: blur the transpose, where it is mostly horizontal.
        let t = majestic_core::blur::transpose(img);
        let out = directional_blur(&t, [d[1], d[0]], lo, hi, edge);
        return majestic_core::blur::transpose(&out);
    }
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(w, h);
    if w == 0 || h == 0 || d[0] == 0.0 {
        return out;
    }
    let slope = d[1] / d[0];
    let (u0, u1) = if d[0] > 0.0 {
        (lo * d[0], hi * d[0])
    } else {
        (hi * d[0], lo * d[0])
    };
    let len = u1 - u0;
    if !(len.is_finite() && len > 1e-9 && slope.is_finite()) {
        return img.clone();
    }
    let repeat = edge == Edge::Repeat;
    // The frame with one extra row above and below it: transparent, or the edge rows
    // repeated. Every line then reads rows 0 ..= h + 1 of it without special cases.
    let mut padded = vec![[0.0f32; 4]; w * (h + 2)];
    if let (Some(dst), Some(src)) = (padded.get_mut(w..w * (h + 1)), img.data.get(..w * h)) {
        par::copy(dst, src);
    }
    if repeat {
        padded.copy_within(w..2 * w, 0);
        padded.copy_within(h * w..(h + 1) * w, (h + 1) * w);
    }
    let hf = h as f64;
    // The lines through pixel centres have v = y_c − s·x_c between these.
    let ends = [0.5 - slope * 0.5, 0.5 - slope * (w as f64 - 0.5)];
    let v_min = ends[0].min(ends[1]);
    let v_max = ends[0].max(ends[1]) + (hf - 1.0);
    // Grid of lines one pixel apart, aligned so that the line through the first column's
    // pixel centres is on it: horizontal streaks then need no interpolation across at all.
    let v0 = ends[0] - (ends[0] - v_min).ceil() - 1.0;
    let rows = (v_max - v0).ceil() as usize + 2;
    let inv = 1.0 / len;
    // Line `r`: the box averages for the columns it passes, appended to `vals`; returns its
    // height at x = 0 and those columns. `prefix[k]` is the sum of the sheared row's first k
    // pixels of the span (f64: a 4000-pixel running sum in f32 would lose the small
    // differences short streaks need).
    let line = |r: usize, sheared: &mut [[f32; 4]], prefix: &mut [[f64; 4]], vals: &mut Vec<[f32; 4]>| {
        let v = v0 + r as f64;
        // The output columns this line passes within a pixel of (v + s·x_c inside
        // (−0.5, h + 0.5)), and the sheared columns their streaks read.
        let (xa, xb) = if slope == 0.0 {
            (0, w)
        } else {
            let (t1, t2) = ((-0.5 - v) / slope - 0.5, (hf + 0.5 - v) / slope - 0.5);
            (
                t1.min(t2).floor().max(0.0).min(w as f64) as usize,
                (t1.max(t2).ceil() + 1.0).max(0.0).min(w as f64) as usize,
            )
        };
        if xa >= xb {
            return None;
        }
        let sa = (xa as f64 + 0.5 + u0 - 1.0).floor().clamp(0.0, w as f64) as usize;
        let sb = ((xb as f64 + 0.5 + u1 + 1.0).ceil().clamp(0.0, w as f64) as usize).max(sa);
        // 1. Shear: S(x) = the frame at height v + s·x_c, between padded rows j and j + 1.
        let row = sheared.get_mut(sa..sb)?;
        for (i, o) in row.iter_mut().enumerate() {
            let x = sa + i;
            let yy = (v + slope * (x as f64 + 0.5) + 0.5).clamp(0.0, hf + 1.0);
            let j = (yy as usize).min(h);
            let f = (yy - j as f64) as f32;
            let (Some(a), Some(b)) = (padded.get(j * w + x), padded.get((j + 1) * w + x)) else {
                continue;
            };
            *o = [
                a[0] + (b[0] - a[0]) * f,
                a[1] + (b[1] - a[1]) * f,
                a[2] + (b[2] - a[2]) * f,
                a[3] + (b[3] - a[3]) * f,
            ];
        }
        // 2. Running sums over the span.
        let mut acc = [0.0f64; 4];
        for (k, p) in row.iter().enumerate() {
            acc = [
                acc[0] + p[0] as f64,
                acc[1] + p[1] as f64,
                acc[2] + p[2] as f64,
                acc[3] + p[3] as f64,
            ];
            if let Some(slot) = prefix.get_mut(k + 1) {
                *slot = acc;
            }
        }
        let first = row.first().copied().unwrap_or([0.0; 4]);
        let last = row.last().copied().unwrap_or([0.0; 4]);
        let total = acc;
        let (saf, sbf) = (sa as f64, sb as f64);
        // The integral of the line from the span's start to column `a` (pixels as solid
        // cells). Streaks only run past the span where it ends at the frame's edge: past that
        // the line is transparent, or keeps the edge pixel (repeat).
        let integral = |a: f64| -> [f64; 4] {
            if a <= saf {
                return if repeat && sa == 0 {
                    first.map(|c| c as f64 * a)
                } else {
                    [0.0; 4]
                };
            }
            if a >= sbf {
                return if repeat && sb == w {
                    std::array::from_fn(|c| total[c] + last[c] as f64 * (a - sbf))
                } else {
                    total
                };
            }
            let k = (a - saf) as usize;
            let f = a - saf - k as f64;
            match (prefix.get(k), row.get(k)) {
                (Some(p), Some(px)) => [
                    p[0] + px[0] as f64 * f,
                    p[1] + px[1] as f64 * f,
                    p[2] + px[2] as f64 * f,
                    p[3] + px[3] as f64 * f,
                ],
                _ => total,
            }
        };
        // 3. Box average.
        vals.extend((xa..xb).map(|x| {
            let xc = x as f64 + 0.5;
            let (a, b) = (integral(xc + u0), integral(xc + u1));
            [
                ((b[0] - a[0]) * inv) as f32,
                ((b[1] - a[1]) * inv) as f32,
                ((b[2] - a[2]) * inv) as f32,
                ((b[3] - a[3]) * inv) as f32,
            ]
        }));
        Some((v, xa, xb))
    };
    // Lines are averaged in parallel, a batch at a time, then each band of output rows takes
    // its share of them in line order.
    let threads = par::threads();
    let (batch, per) = if threads == 1 { (1, 1) } else { (threads * 48, 16) };
    for start in (0..rows).step_by(batch) {
        let end = (start + batch).min(rows);
        let made = par::jobs((end - start).div_ceil(per), |j| {
            let mut sheared = vec![[0.0f32; 4]; w];
            let mut prefix = vec![[0.0f64; 4]; w + 1];
            let mut vals = Vec::new();
            let mut lines = Vec::new();
            for r in start + j * per..(start + (j + 1) * per).min(end) {
                let at = vals.len();
                if let Some((v, xa, xb)) = line(r, &mut sheared, &mut prefix, &mut vals) {
                    lines.push((v, xa, xb, at));
                }
            }
            (lines, vals)
        });
        // 4. Unshear: the line passes column x at height `base`; the two pixels whose centres
        //    lie within 1 of it get a share of 1 − distance.
        par::rows(&mut out.data, w, |y0, band| {
            let y1 = y0 + band.len() / w;
            for (lines, vals) in &made {
                for &(v, xa, xb, at) in lines {
                    // The columns where this line can touch the band.
                    let (from, to) = if slope == 0.0 {
                        (xa, xb)
                    } else {
                        let t1 = (y0 as f64 - 2.0 - v) / slope - 0.5;
                        let t2 = (y1 as f64 + 2.0 - v) / slope - 0.5;
                        (
                            (t1.min(t2).floor().max(0.0) as usize).max(xa),
                            ((t1.max(t2).ceil() + 1.0).max(0.0) as usize).min(xb),
                        )
                    };
                    for x in from..to {
                        let Some(val) = vals.get(at + x - xa) else {
                            break;
                        };
                        let base = v + slope * (x as f64 + 0.5);
                        let y_first = (base - 0.5).floor();
                        for k in 0..2 {
                            let y = y_first + k as f64;
                            let wgt = (1.0 - (y + 0.5 - base).abs()) as f32;
                            if y < y0 as f64 || y >= y1 as f64 || wgt <= 0.0 {
                                continue;
                            }
                            if let Some(o) = band.get_mut((y as usize - y0) * w + x) {
                                *o = [
                                    o[0] + val[0] * wgt,
                                    o[1] + val[1] * wgt,
                                    o[2] + val[2] * wgt,
                                    o[3] + val[3] * wgt,
                                ];
                            }
                        }
                    }
                }
            }
        });
    }
    out
}

/// What the parameters ask for: the motion and the range `t_lo ..= t_hi` of `t` the samples
/// cover.
///
/// *Trailing* puts the whole path on one side of the pixel: for Directional and Spin the
/// samples lie ahead of it along the motion (`t ≥ 0`), so content leaves its streak behind it,
/// opposite the Direction or anticlockwise for a clockwise Spin. For Zoom the samples lie
/// between the pixel and the centre (`t ≤ 0`), so every streak points away from the centre.
pub fn plan(p: &Params, w: usize, h: usize, scale: f64) -> (Motion, f64, f64) {
    let c = p.point("center", [w as f64, h as f64]);
    let c = if c[0].is_finite() && c[1].is_finite() {
        c
    } else {
        [w as f64 / 2.0, h as f64 / 2.0]
    };
    let trailing = p.e("smear") == 1;
    let (motion, span) = match p.e("type") {
        // Zoom Amount z: the path spans a scale factor of (1 − z), a log span of −ln(1 − z).
        1 => (
            Motion::Zoom(c),
            -(1.0 - (p.f("zoom") / 100.0).clamp(0.0, 0.95)).ln(),
        ),
        2 => (Motion::Spin(c), p.f("spin").to_radians()),
        _ => (
            Motion::Directional(direction(p.f("direction"))),
            p.f("length") * scale,
        ),
    };
    let (lo, hi) = match (trailing, motion) {
        (false, _) => (-span / 2.0, span / 2.0),
        (true, Motion::Zoom(_)) => (-span, 0.0),
        (true, _) => (0.0, span),
    };
    (motion, lo, hi)
}

/// The longest path (buffer pixels) any pixel of a `w × h` frame travels for `t` from `lo` to
/// `hi`: for Zoom and Spin, the one at the corner farthest from the centre.
pub fn path_length(motion: Motion, lo: f64, hi: f64, w: usize, h: usize) -> f64 {
    match motion {
        Motion::Directional(_) => hi - lo,
        Motion::Spin(c) => farthest_corner(c, w as f64, h as f64) * (hi - lo),
        Motion::Zoom(c) => farthest_corner(c, w as f64, h as f64) * (hi.exp() - lo.exp()),
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("mix") / 100.0) as f32;
    let (motion, lo, hi) = plan(p, w, h, frame.scale);
    let path_px = path_length(motion, lo, hi, w, h);
    // Under a twentieth of a pixel of motion is invisible.
    if amount <= 0.0
        || !(path_px.is_finite() && lo.is_finite() && hi.is_finite())
        || path_px < 0.05
        || w == 0
        || h == 0
    {
        return Ok(());
    }
    let passes = passes_for(path_px);
    let edge = if p.e("edges") == 1 {
        Edge::Repeat
    } else {
        Edge::Transparent
    };
    let src = Image::from_pixels(w, h, frame.pixels);
    let blurred = match motion {
        Motion::Directional(d) => directional_blur(&src, d, lo, hi, edge),
        _ if polar::points(motion, w, h) <= polar::MAX_POINTS_PER_PIXEL * (w * h) as f64 => {
            polar::blur(&src, motion, lo, hi, edge)
        }
        _ => speed_blur(&src, motion, lo, hi, passes, edge),
    };
    par::rows(frame.pixels, w, |y0, band| {
        for (o, b) in band.iter_mut().zip(&blurred.data[y0 * w..]) {
            *o = if amount >= 1.0 {
                *b
            } else {
                mix(*o, *b, amount)
            };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
