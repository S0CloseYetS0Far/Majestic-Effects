//! # M_PatternMaker
//!
//! A procedural texture generator: clouds, turbulence, ridges, marble, wood, cells and cracks,
//! built from fractal gradient noise and cellular (Worley) noise, coloured between two colours
//! and laid over the layer with the shared generator composite modes
//! ([`majestic_core::fill`]). All of it can evolve over time.
//!
//! ## How it works
//!
//! Coordinates are measured from *Center* in units of *Size* (one noise cell = Size pixels),
//! so moving Center pans the texture and Size zooms it.
//!
//! 1. **Octaves.** Every pattern is a sum of *Detail* octaves: octave `o` is the base noise at
//!    `2^o` times the frequency with amplitude `Roughness^o` (a fractional Detail fades the
//!    last octave in, so it animates smoothly). Each octave is offset so their lattices don't
//!    line up. Octaves whose cells would be smaller than about 2 pixels are faded out, because
//!    they could only alias (shimmer) instead of adding visible detail.
//! 2. **Gradient-noise patterns** (Perlin's improved noise `n`, [`majestic_core::noise`],
//!    evaluated a row at a time):
//!    * **Clouds**: the fractal sum `Σ aₒ·nₒ`, divided by `√(Σ aₒ²)` and by the noise's measured
//!      spread so it has spread 1 whatever the Detail and Roughness ("fractal Brownian
//!      motion").
//!    * **Turbulence**: `Σ aₒ·|nₒ|` (Perlin's turbulence): the folds at `n = 0` make billowy,
//!      fiery shapes.
//!    * **Ridges**: `Σ aₒ·(1 − |nₒ|/m)²`, the "ridged multifractal" idea: the folds become sharp
//!      bright crests, like mountain ranges or veins of light.
//!    * **Marble**: `½ + ½·sin(2π·(Bands·x + 0.3·Distortion·c))`, Perlin's classic marble:
//!      stripes across x, bent by the clouds value `c` (spread 1).
//!    * **Wood**: rings around Center, `f = fract(Bands·r + Distortion·c)` with `r` the distance
//!      in Size units, shaped as a lopsided triangle wave (darkening slowly over 90 % of each
//!      ring, brightening over the last 10 %), like wood's light early and dark late growth.
//! 3. **Cellular patterns** (Worley noise): the plane is cut into unit cells, each holding one
//!    seeded random feature point; `F1` and `F2` are the distances from a pixel to the nearest
//!    and second-nearest point, found by checking the 3 × 3 cells around it. The feature points
//!    of a row's cells are worked out once per row and reused by every pixel on it.
//!    * **Cells**: `F1`: dark at the points, rising towards the cell walls (stone, scales).
//!    * **Cracks**: `F2 − F1`, which is 0 exactly on the walls between cells: dark cracks
//!      through bright cells (dried mud, crackle glaze).
//!
//!    With *Evolution*, each point circles around its home position, so the cells shift and
//!    reshape smoothly. Cell walls are sharp detail already, so the cellular octaves fall off
//!    with Roughness² instead of Roughness, keeping the main cells readable.
//! 4. **Tone.** The value `v` (about 0–1) is adjusted with `(v − ½)·Contrast + ½ + Brightness`,
//!    optionally inverted, clamped to 0–1 and used to interpolate (premultiplied) from *Low
//!    Color* to *High Color*.
//! 5. **Composite.** Replace, Fill Layer Shape, Multiply, Screen or Overlay, with *Opacity*.
//!
//! *Bubbles* is a fourth cellular look: a round dome around every point. *Relative Y
//! Frequency*, *Rotate*, *Shift Speed* and *Point Scatter* (how far the points stray from a regular
//! grid) shape the pattern, *Fold Above* turns bright tones back down, and a middle colour,
//! saturation and hue colour it.
//!
//! *Evolution* (an angle: one turn = one noise cell along the third dimension) plus
//! *Evolution Speed* × time moves through the noise, so the texture changes shape smoothly
//! and loops back only after very long times.
//!
//! ## Bounds
//!
//! The texture fills the layer's buffer: put it on a solid for a full-frame texture, or use
//! *Fill Layer Shape* on text.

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

use majestic_core::fast;
use majestic_core::fill::{Composite, MODES, combine, composite};
use majestic_core::finish::hue_sat;
use majestic_core::noise::{Gradient, hash2, unit};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup,
    slider,
};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PATTERNS: &[&str] = &[
    "Clouds",
    "Turbulence",
    "Ridges",
    "Marble",
    "Wood",
    "Cells",
    "Cracks",
    "Bubbles",
];

pub const PARAMS: &[ParamDef] = &[
    popup("pattern", "Pattern", PATTERNS, 0),
    // Layer pixels per noise cell.
    slider("size", "Size", 200.0, 1.0, 10_000.0, 5.0, 1000.0, 1),
    slider("detail", "Detail", 5.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("roughness", "Roughness", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Marble stripes / wood rings per Size.
    slider("bands", "Bands", 3.0, 0.0, 100.0, 0.0, 20.0, 2),
    slider(
        "distortion",
        "Distortion",
        100.0,
        0.0,
        1000.0,
        0.0,
        300.0,
        1,
    ),
    slider("contrast", "Contrast", 100.0, 0.0, 1000.0, 0.0, 400.0, 1),
    slider(
        "brightness",
        "Brightness",
        0.0,
        -100.0,
        100.0,
        -100.0,
        100.0,
        1,
    ),
    checkbox("invert", "Invert", false),
    point("center", "Center", [0.5, 0.5]),
    angle("evolution", "Evolution", 0.0),
    // Turns per second.
    slider("speed", "Evolution Speed", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("seed", "Seed", 1.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    color("lowColor", "Low Color", [0.0, 0.0, 0.0, 1.0]),
    color("highColor", "High Color", [1.0, 1.0, 1.0, 1.0]),
    popup("composite", "Composite", MODES, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("freqY", "Relative Y Frequency", 1.0, 0.01, 100.0, 0.1, 10.0, 2),
    angle("rotate", "Rotate", 0.0),
    // Noise cells per second.
    slider("shiftX", "Shift Speed X", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("shiftY", "Shift Speed Y", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("pointScatter", "Point Scatter %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("fold", "Fold Above %", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    checkbox("useMiddle", "Use Middle Color", false),
    color("middleColor", "Middle Color", [0.5, 0.25, 0.1, 1.0]),
    slider("saturation", "Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("hue", "Hue Shift", 0.0),
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    popup("profile", "Bubble Profile", &["Round", "Puffy", "Bumpy"], 0),
    slider("octaveScale", "Octave Scale", 2.0, 1.1, 8.0, 1.2, 4.0, 2),
    checkbox("useMiddle2", "Use Middle Color 2", false),
    color("middleColor2", "Middle Color 2", [0.5, 0.5, 0.5, 1.0]),
    checkbox("useMiddle3", "Use Middle Color 3", false),
    color("middleColor3", "Middle Color 3", [0.8, 0.8, 0.8, 1.0]),
    // Added in 1.24.
    slider("cellSize", "Random Cell Size %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.patternmaker",
    name: "M_PatternMaker",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Procedural textures: clouds, turbulence, ridges, marble, wood, cells and cracks from fractal and cellular noise, two-colour toned, evolving over time.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Clouds,
    Turbulence,
    Ridges,
    Marble,
    Wood,
    Cells,
    Cracks,
    Bubbles,
}

impl Pattern {
    pub fn from_index(i: usize) -> Pattern {
        match i {
            1 => Pattern::Turbulence,
            2 => Pattern::Ridges,
            3 => Pattern::Marble,
            4 => Pattern::Wood,
            5 => Pattern::Cells,
            6 => Pattern::Cracks,
            7 => Pattern::Bubbles,
            _ => Pattern::Clouds,
        }
    }

    fn cellular(self) -> bool {
        matches!(self, Pattern::Cells | Pattern::Cracks | Pattern::Bubbles)
    }
}

/// Octaves with cells smaller than this many buffer pixels are faded out (fully gone at half
/// of it).
pub const MIN_CELL: f64 = 2.5;
/// Ridge sharpness: `|n|` at which a ridge octave reaches 0, in noise spreads.
const RIDGE_REACH: f32 = 2.5;
/// How far a feature point circles around its home with Evolution, in cells.
const ORBIT: f32 = 0.2;

/// One octave: frequency (per buffer pixel), weight, lattice shift.
#[derive(Clone, Copy, Debug)]
pub struct Octave {
    pub freq: f64,
    pub weight: f32,
    pub shift: f64,
}

/// The octaves for `detail` octaves of cell size `cell` buffer pixels, and the normalisers
/// `(√Σa², Σa)` of the full (unfaded) weights: dividing by those keeps the texture's contrast
/// the same when octaves fade out at small sizes, so zooming out doesn't change the look.
pub fn octaves(detail: f64, roughness: f64, cell: f64) -> (Vec<Octave>, f32, f32) {
    octaves_min(detail, roughness, cell, 0.0)
}

/// [`octaves`], also fading out octaves whose amplitude is under `min_share`…`2·min_share` of
/// the sum of all amplitudes: too faint to see, but as costly as any other.
pub fn octaves_min(
    detail: f64,
    roughness: f64,
    cell: f64,
    min_share: f64,
) -> (Vec<Octave>, f32, f32) {
    let detail = if detail.is_finite() {
        detail.clamp(1.0, 8.0)
    } else {
        1.0
    };
    let full = detail.ceil() as usize;
    let (mut out, mut sq, mut sum, mut amp) = (Vec::new(), 0.0f64, 0.0f64, 1.0f64);
    for o in 0..full {
        let part = if o + 1 == full {
            detail - o as f64
        } else {
            1.0
        };
        let a = amp * part;
        sq += a * a;
        sum += a;
        let c = cell / (1u64 << o) as f64;
        // 1 at MIN_CELL and above, 0 at half of it.
        let fade = ((c - MIN_CELL / 2.0) / (MIN_CELL / 2.0)).clamp(0.0, 1.0);
        out.push(Octave {
            freq: 1.0 / c,
            weight: (a * fade) as f32,
            shift: o as f64 * 17.31 + 3.7,
        });
        amp *= roughness;
    }
    if min_share > 0.0 {
        for (o, oct) in out.iter_mut().enumerate() {
            let a = roughness.powi(o as i32) / sum;
            oct.weight *= ((a - min_share) / min_share).clamp(0.0, 1.0) as f32;
        }
    }
    out.retain(|o| o.weight > 0.0);
    (out, sq.sqrt().max(1e-9) as f32, sum.max(1e-9) as f32)
}

/// F1 and F2 (nearest and second-nearest feature point distances, in cells) along a row of
/// cellular noise: `out[i]` for noise-space point `(x0 + i·step, y)`. Without `need_f2`, F2
/// may be too large (candidates are dropped as soon as they can't beat F1).
// One argument per input keeps the call sites readable; a struct would only rename them.
#[allow(clippy::too_many_arguments)]
pub fn worley_row(
    x0: f64,
    step: f64,
    y: f64,
    seed: u32,
    phase: f32,
    need_f2: bool,
    cache: &mut Vec<[f32; 2]>,
    out: &mut [[f32; 2]],
) {
    worley_row_vary(x0, step, y, seed, phase, 1.0, need_f2, cache, out);
}

/// [`worley_row`] with the points `vary` (0–1) of the way from a regular grid to their places.
#[allow(clippy::too_many_arguments)]
pub fn worley_row_vary(
    x0: f64,
    step: f64,
    y: f64,
    seed: u32,
    phase: f32,
    vary: f32,
    need_f2: bool,
    cache: &mut Vec<[f32; 2]>,
    out: &mut [[f32; 2]],
) {
    if !(x0.is_finite() && step.is_finite() && y.is_finite()) || out.is_empty() {
        out.fill([1.0, 1.0]);
        return;
    }
    // Keep coordinates small; the cell hash repeats every 4096 cells, so this is seamless.
    let wrap = |v: f64| v - (v / 4096.0).floor() * 4096.0;
    let (x0, y) = (wrap(x0), wrap(y));
    let fy = y.floor();
    let j0 = fy as i64;
    let ty = (y - fy) as f32;
    let i_first = x0.floor() as i64 - 1;
    let i_last = (x0 + step * (out.len() - 1) as f64).floor() as i64 + 1;
    let n = (i_last - i_first + 1).max(0) as usize;
    // Feature points of the three cell rows j0 − 1 … j0 + 1, column by column (point
    // `3k + dj + 1` is column `i_first + k`, row `j0 + dj`), as (x relative to `i_first`,
    // squared y distance from this row): y is the same for the whole row, so a pixel's distance
    // to a point is one subtraction, one multiply and one add.
    cache.clear();
    cache.reserve(3 * n);
    for k in 0..n {
        for dj in -1i64..=1 {
            // Cell indices modulo 4096, matching the coordinate wrap above: seamless.
            let (i, j) = (
                ((i_first + k as i64) & 4095) as u32,
                ((j0 + dj) & 4095) as u32,
            );
            let h = hash2(i, j, seed);
            let (mut px, mut py) = (unit(h), unit(hash2(h, 0x632b_e5ab, seed)));
            if vary != 1.0 {
                px = 0.5 + (px - 0.5) * vary;
                py = 0.5 + (py - 0.5) * vary;
            }
            let a = phase + unit(hash2(h, 0x4f1b_bcdc, seed));
            px += ORBIT * fast::sin_turns(a + 0.25);
            py += ORBIT * fast::sin_turns(a);
            let dy = dj as f32 + py - ty;
            cache.push([k as f32 + px, dy * dy]);
        }
    }
    let start = (x0 - i_first as f64) as f32;
    let step = step as f32;
    let last = start + step * (out.len() - 1) as f32;
    // Pixels are handled in runs that lie in one cell column `k`, where the candidates are
    // the same 9 points (columns k − 1 … k + 1). Per run, a candidate whose nearest possible
    // distance over the run, `dy² + (distance from its x to the run's x range)²`, is beyond
    // the best candidate's farthest distance (the second best for F2) can never win there,
    // and is dropped. That usually leaves 3–5 of the 9 for the per-pixel loop.
    let mut cand = [[0.0f32; 2]; 9];
    let mut i = 0usize;
    while i < out.len() {
        let xa = start + step * i as f32;
        let k = xa as usize;
        let kf = k as f32;
        let xb = fast::min(kf + 1.0, last);
        let Some(all) = cache.get(3 * k.saturating_sub(1)..(3 * (k + 2)).min(cache.len())) else {
            if let Some(rest) = out.get_mut(i..) {
                rest.fill([1.0, 1.0]);
            }
            return;
        };
        // The farthest distance of each candidate over the run, and the bound from the best
        // one (or two).
        let (mut b1, mut b2) = (f32::MAX, f32::MAX);
        for c in all {
            let far = fast::max((xa - c[0]).abs(), (xb - c[0]).abs());
            let d = far * far + c[1];
            if d < b1 {
                b2 = b1;
                b1 = d;
            } else if d < b2 {
                b2 = d;
            }
        }
        let bound = if need_f2 { b2 } else { b1 };
        let mut n_cand = 0;
        for c in all {
            let near = fast::max(fast::max(xa - c[0], c[0] - xb), 0.0);
            if near * near + c[1] <= bound
                && let Some(slot) = cand.get_mut(n_cand)
            {
                *slot = *c;
                n_cand += 1;
            }
        }
        let cands = cand.get(..n_cand).unwrap_or(&[]);
        // The run: pixels until x reaches the next column.
        while i < out.len() {
            let px = start + step * i as f32;
            if px as usize != k {
                break;
            }
            let (mut f1, mut f2) = (f32::MAX, f32::MAX);
            for c in cands {
                let dx = c[0] - px;
                let d = dx * dx + c[1];
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                } else if d < f2 {
                    f2 = d;
                }
            }
            if let Some(o) = out.get_mut(i) {
                *o = [f1.sqrt(), f2.sqrt()];
            }
            i += 1;
        }
    }
}

/// [`worley_row_vary`] with cells of different sizes: each point's distances are stretched by
/// its own factor, up to 2^±`size`. A plain 5 × 5 search, as big cells reach past their
/// neighbours.
#[allow(clippy::too_many_arguments)]
fn sized_row(x0: f64, step: f64, y: f64, seed: u32, phase: f32, vary: f32, size: f32, cache: &mut Vec<[f32; 3]>, out: &mut [[f32; 2]]) {
    if !(x0.is_finite() && step.is_finite() && y.is_finite()) || out.is_empty() {
        out.fill([1.0, 1.0]);
        return;
    }
    let wrap = |v: f64| v - (v / 4096.0).floor() * 4096.0;
    let (x0, y) = (wrap(x0), wrap(y));
    let j0 = y.floor() as i64;
    let ty = (y - y.floor()) as f32;
    let i_first = x0.floor() as i64 - 2;
    let i_last = (x0 + step * (out.len() - 1) as f64).floor() as i64 + 2;
    let n = (i_last - i_first + 1).max(0) as usize;
    cache.clear();
    cache.reserve(5 * n);
    for k in 0..n {
        for dj in -2i64..=2 {
            let (i, j) = (((i_first + k as i64) & 4095) as u32, ((j0 + dj) & 4095) as u32);
            let h = hash2(i, j, seed);
            let (mut px, mut py) = (unit(h), unit(hash2(h, 0x632b_e5ab, seed)));
            px = 0.5 + (px - 0.5) * vary;
            py = 0.5 + (py - 0.5) * vary;
            let a = phase + unit(hash2(h, 0x4f1b_bcdc, seed));
            px += ORBIT * fast::sin_turns(a + 0.25);
            py += ORBIT * fast::sin_turns(a);
            let dy = dj as f32 + py - ty;
            let m = (size * (2.0 * unit(hash2(h, 0x1d87_2b41, seed)) - 1.0)).exp2();
            cache.push([k as f32 + px, dy * dy, m * m]);
        }
    }
    let start = (x0 - i_first as f64) as f32;
    for (i, o) in out.iter_mut().enumerate() {
        let px = start + step as f32 * i as f32;
        let k = (px as usize).saturating_sub(2);
        let near = cache.get(5 * k..(5 * (k + 5)).min(cache.len())).unwrap_or(&[]);
        let (mut f1, mut f2) = (f32::MAX, f32::MAX);
        for c in near {
            let dx = c[0] - px;
            let d = (dx * dx + c[1]) * c[2];
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
        *o = [f1.sqrt(), f2.sqrt()];
    }
}

/// Mapping of each pattern's raw value to about 0–1 (measured: see the tests).
const TURB_SCALE: f32 = 0.67;
const RIDGE_LO: f32 = 0.22;
const RIDGE_SCALE: f32 = 1.43;
const CELLS_SCALE: f32 = 1.53;
const CELLS_LO: f32 = 0.187;
const CRACKS_SCALE: f32 = 1.46;
const CRACKS_LO: f32 = 0.019;

/// This frame's texture generator.
pub struct Texture {
    pattern: Pattern,
    noise: Gradient,
    seed: u32,
    octaves: Vec<Octave>,
    norm_sq: f32,
    norm_sum: f32,
    center: [f64; 2],
    /// Noise-space z (gradient patterns) or orbit phase in turns (cells).
    z: f64,
    /// Bands per buffer pixel, and Distortion.
    bands: f32,
    distortion: f32,
    freq_y: f64,
    /// How far the pattern has shifted (buffer pixels).
    shift: [f64; 2],
    vary: f32,
    profile: usize,
    /// Random Cell Size, as a power of two.
    size: f32,
}

/// Scratch buffers for one row.
#[derive(Default)]
pub struct Scratch {
    noise: Vec<f32>,
    cells: Vec<[f32; 2]>,
    cache: Vec<[f32; 2]>,
    sized: Vec<[f32; 3]>,
    a: Vec<f32>,
}

impl Texture {
    pub fn new(p: &Params, w: usize, h: usize, scale: f64, time: f64) -> Texture {
        let cell = (p.f("size") * scale).max(1e-3);
        let pattern = Pattern::from_index(p.e("pattern"));
        // Cell walls are already sharp detail: finer cellular octaves fall off twice as fast
        // (Roughness²), so the main cells stay readable.
        let rough = p.f("roughness") / 100.0;
        let rough = if pattern.cellular() {
            rough * rough
        } else {
            rough
        };
        // Cellular octaves under 1–2 % of the total are faded out: they cost a full Worley
        // search each but are invisible.
        let min_share = if pattern.cellular() { 0.01 } else { 0.0 };
        let lacunarity = p.f("octaveScale");
        let lacunarity = if lacunarity.is_finite() { lacunarity.clamp(1.1, 8.0) } else { 2.0 };
        let (mut octaves, norm_sq, norm_sum) = octaves_min(p.f("detail"), rough, cell, min_share);
        if lacunarity != 2.0 {
            // Octave `o` at `scale^o` times the frequency; the ones too fine to show fade out.
            for o in &mut octaves {
                let k = ((o.shift - 3.7) / 17.31).round();
                let c = cell / lacunarity.powf(k);
                o.freq = 1.0 / c;
                o.weight *= ((c - MIN_CELL / 2.0) / (MIN_CELL / 2.0)).clamp(0.0, 1.0) as f32;
            }
            // Faded-out octaves would still be worked out, at any cost.
            octaves.retain(|o| o.weight > 0.0);
        }
        let z = p.f("evolution") / 360.0 + p.f("speed") * time;
        let c = p.point("center", [w as f64, h as f64]);
        let seed = p.f("seed") as u32;
        let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
        let shift = ["shiftX", "shiftY"].map(|id| {
            let v = fin(p.f(id), 0.0).clamp(-100.0, 100.0) * fin(time, 0.0) * cell;
            if v.is_finite() { v } else { 0.0 }
        });
        Texture {
            freq_y: fin(p.f("freqY"), 1.0).clamp(0.01, 100.0),
            shift,
            vary: (fin(p.f("pointScatter"), 100.0).clamp(0.0, 100.0) / 100.0) as f32,
            profile: p.e("profile"),
            size: (fin(p.f("cellSize"), 0.0).clamp(0.0, 100.0) / 125.0) as f32,
            pattern,
            noise: Gradient::new(seed),
            seed,
            octaves,
            norm_sq,
            norm_sum,
            center: if c[0].is_finite() && c[1].is_finite() {
                c
            } else {
                [w as f64 / 2.0, h as f64 / 2.0]
            },
            z: if z.is_finite() { z } else { 0.0 },
            bands: (p.f("bands") / cell) as f32,
            distortion: (p.f("distortion") / 100.0) as f32,
        }
    }

    /// The raw pattern value (about 0–1) of row `y` (buffer pixels), into `out`.
    pub fn row(&self, y: usize, out: &mut [f32], s: &mut Scratch) {
        self.span(0, y, out, s);
    }

    /// [`Texture::row`] starting at buffer column `from`.
    fn span(&self, from: usize, y: usize, out: &mut [f32], s: &mut Scratch) {
        let w = out.len();
        let dy = (y as f64 + 0.5 - self.center[1] - self.shift[1]) * self.freq_y;
        let x_first = from as f64 + 0.5 - self.center[0] - self.shift[0];
        s.a.clear();
        s.a.resize(w, 0.0);
        if self.pattern.cellular() {
            s.cells.resize(w, [0.0; 2]);
            // Orbit phase: the noise-space z in turns.
            let phase = (self.z - self.z.floor()) as f32;
            for (o, oct) in self.octaves.iter().enumerate() {
                let seed = self.seed.wrapping_add((o as u32).wrapping_mul(0x9e37_79b9));
                let (x, y) = (x_first * oct.freq + oct.shift, dy * oct.freq - oct.shift);
                if self.size > 0.0 {
                    sized_row(x, oct.freq, y, seed, phase, self.vary, self.size, &mut s.sized, &mut s.cells);
                } else {
                    let need_f2 = self.pattern == Pattern::Cracks;
                    worley_row_vary(x, oct.freq, y, seed, phase, self.vary, need_f2, &mut s.cache, &mut s.cells);
                }
                if self.pattern == Pattern::Bubbles {
                    // A round dome around every point.
                    for (a, f) in s.a.iter_mut().zip(&s.cells) {
                        // 1 at the point, 0 at the bubble's rim.
                        let dome = fast::max(1.0 - f[0] * f[0] * 1.8, 0.0);
                        *a += oct.weight
                            * match self.profile {
                                1 => dome.sqrt().sqrt(),
                                2 => dome * dome,
                                _ => dome.sqrt(),
                            };
                    }
                    continue;
                }
                for (a, f) in s.a.iter_mut().zip(&s.cells) {
                    *a += oct.weight
                        * if self.pattern == Pattern::Cells {
                            f[0]
                        } else {
                            f[1] - f[0]
                        };
                }
            }
            let (scale, lo) = match self.pattern {
                Pattern::Cells => (CELLS_SCALE, CELLS_LO),
                Pattern::Bubbles => (1.0, 0.0),
                _ => (CRACKS_SCALE, CRACKS_LO),
            };
            let k = scale / self.norm_sum;
            for (o, a) in out.iter_mut().zip(&s.a) {
                *o = a * k - lo;
            }
            return;
        }
        s.noise.resize(w, 0.0);
        let inv_std = 1.0 / Gradient::STD;
        for (o, oct) in self.octaves.iter().enumerate() {
            let z = self.z + o as f64 * 5.3;
            self.noise.row(
                x_first * oct.freq + oct.shift,
                oct.freq,
                dy * oct.freq - oct.shift,
                z,
                &mut s.noise,
            );
            let wt = oct.weight;
            match self.pattern {
                Pattern::Turbulence => {
                    s.a.iter_mut()
                        .zip(&s.noise)
                        .for_each(|(a, n)| *a += wt * n.abs())
                }
                Pattern::Ridges => s.a.iter_mut().zip(&s.noise).for_each(|(a, n)| {
                    let r = fast::max(1.0 - n.abs() * (inv_std / RIDGE_REACH), 0.0);
                    *a += wt * r * r;
                }),
                _ => s.a.iter_mut().zip(&s.noise).for_each(|(a, n)| *a += wt * n),
            }
        }
        match self.pattern {
            Pattern::Turbulence => {
                let k = TURB_SCALE * inv_std / self.norm_sum;
                out.iter_mut().zip(&s.a).for_each(|(o, a)| *o = a * k);
            }
            Pattern::Ridges => {
                let k = RIDGE_SCALE / self.norm_sum;
                out.iter_mut()
                    .zip(&s.a)
                    .for_each(|(o, a)| *o = a * k - RIDGE_LO);
            }
            Pattern::Clouds => {
                // Spread 1, then ±2 spreads onto 0–1.
                let k = inv_std / self.norm_sq * 0.25;
                out.iter_mut().zip(&s.a).for_each(|(o, a)| *o = 0.5 + a * k);
            }
            Pattern::Marble => {
                let k = inv_std / self.norm_sq * self.distortion * 0.3;
                for (x, (o, a)) in out.iter_mut().zip(&s.a).enumerate() {
                    let px = (x as f64 + x_first) as f32;
                    *o = 0.5 + 0.5 * fast::sin_turns(self.bands * px + a * k);
                }
            }
            Pattern::Wood => {
                let k = inv_std / self.norm_sq * self.distortion * 0.25;
                let dy = dy as f32;
                for (x, (o, a)) in out.iter_mut().zip(&s.a).enumerate() {
                    let px = (x as f64 + x_first) as f32;
                    let ring = self.bands * (px * px + dy * dy).sqrt() + a * k;
                    let f = ring - ring.floor();
                    // Each ring darkens slowly across its width, then brightens again quickly
                    // over the last tenth (a continuous, lopsided triangle wave), like wood's
                    // light early growth and dark late growth.
                    *o = if f < 0.9 {
                        1.0 - f
                    } else {
                        0.1 + (f - 0.9) * 9.0
                    };
                }
            }
            Pattern::Cells | Pattern::Cracks | Pattern::Bubbles => {}
        }
    }
}

/// The columns of the turned box's row at pattern height `y` that lie within 2 pixels of the
/// turned frame (`corners`: top left, top right, bottom left, bottom right; `min`: the box's
/// top left).
fn covered(corners: &[[f64; 2]; 4], min: [f64; 2], y: f64) -> Option<(usize, usize)> {
    let [a, b, c, d] = *corners;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (p, q) in [(a, b), (b, d), (d, c), (c, a)] {
        // The part of this edge between y − 2 and y + 2.
        let dy = q[1] - p[1];
        let (t0, t1) = if dy.abs() < 1e-9 {
            if (p[1] - y).abs() > 2.0 {
                continue;
            }
            (0.0, 1.0)
        } else {
            let (s, t) = ((y - 2.0 - p[1]) / dy, (y + 2.0 - p[1]) / dy);
            (s.min(t).max(0.0), s.max(t).min(1.0))
        };
        if t0 > t1 {
            continue;
        }
        for t in [t0, t1] {
            let x = p[0] + (q[0] - p[0]) * t;
            (lo, hi) = (lo.min(x), hi.max(x));
        }
    }
    (lo <= hi).then(|| ((lo - min[0] - 2.0).max(0.0) as usize, (hi - min[0] + 3.0).max(0.0) as usize))
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let opacity = (p.f("opacity") / 100.0) as f32;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let mut tex = Texture::new(p, w, h, frame.scale, time);
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let contrast = (p.f("contrast") / 100.0) as f32;
    let bright = (p.f("brightness") / 100.0) as f32;
    let invert = p.b("invert");
    let pre = |c: [f32; 4]| {
        let a = fast::clamp(c[3], 0.0, 1.0);
        [c[0] * a, c[1] * a, c[2] * a, a]
    };
    let sat = (fin(p.f("saturation"), 100.0).clamp(0.0, 800.0) / 100.0) as f32;
    let hue = fin(p.f("hue"), 0.0) % 360.0;
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(hue, sat));
    let graded = |mut c: [f32; 4]| {
        if let Some(m) = &turned {
            let v = [c[0], c[1], c[2]];
            for i in 0..3 {
                c[i] = fast::max(m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2], 0.0);
            }
        }
        pre(c)
    };
    let (lo, hi) = (graded(p.color("lowColor")), graded(p.color("highColor")));
    let mid = p.b("useMiddle").then(|| graded(p.color("middleColor")));
    // More than one middle colour: all the stops, evenly spaced.
    let mut stops = Vec::new();
    if p.b("useMiddle2") || p.b("useMiddle3") {
        stops.push(lo);
        stops.extend(mid);
        for (on, id) in [("useMiddle2", "middleColor2"), ("useMiddle3", "middleColor3")] {
            if p.b(on) {
                stops.push(graded(p.color(id)));
            }
        }
        stops.push(hi);
    }
    let fold = (fin(p.f("fold"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let mode = p.e("composite").min(MODES.len() - 1);
    let under = (fin(p.f("bgBrightness"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;

    // Rotated: the pattern is drawn unturned over the box the turned frame covers, then read
    // back through the turn.
    let turn = (fin(p.f("rotate"), 0.0) % 360.0 / 360.0) as f32;
    let turned_field = if turn == 0.0 {
        None
    } else {
        let (sn, cs) = (f64::from(fast::sin_turns(turn)), f64::from(fast::sin_turns(turn + 0.25)));
        let c = tex.center;
        let back = move |x: f64, y: f64| [(x - c[0]) * cs + (y - c[1]) * sn, (y - c[1]) * cs - (x - c[0]) * sn];
        let corners = [back(0.0, 0.0), back(w as f64, 0.0), back(0.0, h as f64), back(w as f64, h as f64)];
        let edge = |i: usize, f: fn(f64, f64) -> f64| corners.iter().fold(corners[0][i], |a, q| f(a, q[i]));
        let min = [edge(0, f64::min) - 1.0, edge(1, f64::min) - 1.0];
        let bw = (edge(0, f64::max) - min[0]).ceil() as usize + 2;
        let bh = (edge(1, f64::max) - min[1]).ceil() as usize + 2;
        if bw.saturating_mul(bh) > MAX_PIXELS.saturating_mul(2) {
            return Err(Error::TooLarge);
        }
        tex.center = [-min[0], -min[1]];
        let mut field = vec![0.0f32; bw * bh];
        majestic_core::par::rows(&mut field, bw, |y0, band| {
            let mut scratch = Scratch::default();
            for (i, row) in band.chunks_exact_mut(bw).enumerate() {
                // Only the part the turned frame reads: the box's corners stay empty.
                let y = y0 + i;
                if let Some((a, b)) = covered(&corners, min, y as f64 + 0.5 + min[1])
                    && let Some(part) = row.get_mut(a..b.min(bw))
                {
                    tex.span(a, y, part, &mut scratch);
                }
            }
        });
        Some((field, bw, bh, back, min))
    };
    let plain = (mid.is_none() && stops.is_empty() && fold >= 1.0 && mode < 5 && under == 1.0).then(|| Composite::from_index(mode));
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let mut values = vec![0.0f32; w];
        let mut scratch = Scratch::default();
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            match &turned_field {
                None => tex.row(y, &mut values, &mut scratch),
                Some((field, bw, bh, back, min)) => {
                    for (x, v) in values.iter_mut().enumerate() {
                        let q = back(x as f64 + 0.5, y as f64 + 0.5);
                        let fx = fast::clamp((q[0] - min[0] - 0.5) as f32, 0.0, (*bw - 2) as f32);
                        let fy = fast::clamp((q[1] - min[1] - 0.5) as f32, 0.0, (*bh - 2) as f32);
                        let (x0, y0) = (fx as usize, fy as usize);
                        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                        let at = |x: usize, y: usize| field.get(y * bw + x).copied().unwrap_or(0.0);
                        let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx;
                        let bottom = at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx;
                        *v = top * (1.0 - ty) + bottom * ty;
                    }
                }
            }
            if let Some(mode) = plain {
                for (o, v) in row.iter_mut().zip(&values) {
                    let mut t = fast::clamp((v - 0.5) * contrast + 0.5 + bright, 0.0, 1.0);
                    if invert {
                        t = 1.0 - t;
                    }
                    let c = [
                        lo[0] + (hi[0] - lo[0]) * t,
                        lo[1] + (hi[1] - lo[1]) * t,
                        lo[2] + (hi[2] - lo[2]) * t,
                        lo[3] + (hi[3] - lo[3]) * t,
                    ];
                    let ia = if c[3] > 0.0 { 1.0 / c[3] } else { 0.0 };
                    *o = composite(*o, [c[0] * ia, c[1] * ia, c[2] * ia, c[3]], mode, opacity);
                }
                continue;
            }
            for (o, v) in row.iter_mut().zip(&values) {
                let mut t = fast::clamp((v - 0.5) * contrast + 0.5 + bright, 0.0, 1.0);
                if t > fold {
                    t = fast::max(2.0 * fold - t, 0.0);
                }
                if invert {
                    t = 1.0 - t;
                }
                let (a, b, f) = match mid {
                    Some(m) if t < 0.5 => (lo, m, t * 2.0),
                    Some(m) => (m, hi, t * 2.0 - 1.0),
                    None => (lo, hi, t),
                };
                let (a, b, f) = if stops.len() > 2 {
                    let x = t * (stops.len() - 1) as f32;
                    let i = (x as usize).min(stops.len() - 2);
                    (stops.get(i).copied().unwrap_or(lo), stops.get(i + 1).copied().unwrap_or(hi), x - i as f32)
                } else {
                    (a, b, f)
                };
                let c = [
                    a[0] + (b[0] - a[0]) * f,
                    a[1] + (b[1] - a[1]) * f,
                    a[2] + (b[2] - a[2]) * f,
                    a[3] + (b[3] - a[3]) * f,
                ];
                let ia = if c[3] > 0.0 { 1.0 / c[3] } else { 0.0 };
                *o = combine(*o, [c[0] * ia, c[1] * ia, c[2] * ia, c[3]], mode, opacity, under);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
