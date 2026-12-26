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
//! Pixels*, or tiled or mirrored); *Vertical Edges* chooses above and below on its own. The blur is done on premultiplied colour, so transparent areas don't darken the
//! streaks.
//!
//! *From - To* moves the picture from one place, size and turn to another while the shutter is
//! open. Directional streaks can be shifted, given their own length and shift per colour, and a
//! softer *Streak Shape*. *Highlight Streaks* streaks only what is brighter than *Streak
//! Threshold* and adds it over the blurred or the sharp picture.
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

use majestic_core::color::{light_alpha, mix};
use majestic_core::finish::FILTER;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, join, point, popup, slider,
};
use majestic_core::sample::{Edge, Padded, Wrap, extended};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    popup("type", "Blur Type", &["Directional", "Zoom", "Spin", "From - To"], 0),
    // Directional: layer pixels the picture moves while the shutter is open.
    slider("length", "Length", 40.0, 0.0, 4000.0, 0.0, 400.0, 1),
    angle("direction", "Direction", 90.0),
    // Zoom and Spin.
    point("center", "Center", [0.5, 0.5]),
    slider("zoom", "Zoom Amount", 20.0, 0.0, 95.0, 0.0, 80.0, 1),
    slider("spin", "Spin Angle", 10.0, 0.0, 360.0, 0.0, 90.0, 1),
    popup("smear", "Smear", &["Centered", "Trailing"], 0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 3),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // From - To: the picture moves from one place to the other while the shutter is open.
    slider("fromDist", "From Distance", 1.0, 0.01, 100.0, 0.1, 3.0, 3),
    angle("fromRotate", "From Rotate", 0.0),
    slider("fromX", "From Shift X", 0.0, -30000.0, 30000.0, -500.0, 500.0, 1),
    slider("fromY", "From Shift Y", 0.0, -30000.0, 30000.0, -500.0, 500.0, 1),
    slider("toDist", "To Distance", 0.8, 0.01, 100.0, 0.1, 3.0, 3),
    angle("toRotate", "To Rotate", 0.0),
    slider("toX", "To Shift X", 0.0, -30000.0, 30000.0, -500.0, 500.0, 1),
    slider("toY", "To Shift Y", 0.0, -30000.0, 30000.0, -500.0, 500.0, 1),
    slider("bias", "Exposure Bias %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("streaks", "Highlight Streaks %", 0.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("streakThreshold", "Streak Threshold %", 75.0, 0.0, 1000.0, 0.0, 100.0, 1),
    popup("streakMode", "Streak Blend", &["Add", "Screen"], 0),
    popup("streakOver", "Streaks Over", &["Blurred Picture", "Sharp Picture"], 0),
    // Directional only.
    slider("shift", "Shift", 0.0, -4000.0, 4000.0, -200.0, 200.0, 1),
    slider("redLength", "Red Length %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("greenLength", "Green Length %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blueLength", "Blue Length %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("redShift", "Red Shift", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("greenShift", "Green Shift", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    slider("blueShift", "Blue Shift", 0.0, -4000.0, 4000.0, -100.0, 100.0, 1),
    popup("shape", "Streak Shape", &["Box", "Triangle", "Gauss"], 0),
    popup("colour", "Output", &["Colour", "Black And White"], 0),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[popup("edgesY", "Vertical Edges", &["Same As Edges", "Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 0)];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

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
    /// A zoom and turn at once about a fixed point: centre, log scale and radians for `t` = 1.
    Spiral([f64; 2], f64, f64),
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
            Motion::Spiral(_, grow, turn) => {
                let s = (t * grow).exp();
                let (sin, cos) = ((s * (t * turn).sin()) as f32, (s * (t * turn).cos()) as f32);
                [cos, -sin, sin, cos, 0.0, 0.0]
            }
        }
    }

    fn center(self) -> [f64; 2] {
        match self {
            Motion::Directional(_) => [0.0, 0.0],
            Motion::Zoom(c) | Motion::Spin(c) | Motion::Spiral(c, ..) => c,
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
///
/// This makes row `y` of the result.
fn gather_line(img: &Padded, y: usize, row: &mut [[f32; 4]], c: [f64; 2], taps: &[Affine; TAPS], share: &[f32; TAPS]) {
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let dy = y as f32 + 0.5 - cy;
    // Sample point of tap k at column x: base[k] + step[k] · x.
    let dx0 = 0.5 - cx;
    let bx: [f32; TAPS] =
        std::array::from_fn(|k| cx + taps[k][0] * dx0 + taps[k][1] * dy + taps[k][4]);
    let by: [f32; TAPS] =
        std::array::from_fn(|k| cy + taps[k][2] * dx0 + taps[k][3] * dy + taps[k][5]);
    let sx: [f32; TAPS] = std::array::from_fn(|k| taps[k][0]);
    let sy: [f32; TAPS] = std::array::from_fn(|k| taps[k][2]);
    let last = row.len().saturating_sub(1) as f32;
    let inside = (0..TAPS).all(|k| {
        img.inside(bx[k], by[k]) && img.inside(bx[k] + sx[k] * last, by[k] + sy[k] * last)
    });
    if inside {
        gather_row::<true>(img, row, &bx, &by, &sx, &sy, share);
    } else {
        gather_row::<false>(img, row, &bx, &by, &sx, &sy, share);
    }
}

#[inline(always)]
fn gather_row<const INSIDE: bool>(
    img: &Padded,
    row: &mut [[f32; 4]],
    bx: &[f32; TAPS],
    by: &[f32; TAPS],
    sx: &[f32; TAPS],
    sy: &[f32; TAPS],
    g: &[f32; TAPS],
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
            a[0] * g[0] + b[0] * g[1] + c[0] * g[2] + d[0] * g[3],
            a[1] * g[0] + b[1] * g[1] + c[1] * g[2] + d[1] * g[3],
            a[2] * g[0] + b[2] * g[1] + c[2] * g[2] + d[2] * g[3],
            a[3] * g[0] + b[3] * g[1] + c[3] * g[2] + d[3] * g[3],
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
    biased_blur(img, motion, lo, hi, passes, edge, 0.0)
}

/// [`speed_blur`] with more light (`bias` over 0) or less at the end of the path: the exposure
/// changes `e^bias` times over it. An exponential splits over the passes as the path does.
pub fn biased_blur(img: &Image, motion: Motion, lo: f64, hi: f64, passes: usize, edge: Edge, bias: f64) -> Image {
    let (w, h) = (img.width, img.height);
    let passes = passes.clamp(1, MAX_PASSES);
    let n = (TAPS as f64).powi(passes as i32);
    let span = hi - lo;
    let delta = span / (n - 1.0);
    let lead = if span > 0.0 { lo / span } else { 0.0 };
    let c = motion.center();
    let mut cur = Padded::new(img, edge);
    let mut next = if passes > 1 { Padded::empty(w, h) } else { Padded::empty(0, 0) };
    let mut out = Image::new(0, 0);
    let mut step = delta;
    for j in 0..passes {
        let start = lead * 3.0 * step;
        let taps: [Affine; TAPS] = std::array::from_fn(|k| motion.affine(start + k as f64 * step));
        let light: [f64; TAPS] = std::array::from_fn(|k| (bias * k as f64 * step / span.max(1e-12)).exp());
        let all: f64 = light.iter().sum();
        let share = light.map(|v| (v / all) as f32);
        step *= TAPS as f64;
        if j + 1 < passes {
            next.fill(edge, |y, row| gather_line(&cur, y, row, c, &taps, &share));
            std::mem::swap(&mut cur, &mut next);
        } else {
            // (The spare picture goes first: one canvas less at once.)
            next = Padded::empty(0, 0);
            out = Image::new(w, h);
            par::rows(&mut out.data, w, |y0, band| {
                for (i, row) in band.chunks_exact_mut(w).enumerate() {
                    gather_line(&cur, y0 + i, row, c, &taps, &share);
                }
            });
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
        // At most the longer of its two ends' reach, times how much it turns and grows.
        Motion::Spiral(c, grow, turn) => {
            farthest_corner(c, w as f64, h as f64) * (lo * grow).exp().max((hi * grow).exp()) * (grow * grow + turn * turn).sqrt() * (hi - lo)
        }
    }
}

/// A turn, zoom and shift of the picture as complex numbers: `z ↦ a·z + b`, about the centre.
#[derive(Clone, Copy, Debug)]
struct Pose {
    a: [f64; 2],
    b: [f64; 2],
}

fn cmul(x: [f64; 2], y: [f64; 2]) -> [f64; 2] {
    [x[0] * y[0] - x[1] * y[1], x[0] * y[1] + x[1] * y[0]]
}

fn cdiv(x: [f64; 2], y: [f64; 2]) -> [f64; 2] {
    let n = y[0] * y[0] + y[1] * y[1];
    let q = cmul(x, [y[0], -y[1]]);
    [q[0] / n, q[1] / n]
}

impl Pose {
    fn read(p: &Params, which: [&str; 4], scale: f64) -> Pose {
        let s = 1.0 / p.f(which[0]).max(0.01);
        let (sin, cos) = p.f(which[1]).to_radians().sin_cos();
        Pose { a: [s * cos, s * sin], b: [p.f(which[2]) * scale, p.f(which[3]) * scale] }
    }

    fn is_none(self) -> bool {
        (self.a[0] - 1.0).abs() + self.a[1].abs() < 1e-9 && self.b[0].abs() + self.b[1].abs() < 1e-6
    }
}

/// The parameters for a copy of the frame at half size: points are in its pixels.
fn halved(p: &Params, w: usize, h: usize) -> Vec<f64> {
    let c = p.point("center", [w as f64, h as f64]);
    p.flat_with_point("center", [c[0] / 2.0, c[1] / 2.0])
}

/// *From - To*: the average of the picture on its way from one pose to the other.
///
/// The way is the spiral that zooms, turns and shifts evenly: with `R = to ∘ from⁻¹`, the
/// picture's place at time `t` is `Rᵗ ∘ from`. So the picture is first posed at *From*, on a
/// canvas that reaches as far as the path reads past the frame (at most half the frame more on
/// each side), and then averaged along `R⁻ᵗ`: `Rᵗ` turns and grows about one fixed point, so
/// the passes of [`speed_blur`] do it at any length. A shift together with whole turns and no zoom
/// has no such point: that one *orbits* (turns about the centre while it slides) and every pixel
/// adds up its own samples.
///
/// Long streaks in big frames are smooth, so they are made at half size; only what barely moves
/// (around the fixed point) is then redone at full size.
fn from_to(img: &Image, p: &Params, scale: f64, wrap: Axes, edge: Edge, depth: u32) -> Image {
    let (w, h) = (img.width, img.height);
    let c = p.point("center", [w as f64, h as f64]);
    let c = if c[0].is_finite() && c[1].is_finite() { c } else { [w as f64 / 2.0, h as f64 / 2.0] };
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let from = Pose::read(p, ["fromDist", "fromRotate", "fromX", "fromY"], scale);
    let to = Pose::read(p, ["toDist", "toRotate", "toX", "toY"], scale);
    // to ∘ from⁻¹; the turn is the set one, however many rounds.
    let a = cdiv(to.a, from.a);
    let ab = cmul(a, from.b);
    let b = [to.b[0] - ab[0], to.b[1] - ab[1]];
    let grow = (a[0] * a[0] + a[1] * a[1]).sqrt().ln();
    let turn = (p.f("toRotate") - p.f("fromRotate")).to_radians();
    let shift = (b[0] * b[0] + b[1] * b[1]).sqrt();
    let one = [1.0 - a[0], -a[1]];
    let apart = one[0].abs() + one[1].abs();
    // Reading the picture at the inverse of its movement. A fixed point a million pixels away
    // is a plain shift (and too far for f32 to turn about).
    let still = grow.abs() + turn.abs() < 1e-6 || (shift > 0.0 && apart * 1e6 < shift && turn.abs() < 1.0);
    // Whole turns with a shift: the fixed point is (nearly) at infinity.
    let orbit = !still && shift > 1e-3 && apart * 2e4 * scale < shift;
    let (motion, hi) = if still {
        let d = if shift > 0.0 { [-b[0] / shift, -b[1] / shift] } else { [1.0, 0.0] };
        (Motion::Directional(d), shift)
    } else {
        let fixed = if apart < 1e-9 { [0.0, 0.0] } else { cdiv(b, one) };
        (Motion::Spiral([c[0] + fixed[0], c[1] + fixed[1]], -grow, -turn), 1.0)
    };
    let share = (p.f("bias") / 100.0).clamp(0.01, 0.99);
    let bias = 2.0 * (share / (1.0 - share)).ln();

    let far = farthest_corner(c, w as f64, h as f64);
    let length = if orbit { far * turn.abs() + shift } else { path_length(motion, 0.0, hi, w, h) };
    // How the from-posed picture is read at a point `z` from the centre.
    let back = cdiv([1.0, 0.0], from.a);
    let read = |src: &Padded, zx: f64, zy: f64| {
        let q = cmul([zx - from.b[0], zy - from.b[1]], back);
        src.at(wrap.fold(0, (q[0] + c[0]) as f32, w as f32), wrap.fold(1, (q[1] + c[1]) as f32, h as f32))
    };
    // How far past the frame the path reads, from its corners.
    let (wf, hf) = (w as f64, h as f64);
    let (mut mx, mut my) = (0.0f64, 0.0f64);
    for k in 1..=8 {
        let m = motion.affine(hi * f64::from(k) / 8.0);
        let o = motion.center();
        for corner in [[0.0, 0.0], [wf, 0.0], [0.0, hf], [wf, hf]] {
            let (dx, dy) = (corner[0] - o[0], corner[1] - o[1]);
            let x = o[0] + f64::from(m[0]) * dx + f64::from(m[1]) * dy + f64::from(m[4]);
            let y = o[1] + f64::from(m[2]) * dx + f64::from(m[3]) * dy + f64::from(m[5]);
            mx = mx.max(-x).max(x - wf);
            my = my.max(-y).max(y - hf);
        }
    }
    let pad = |m: f64, n: usize| if m.is_finite() && m > 0.5 { (m.ceil() as usize + 1).min(n / 2) } else { 0 };
    let (mx, my) = if orbit { (0, 0) } else { (pad(mx, w), pad(my, h)) };
    let (bw, bh) = (w + 2 * mx, h + 2 * my);
    // A long streak, or a canvas much larger than the frame, would cost more than a plug-in is
    // given (instructions and memory): it is made at half size (a quarter for the longest).
    // (Mix With Source holds one more copy of the frame.)
    let tight = cfg!(target_arch = "wasm32") && p.f("mixSource") > 0.0 && w * h > 7_000_000;
    let large = orbit || tight || length > 400.0 * scale || bw.saturating_mul(bh) > w.saturating_mul(h) / 4 * 5;
    let halvings = if orbit || length > 1600.0 * scale { 2 } else { 1 };
    if depth < halvings && large && w.min(h) >= 64 {
        let small = from_to(&majestic_core::pyramid::down2(img), &p.with_flat(&halved(p, w, h)), scale * 0.5, wrap, edge, depth + 1);
        let mut out = majestic_core::pyramid::up2(&small, w, h);
        if let Motion::Spiral(o, g, t) = motion
            && !orbit
        {
            // Path length per pixel of distance from the fixed point.
            let speed = g.hypot(t) * g.exp().max(1.0);
            let taps: [(Affine, f32); 65] = std::array::from_fn(|k| {
                let u = k as f64 / 64.0;
                (motion.affine(u), (bias * u).exp() as f32)
            });
            let all: f32 = taps.iter().map(|t| t.1).sum();
            // Exact up to this much path, gone by twice it (less in small frames, where that
            // would be most of the picture).
            let exact = (w as f64 / 80.0).clamp(4.0, 16.0);
            let src = Padded::new(img, edge);
            par::rows(&mut out.data, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let (dx, dy) = ((i % w) as f64 + 0.5 - o[0], (y0 + i / w) as f64 + 0.5 - o[1]);
                    let len = (dx * dx + dy * dy).sqrt() * speed;
                    if len >= exact * 2.0 {
                        continue;
                    }
                    let mut sum = [0.0f32; 4];
                    for (m, wt) in &taps {
                        let zx = o[0] - c[0] + f64::from(m[0]) * dx + f64::from(m[1]) * dy;
                        let zy = o[1] - c[1] + f64::from(m[2]) * dx + f64::from(m[3]) * dy;
                        let v = read(&src, zx, zy);
                        for k in 0..4 {
                            sum[k] += v[k] * wt;
                        }
                    }
                    let soft = ((len - exact) / exact).clamp(0.0, 1.0) as f32;
                    *px = mix(sum.map(|v| v / all), *px, soft);
                }
            });
        }
        return out;
    }
    let src = Padded::new(img, edge);
    if orbit {
        const N: usize = 256;
        // Where the picture's point under the pixel was at each time: turned back, slid back.
        let taps: Vec<(f64, f64, f32)> = (0..=N)
            .map(|k| {
                let u = k as f64 / N as f64;
                let (sin, cos) = (-turn * u).sin_cos();
                (cos, sin, (bias * u).exp() as f32)
            })
            .collect();
        let mut out = Image::new(w, h);
        par::rows(&mut out.data, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (dx, dy) = ((i % w) as f64 + 0.5 - c[0], (y0 + i / w) as f64 + 0.5 - c[1]);
                let len = (dx * dx + dy * dy).sqrt() * turn.abs() + shift;
                // Samples about a pixel apart, as many as the table has at most.
                let n = if len.is_finite() { (len as usize).clamp(8, N) } else { N };
                let (mut sum, mut all) = ([0.0f32; 4], 0.0f32);
                for k in 0..=n {
                    let j = k * N / n;
                    let Some(&(cos, sin, wt)) = taps.get(j) else { break };
                    let u = j as f64 / N as f64;
                    let (sx, sy) = (dx - b[0] * u, dy - b[1] * u);
                    let v = read(&src, cos * sx - sin * sy, sin * sx + cos * sy);
                    for k in 0..4 {
                        sum[k] += v[k] * wt;
                    }
                    all += wt;
                }
                *px = sum.map(|v| v / all.max(1e-9));
            }
        });
        return out;
    }


    let posed = if from.is_none() && mx == 0 && my == 0 {
        img.clone()
    } else {
        let mut posed = Image::new(bw, bh);
        par::rows(&mut posed.data, bw, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                *o = read(&src, (i % bw) as f64 + 0.5 - mx as f64 - c[0], (y0 + i / bw) as f64 + 0.5 - my as f64 - c[1]);
            }
        });
        posed
    };
    // The motion's centre on the canvas.
    let motion = match motion {
        Motion::Spiral(o, g, t) => Motion::Spiral([o[0] + mx as f64, o[1] + my as f64], g, t),
        m => m,
    };
    let path = path_length(motion, 0.0, hi, bw, bh);
    let moved = if !(path.is_finite() && path >= 0.05) {
        posed
    } else {
        match motion {
            Motion::Directional(d) if bias.abs() < 1e-6 => directional_blur(&posed, d, 0.0, hi, edge),
            _ => biased_blur(&posed, motion, 0.0, hi, passes_for(path), edge, bias),
        }
    };
    if mx == 0 && my == 0 {
        return moved;
    }
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        for (j, row) in band.chunks_exact_mut(w).enumerate() {
            let at = (y0 + j + my) * bw + mx;
            if let Some(line) = moved.data.get(at..at + w) {
                row.copy_from_slice(line);
            }
        }
    });
    out
}

/// What *Edges* (across) and *Vertical Edges* (down) ask for, as options of *Edges*.
fn edge_modes(p: &Params) -> [usize; 2] {
    let across = p.e("edges");
    [across, match p.e("edgesY") {
        0 => across,
        v => v - 1,
    }]
}

/// The wrap of each axis. `split`: the two differ, so a repeated axis is clamped here.
#[derive(Clone, Copy)]
struct Axes {
    modes: [usize; 2],
    split: bool,
}

impl Axes {
    fn read(p: &Params) -> Axes {
        let modes = edge_modes(p);
        Axes { modes, split: modes[0] != modes[1] }
    }

    fn fold(self, axis: usize, v: f32, n: f32) -> f32 {
        match self.modes[axis] {
            1 if self.split => v.clamp(0.5, (n - 0.5).max(0.5)),
            2 => Wrap::Tile.fold(v, n),
            3 => Wrap::Reflect.fold(v, n),
            _ => v,
        }
    }
}

/// `pixels` grown by `m` on each side, each axis as its own mode says.
fn grown(pixels: &[[f32; 4]], w: usize, h: usize, m: [usize; 2], modes: [usize; 2]) -> Image {
    let (ew, eh) = (w + 2 * m[0], h + 2 * m[1]);
    let from = |i: usize, axis: usize, n: usize| -> Option<usize> {
        let (v, n) = (i as i64 - m[axis] as i64, n as i64);
        match modes[axis] {
            1 => Some(v.clamp(0, n - 1) as usize),
            2 => Some(v.rem_euclid(n) as usize),
            3 => {
                let u = v.rem_euclid(2 * n);
                Some(if u >= n { 2 * n - 1 - u } else { u } as usize)
            }
            _ => (0..n).contains(&v).then_some(v as usize),
        }
    };
    let mut out = Image::new(ew, eh);
    let xs: Vec<Option<usize>> = (0..ew).map(|x| from(x, 0, w)).collect();
    par::rows(&mut out.data, ew, |y0, band| {
        for (j, row) in band.chunks_exact_mut(ew).enumerate() {
            let Some(src) = from(y0 + j, 1, h).and_then(|y| pixels.get(y * w..y * w + w)) else { continue };
            for (o, x) in row.iter_mut().zip(&xs) {
                if let Some(v) = x.and_then(|x| src.get(x)) {
                    *o = *v;
                }
            }
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let modes = edge_modes(p);
    let split = modes[0] != modes[1];
    majestic_core::finish::filter(frame, p, time, |frame, p, _| {
        let wraps = |m: usize| m >= 2;
        if w == 0 || h == 0 || p.e("type") == 3 || (!split && !wraps(modes[0])) {
            if p.e("type") == 0
                && let Some(shrink) = too_big(p, w, h, [0, 0], frame.scale)
            {
                return smaller(frame, p, [0, 0], modes, shrink);
            }
            return draw(frame, p);
        }
        // Blur the picture with its wrapped surroundings, as far as the blur reaches.
        let (motion, lo, hi) = plan(p, w, h, frame.scale);
        // (The colours' own lengths and shifts are Directional's.)
        let shifted = ["shift", "redShift", "greenShift", "blueShift"].iter().map(|id| p.f(id).abs()).sum::<f64>() * frame.scale.abs();
        let longest = ["redLength", "greenLength", "blueLength"].iter().map(|id| p.f(id) / 100.0).fold(1.0, f64::max);
        let out = hi.abs().max(lo.abs());
        let reach = match motion {
            Motion::Zoom(_) => path_length(motion, 0.0, hi.max(0.0), w, h),
            Motion::Spin(_) => path_length(motion, 0.0, out, w, h),
            _ => out * longest + shifted,
        } + 2.0;
        // A straight streak reaches only its own way past each side.
        let share = match motion {
            Motion::Directional(d) => d.map(f64::abs),
            _ => [1.0; 2],
        };
        // Two different edges: both are laid into the margin (half a frame at most, for memory)
        // and past it is transparent. shortcut: longer streaks fade there.
        let margin = |n: usize, axis: usize| {
            let most = if split && modes[axis] == 0 { 0.0 } else if split { 0.5 } else { 4.0 };
            (reach * share[axis] + 2.0).min(n as f64 * most) as usize
        };
        let (mx, my) = (margin(w, 0), margin(h, 1));
        if let Some(shrink) = too_big(p, w, h, [mx, my], frame.scale) {
            return smaller(frame, p, [mx, my], modes, shrink);
        }
        let c = p.point("center", [w as f64, h as f64]);
        let flat = p.flat_with_point("center", [c[0] + mx as f64, c[1] + my as f64]);
        let flat = if split {
            let inner = p.with_flat(&flat);
            let flat = inner.flat_with("edges", 0.0);
            inner.with_flat(&flat).flat_with("edgesY", 0.0)
        } else {
            flat
        };
        let big = if split {
            grown(frame.pixels, w, h, [mx, my], modes)
        } else {
            extended(frame.pixels, w, h, mx, my, if modes[0] == 2 { Wrap::Tile } else { Wrap::Reflect })
        };
        if let Some(out) = made(big, &p.with_flat(&flat), frame.scale)? {
            lay(frame.pixels, w, &out, [mx, my], p);
        }
        Ok(())
    })
}

/// How many times to halve a `w × h` picture grown by `m` on each side so that a plug-in's
/// memory (1 GiB) and instructions are enough for it. The native program only does so where the
/// grown picture is many times the frame: a wide spin would need gigabytes, and take seconds.
fn too_big(p: &Params, w: usize, h: usize, m: [usize; 2], scale: f64) -> Option<u32> {
    let n = if cfg!(target_arch = "wasm32") { halvings(p, w, h, m, scale) } else { native_halvings(w, h, m) };
    (n > 0).then_some(n)
}

fn native_halvings(w: usize, h: usize, m: [usize; 2]) -> u32 {
    let area = (w + 2 * m[0]) as f64 * (h + 2 * m[1]) as f64;
    let frame = (w * h) as f64;
    let most = (frame * 8.0).min(36e6).max(frame);
    (0..4).find(|n| area / 4f64.powi(*n) <= most).unwrap_or(4) as u32
}

fn halvings(p: &Params, w: usize, h: usize, m: [usize; 2], scale: f64) -> u32 {
    let (frame, area) = ((w * h) as f64, (w + 2 * m[0]) as f64 * (h + 2 * m[1]) as f64);
    // How many pictures of the grown size there are at once at the most (measured), beside the
    // frame and Mix With Source's copy of it.
    let apart = p.e("type") == 0 && !Lines::read(p, scale).plain();
    let pictures = match (apart, p.f("streaks") > 0.0) {
        (false, _) => 5.7,
        (true, false) => 6.9,
        (true, true) => 7.5,
    };
    let held = if p.f("mixSource") > 0.0 { 2.0 } else { 1.0 };
    // An exposure bias goes by passes, which cost more; colour by colour three times as much.
    let most = match (p.f("bias") != 50.0, apart) {
        (false, _) => 3.0,
        (true, false) => 2.0,
        (true, true) => 1.2,
    };
    let fits = |n: i32| {
        let area = area / 4f64.powi(n);
        area <= frame * most && (area * pictures + frame * held) * 16.0 < 1.06e9
    };
    (0..4).find(|n| fits(*n)).unwrap_or(4) as u32
}

/// The blur with wrapped surroundings on a smaller copy of the frame. Where the picture hardly
/// moves (about the centre of a Zoom or Spin) nothing wraps: that part is made at full size.
fn smaller(frame: &mut Frame, p: &Params, m: [usize; 2], modes: [usize; 2], shrink: u32) -> Result<(), Error> {
    let (w, h, scale) = (frame.width, frame.height, frame.scale);
    let mut small = majestic_core::pyramid::down2(&Image::from_pixels(w, h, frame.pixels));
    for _ in 1..shrink {
        small = majestic_core::pyramid::down2(&small);
    }
    let k = f64::from(1u32 << shrink);
    let (sw, sh) = (small.width, small.height);
    let m = m.map(|v| (v as f64 / k).ceil() as usize);
    let c = p.point("center", [w as f64, h as f64]);
    let inner = p.with_flat(&p.flat_with_point("center", [c[0] / k + m[0] as f64, c[1] / k + m[1] as f64])).flat_with("edgesY", 0.0);
    // Both axes are laid into the margin; past it (never reached unless they differ) as before.
    let split = modes[0] != modes[1];
    let inner = p.with_flat(&inner).flat_with("edges", if split { 0.0 } else { modes[0] as f64 });
    let big = grown(&small.data, sw, sh, m, modes);
    let Some(out) = made(big, &p.with_flat(&inner), scale / k)? else { return Ok(()) };
    let cut = |x: usize, y: usize| out.data.get((y + m[1]) * out.width + x + m[0]).copied().unwrap_or_default();
    let small = Image { width: sw, height: sh, data: par::map(sw * sh, |i| cut(i % sw, i / sw)) };
    drop(out);
    let (motion, lo, hi) = plan(p, w, h, scale);
    let near = match motion {
        // Pixels of path per pixel of distance from the centre.
        Motion::Spin(o) => Some((o, hi - lo)),
        Motion::Zoom(o) => Some((o, hi.exp() - lo.exp())),
        _ => None,
    };
    // The full-size part: up to 16 px of path about the centre, and as far again as that reads.
    let mut corner = [0usize; 2];
    let mut sharp = None;
    if let Some((o, per)) = near {
        let reach = 16.0 / per.max(1e-6) + 20.0;
        let span = |k: usize, n: usize| ((o[k] - reach).clamp(0.0, n as f64) as usize, (o[k] + reach).ceil().clamp(0.0, n as f64) as usize);
        let ((x0, x1), (y0, y1)) = (span(0, w), span(1, h));
        if x1 > x0 && y1 > y0 {
            corner = [x0, y0];
            let (cw, ch) = (x1 - x0, y1 - y0);
            let part = Image { width: cw, height: ch, data: par::map(cw * ch, |i| frame.pixels[(y0 + i / cw) * w + x0 + i % cw]) };
            let flat = p.flat_with_point("center", [c[0] - x0 as f64, c[1] - y0 as f64]);
            let flat = p.with_flat(&flat).flat_with("edges", 1.0);
            let flat = p.with_flat(&flat).flat_with("edgesY", 0.0);
            sharp = made(part, &p.with_flat(&flat), scale)?;
        }
    }
    let amount = (p.f("mix") / 100.0) as f32;
    par::each(frame.pixels, |i, px| {
        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let mut v = majestic_core::sample::bilinear_edge(&small, x / k, y / k, Edge::Repeat);
        if let (Some((o, per)), Some(s)) = (near, &sharp) {
            let path = (x - o[0]).hypot(y - o[1]) * per;
            let at = [(i % w).wrapping_sub(corner[0]), (i / w).wrapping_sub(corner[1])];
            if path < 16.0 && at[0] < s.width && at[1] < s.height {
                v = mix(s.data[at[1] * s.width + at[0]], v, ((path - 8.0) / 8.0).clamp(0.0, 1.0) as f32);
            }
        }
        *px = if amount >= 1.0 { v } else { mix(*px, v, amount) };
    });
    Ok(())
}

/// The Directional controls beyond length and direction.
struct Lines {
    /// Length of red, green and blue relative to *Length*.
    length: [f64; 3],
    /// How far red, green and blue are moved along the direction (buffer pixels).
    shift: [f64; 3],
    /// Box passes: 1 Box, 2 Triangle, 3 Gauss.
    passes: usize,
}

impl Lines {
    fn read(p: &Params, scale: f64) -> Lines {
        let all = p.f("shift");
        let scale = if scale.is_finite() { scale } else { 1.0 };
        Lines {
            length: ["redLength", "greenLength", "blueLength"].map(|id| p.f(id) / 100.0),
            shift: ["redShift", "greenShift", "blueShift"].map(|id| (all + p.f(id)) * scale),
            passes: p.e("shape") + 1,
        }
    }

    fn plain(&self) -> bool {
        self.length == [1.0; 3] && self.shift == [0.0; 3] && self.passes == 1
    }
}

/// `src` blurred as the parameters say.
fn blurred(src: &Image, p: &Params, scale: f64, wrap: Axes, edge: Edge) -> Image {
    let (w, h) = (src.width, src.height);
    if p.e("type") == 3 {
        return from_to(src, p, scale, wrap, edge, 0);
    }
    let (motion, lo, hi) = plan(p, w, h, scale);
    let bias = (p.f("bias") / 100.0).clamp(0.01, 0.99);
    let bias = 2.0 * (bias / (1.0 - bias)).ln();
    let one = |lo: f64, hi: f64| {
        let path = path_length(motion, lo, hi, w, h);
        match motion {
            Motion::Directional(d) if hi - lo < 0.05 => {
                // No length: a shift at most.
                if lo.abs() < 1e-6 { src.clone() } else { directional_blur(src, d, lo, lo + 1e-3, edge) }
            }
            _ if !(path.is_finite() && path >= 0.05) => src.clone(),
            _ if bias.abs() > 1e-6 => biased_blur(src, motion, lo, hi, passes_for(path), edge, bias),
            Motion::Directional(d) => directional_blur(src, d, lo, hi, edge),
            _ if polar::points(motion, w, h) <= polar::MAX_POINTS_PER_PIXEL * (w * h) as f64 => {
                polar::blur(src, motion, lo, hi, edge)
            }
            _ => speed_blur(src, motion, lo, hi, passes_for(path), edge),
        }
    };
    let Motion::Directional(d) = motion else {
        return one(lo, hi);
    };
    let lines = Lines::read(p, scale);
    if lines.plain() {
        return one(lo, hi);
    }
    // One channel's streak: its own length about the same middle, then moved.
    let streak = |c: usize| {
        let (mid, half) = ((lo + hi) / 2.0 * lines.length[c], (hi - lo) / 2.0 * lines.length[c]);
        let mut out = one(mid - half - lines.shift[c], mid + half - lines.shift[c]);
        // Softer shapes: more passes about the pixel itself.
        for _ in 1..lines.passes {
            if half > 0.025 {
                out = directional_blur(&out, d, -half, half, edge);
            }
        }
        out
    };
    let mut out = streak(1);
    let same = |c: usize| lines.length[c] == lines.length[1] && lines.shift[c] == lines.shift[1];
    for c in [0, 2] {
        if !same(c) {
            let own = streak(c);
            par::each(&mut out.data, |i, o| {
                o[c] = own.data[i][c];
                o[3] = o[3].max(own.data[i][3]);
            });
        }
    }
    out
}

fn draw(frame: &mut Frame, p: &Params) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if let Some(out) = made(Image::from_pixels(w, h, frame.pixels), p, frame.scale)? {
        lay(frame.pixels, w, &out, [0, 0], p);
    }
    Ok(())
}

/// `out`, from `at` on, laid over `pixels` (`w` wide) by *Mix*.
fn lay(pixels: &mut [[f32; 4]], w: usize, out: &Image, at: [usize; 2], p: &Params) {
    let amount = (p.f("mix") / 100.0) as f32;
    par::rows(pixels, w, |y0, band| {
        for (j, row) in band.chunks_exact_mut(w).enumerate() {
            let from = (y0 + j + at[1]) * out.width + at[0];
            for (o, b) in row.iter_mut().zip(out.data.get(from..from + w).unwrap_or_default()) {
                *o = if amount >= 1.0 { *b } else { mix(*o, *b, amount) };
            }
        }
    });
}

/// `src` as the parameters make it (before *Mix*), or nothing where they leave it alone.
fn made(src: Image, p: &Params, scale: f64) -> Result<Option<Image>, Error> {
    let (w, h) = (src.width, src.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("mix") / 100.0) as f32;
    let (motion, lo, hi) = plan(p, w, h, scale);
    let moves = match motion {
        _ if p.e("type") == 3 => true,
        Motion::Directional(_) if !Lines::read(p, scale).plain() => true,
        // Under a twentieth of a pixel of motion is invisible.
        _ => path_length(motion, lo, hi, w, h) >= 0.05,
    };
    if amount.is_nan() || amount <= 0.0 || !(lo.is_finite() && hi.is_finite()) || !moves || w == 0 || h == 0 {
        return Ok(None);
    }
    let wrap = Axes::read(p);
    // (Tile and Reflect: beyond the wrapped surroundings, their edge again.)
    let edge = if wrap.split || wrap.modes[0] == 0 { Edge::Transparent } else { Edge::Repeat };
    let streaks = (p.f("streaks") / 100.0) as f32;
    let sharp = streaks > 0.0 && p.e("streakOver") == 1;
    // Only what is brighter than the threshold, taken before the picture itself is given up.
    // Its streaks are soft: in big frames the Zoom, Spin and From - To ones are made at half size.
    let half = (w * h > 1_000_000 && p.e("type") != 0) || (p.e("type") == 3 && w.min(h) >= 64)
        // Directional by passes (an exposure bias) or colour by colour: too much for a plug-in.
        || (cfg!(target_arch = "wasm32") && w.min(h) >= 64 && (p.f("bias") != 50.0 || !Lines::read(p, scale).plain()));
    let bright = (streaks > 0.0).then(|| {
        let threshold = (p.f("streakThreshold") / 100.0) as f32;
        let above = |px: [f32; 4]| {
            let c: [f32; 3] = std::array::from_fn(|k| (px[k] - threshold * px[3]).max(0.0));
            [c[0], c[1], c[2], light_alpha(c)]
        };
        if half {
            majestic_core::pyramid::down2_map(&src.data, w, h, above)
        } else {
            let mut full = src.clone();
            par::each(&mut full.data, |_, px| *px = above(*px));
            full
        }
    });
    let mut out = if sharp {
        src
    } else {
        let out = blurred(&src, p, scale, wrap, edge);
        drop(src);
        out
    };
    if let Some(bright) = bright {
        let lit = if half {
            let soft = blurred(&bright, &p.with_flat(&halved(p, w, h)), scale * 0.5, wrap, edge);
            drop(bright);
            majestic_core::pyramid::up2(&soft, w, h)
        } else {
            blurred(&bright, p, scale, wrap, edge)
        };
        let screen = p.e("streakMode") == 1;
        par::each(&mut out.data, |i, o| {
            let g = lit.data[i].map(|v| v * streaks);
            for k in 0..3 {
                o[k] += if screen { g[k].clamp(0.0, 1.0) * (1.0 - o[k]).max(0.0) } else { g[k].max(0.0) };
            }
            let a = g[3].clamp(0.0, 1.0);
            o[3] = (o[3] + a - o[3] * a).clamp(0.0, 1.0);
        });
    }
    if p.e("colour") == 1 {
        par::each(&mut out.data, |_, px| {
            let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            *px = [l, l, l, px[3]];
        });
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests;
