//! # M_PaintStyle
//!
//! The picture redrawn as a painting or a drawing:
//!
//! * **Oil**: the Kuwahara filter. Around each pixel, four overlapping square windows of side
//!   *Radius* + 1 (up-left, up-right, down-left, down-right) are measured; the pixel becomes
//!   the mean colour of the window whose brightness varies least. Flat areas become smooth
//!   strokes while edges stay sharp, the classic painterly filter. Each window's mean is a box
//!   mean, worked out for the whole picture once with running sums, so the radius costs
//!   nothing extra.
//! * **Cartoon**: Oil-smoothed colours, their brightness cut into *Levels* flat bands (colour
//!   kept), with dark outlines where the smoothed brightness changes sharply (Sobel above
//!   *Edge Threshold*).
//! * **Crosshatch**: pen hatching on paper: lines at 45° from a quarter darkness, at −45° from
//!   half, horizontal from three quarters, *Line Spacing* apart.
//! * **Etching**: engraved lines across *Line Angle* that thicken with darkness and wave
//!   gently with the picture, like a banknote portrait.
//!
//! * **Chalk**: rough light chalk strokes on a dark board (*Ink Color* is the board, *Paper
//!   Color* the chalk) where the picture is bright, broken up by grain.
//!
//! * **Brush Strokes** (1.20.0): Oil-smoothed colours smeared along the picture's contours
//!   (the structure tensor's tangent, `majestic_core::stylize::orientation`) over *Stroke
//!   Length* px, with a bristle texture (noise smeared the same way, *Stroke Texture*): a
//!   painting made of strokes that follow the forms.
//! * Cartoon: *Outline Width* (1.20.0) thickens the outlines (a max filter of that radius).
//!
//! * **Pointillize**: round dabs of the picture's colours, *Radius* big, on paper.
//! * **Painted Cartoon**: Brush Strokes cut into flat bands and outlined as Cartoon.
//!
//! *Etch Warp* bends the etching's lines by the picture's brightness (softened by *Etch Warp
//! Smooth*). Pointillize dabs can be square, diamonds or dashes, turned (*Dab Angle*) and vary
//! in angle and size.
//!
//! *Sharpen* crisps the picture before it is painted. *Seed* and *Jitter Frames* redraw the
//! grain, strokes and dabs (every so many frames). Cartoon has *Outline Strength*, *Band Phase*
//! and *Band Softness*. The line styles have three *Hatch* darkness levels, *Line Weight*, *Line
//! Shift*, the etching's wave, *Source Color* (lines in the picture's colours), *Source Paper*
//! (the picture under the lines) and *Ink Outlines*. *Tint Darks* / *Tint Lights* remap the
//! finished picture between two colours.
//!
//! Lines are in *Ink Color* on *Paper Color*. *Mix* blends with the original; alpha is kept.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, join, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Oil", "Cartoon", "Crosshatch", "Etching", "Chalk", "Brush Strokes", "Pointillize", "Painted Cartoon"];

const OWN: &[ParamDef] = &[
    popup("mode", "Style", MODES, 0),
    slider("radius", "Radius", 5.0, 1.0, 50.0, 1.0, 20.0, 0),
    slider("levels", "Levels", 5.0, 2.0, 32.0, 2.0, 12.0, 0),
    slider("edges", "Edge Threshold %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("spacing", "Line Spacing", 6.0, 1.5, 200.0, 2.0, 30.0, 1),
    angle("angle", "Line Angle", 0.0),
    color("ink", "Ink Color", [0.05, 0.04, 0.03, 1.0]),
    color("paper", "Paper Color", [0.97, 0.94, 0.86, 1.0]),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // 1.20.0
    slider("strokeLength", "Stroke Length", 12.0, 1.0, 200.0, 2.0, 60.0, 1),
    slider("strokeTexture", "Stroke Texture %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("outline", "Outline Width (Cartoon)", 0.0, 0.0, 20.0, 0.0, 8.0, 1),
    slider("sharpen", "Sharpen %", 0.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("seed", "Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("jitterFrames", "Jitter Frames", 0.0, 0.0, 1000.0, 0.0, 12.0, 0),
    slider("outlineStrength", "Outline Strength %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("bandPhase", "Band Phase %", 0.0, -100.0, 100.0, -50.0, 50.0, 0),
    slider("bandSoftness", "Band Softness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("hatchFirst", "First Hatch %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("hatchSecond", "Second Hatch %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("hatchThird", "Third Hatch %", 75.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lineWeight", "Line Weight %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("lineShift", "Line Shift", 0.0, -1000.0, 1000.0, -2.0, 2.0, 2),
    slider("wave", "Etch Wave %", 35.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("waveLength", "Etch Wave Length", 6.0, 0.5, 200.0, 1.0, 30.0, 1),
    slider("sourceColor", "Source Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("sourcePaper", "Source Paper %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("inkOutlines", "Ink Outlines %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    color("tintDarks", "Tint Darks", [0.0, 0.0, 0.0, 1.0]),
    color("tintLights", "Tint Lights", [1.0, 1.0, 1.0, 1.0]),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[
    // Etching: the lines bent by the picture's brightness.
    slider("etchWarp", "Etch Warp", 0.0, -500.0, 500.0, -40.0, 40.0, 1),
    slider("etchSmooth", "Etch Warp Smooth", 8.0, 0.0, 200.0, 0.0, 40.0, 1),
    // Pointillize.
    popup("dabShape", "Dab Shape", &["Round", "Square", "Diamond", "Dash"], 0),
    angle("dabAngle", "Dab Angle", 0.0),
    slider("dabVaryAngle", "Dab Vary Angle %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dabVarySize", "Dab Vary Size %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.paintstyle",
    name: "M_PaintStyle",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Painted and drawn looks: oil (Kuwahara), cartoon with outlines, pen crosshatching and engraved etching.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn straight(p: &Px) -> [f32; 3] {
    if p[3] <= 1e-6 { [0.0; 3] } else { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] }
}

fn luma(c: [f32; 3]) -> f32 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

pub use majestic_core::stylize::{box_means, kuwahara};

/// Outline strength (0–1) where the brightness of `c` changes sharply, thickened by `width` px.
fn outlines(c: &[[f32; 3]], w: usize, h: usize, thr: f32, width: usize) -> Vec<f32> {
    let lum: Vec<f32> = par::map(c.len(), |i| luma(c[i]));
    let l_at = |x: isize, y: isize| lum.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
    let mut edge: Vec<f32> = par::map(w * h, |i| {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let gx = l_at(x + 1, y - 1) + 2.0 * l_at(x + 1, y) + l_at(x + 1, y + 1) - l_at(x - 1, y - 1) - 2.0 * l_at(x - 1, y) - l_at(x - 1, y + 1);
        let gy = l_at(x - 1, y + 1) + 2.0 * l_at(x, y + 1) + l_at(x + 1, y + 1) - l_at(x - 1, y - 1) - 2.0 * l_at(x, y - 1) - l_at(x + 1, y - 1);
        let g = (gx * gx + gy * gy).sqrt() / 4.0;
        if thr < 1.0 { ((g - thr * 0.5) / (thr * 0.5 + 0.02)).clamp(0.0, 1.0) } else { 0.0 }
    });
    let ow = width.min(w.max(h));
    if ow > 0 {
        // Separable max filter.
        let mut tmp = vec![0.0f32; w * h];
        par::each(&mut tmp, |i, o| {
            let (x, row) = (i % w, i - i % w);
            let (a, b) = (x.saturating_sub(ow), (x + ow).min(w - 1));
            *o = edge[row + a..=row + b].iter().copied().fold(0.0, f32::max);
        });
        par::rows(&mut edge, w, |y0, band| {
            for (dy, row) in band.chunks_exact_mut(w).enumerate() {
                let y = y0 + dy;
                let (a, b) = (y.saturating_sub(ow), (y + ow).min(h - 1));
                row.fill(0.0);
                for src in tmp[a * w..(b + 1) * w].chunks_exact(w) {
                    for (o, v) in row.iter_mut().zip(src) {
                        *o = o.max(*v);
                    }
                }
            }
        });
    }
    edge
}

/// Oil-smoothed colours smeared along the contours, with a bristle texture.
fn brush(col: &[[f32; 3]], w: usize, h: usize, p: &Params, s: f64, seed: u32) -> Vec<[f32; 3]> {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    // Worked out at half size on large frames (soft strokes lose nothing), in one smear of
    // colour and bristle noise together.
    let half = w >= 512 && h >= 288;
    let (base, bw, bh) = if half {
        let (b, bw, bh) = majestic_core::stylize::halve(col, w, h);
        (std::borrow::Cow::Owned(b), bw, bh)
    } else {
        (std::borrow::Cow::Borrowed(col), w, h)
    };
    let k = if half { 0.5 } else { 1.0 };
    let r = ((fin(p.f("radius"), 5.0).clamp(1.0, 50.0) * s * k).round() as usize).max(1);
    let sm = kuwahara(&base, bw, bh, r);
    let lum: Vec<f32> = par::map(sm.len(), |i| luma(sm[i]));
    let dir = majestic_core::stylize::orientation(&lum, bw, bh, r.max(2));
    // (Each stage gives up what it was made from: a plug-in has little memory.)
    drop((base, lum));
    let len = (fin(p.f("strokeLength"), 12.0).clamp(1.0, 200.0) * s * k) as f32;
    let n = ((len / 2.0) as usize).clamp(2, 6);
    let tex = (fin(p.f("strokeTexture"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
    let four: Vec<[f32; 4]> = par::map(sm.len(), |i| {
        let c = sm[i];
        [c[0], c[1], c[2], majestic_core::noise::unit(majestic_core::noise::hash2((i % bw) as u32, (i / bw) as u32, 0xb25 ^ seed))]
    });
    drop(sm);
    let smeared = majestic_core::stylize::smear(&four, bw, bh, &dir, len, n);
    drop((four, dir));
    let painted: Vec<[f32; 3]> = par::map(smeared.len(), |i| {
        let q = smeared[i];
        let g = 1.0 + (q[3] - 0.5) * 2.5 * tex;
        [q[0] * g, q[1] * g, q[2] * g]
    });
    drop(smeared);
    if half { majestic_core::stylize::double(&painted, bw, bh, w, h) } else { painted }
}

/// Cuts the brightness of `sm` into flat bands and draws the outlines over it.
fn cartoon(sm: &mut [[f32; 3]], w: usize, h: usize, p: &Params, s: f64) {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let levels = fin(p.f("levels"), 5.0).clamp(2.0, 32.0) as f32 - 1.0;
    let thr = (fin(p.f("edges"), 20.0).clamp(0.0, 100.0) / 100.0) as f32;
    let phase = (fin(p.f("bandPhase"), 0.0).clamp(-100.0, 100.0) / 100.0) as f32;
    let soft = (fin(p.f("bandSoftness"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let strength = (fin(p.f("outlineStrength"), 100.0).clamp(0.0, 400.0) / 100.0) as f32;
    let width = (fin(p.f("outline"), 0.0).clamp(0.0, 20.0) * s).round() as usize;
    let edge = outlines(sm, w, h, thr, width);
    let ink = p.color("ink");
    par::each(sm, |i, c| {
        let l = luma(*c).max(1e-4);
        let x = l * levels + phase;
        let mut step = x.round();
        if soft > 0.0 {
            // A soft step between one band and the next.
            let f = x - x.floor();
            let t = ((f - 0.5) / soft + 0.5).clamp(0.0, 1.0);
            step = x.floor() + t * t * (3.0 - 2.0 * t);
        }
        let q = ((step - phase) / levels).max(0.0);
        *c = c.map(|v| v * q / l);
        let k = (edge.get(i).copied().unwrap_or(0.0) * strength).min(1.0);
        *c = [0, 1, 2].map(|j| c[j] + (ink[j] - c[j]) * k);
    });
}

/// The shape of the Pointillize dabs.
struct Dab {
    shape: usize,
    /// Turns.
    angle: f32,
    vary_angle: f32,
    vary_size: f32,
}

/// Dabs of the picture's colours on paper, one to a grid cell, moved about at random.
fn pointillize(col: &[[f32; 3]], w: usize, h: usize, r: f32, dab: Dab, paper: [f32; 4], seed: u32) -> Vec<[f32; 3]> {
    use majestic_core::noise::{hash2, unit};
    let cell = (r * 1.1).max(1.0);
    par::map(w * h, |i| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let (gx, gy) = ((x / cell).floor() as i64, (y / cell).floor() as i64);
        // The dabs over this pixel: (when laid, how much it covers, where its colour is read).
        let mut dabs = [(0u32, 0.0f32, 0usize); 9];
        let mut n = 0;
        for cy in gy - 1..=gy + 1 {
            for cx in gx - 1..=gx + 1 {
                let hh = hash2(cx as u32, cy as u32, 0x9a1f ^ seed);
                let px = (cx as f32 + unit(hash2(hh, 1, seed))) * cell;
                let py = (cy as f32 + unit(hash2(hh, 2, seed))) * cell;
                let size = if dab.vary_size > 0.0 { r * (1.0 - dab.vary_size * unit(hash2(hh, 3, seed))) } else { r };
                let inside = if dab.shape == 0 {
                    size - ((x - px) * (x - px) + (y - py) * (y - py)).sqrt()
                } else {
                    let turn = dab.angle + dab.vary_angle * (unit(hash2(hh, 4, seed)) - 0.5);
                    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                    let (u, v) = ((x - px) * cs + (y - py) * sn, (y - py) * cs - (x - px) * sn);
                    match dab.shape {
                        1 => size * 0.8 - u.abs().max(v.abs()),
                        2 => (size * 1.15 - u.abs() - v.abs()) * std::f32::consts::FRAC_1_SQRT_2,
                        _ => (1.0 - (u / size.max(0.1)).hypot(v / (size * 0.4).max(0.1))) * size * 0.4,
                    }
                };
                let k = (inside + 0.5).clamp(0.0, 1.0);
                if k > 0.0
                    && let Some(d) = dabs.get_mut(n)
                {
                    *d = (hh, k, (py.max(0.0) as usize).min(h - 1) * w + (px.max(0.0) as usize).min(w - 1));
                    n += 1;
                }
            }
        }
        let over = dabs.get_mut(..n).unwrap_or_default();
        over.sort_unstable_by_key(|d| d.0);
        over.iter().fold([paper[0], paper[1], paper[2]], |out, &(_, k, at)| {
            let c = col.get(at).copied().unwrap_or([0.0; 3]);
            [0, 1, 2].map(|j| out[j] + (c[j] - out[j]) * k)
        })
    })
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let mode = p.e("mode").min(MODES.len() - 1);
    let px = &*frame.pixels;
    let mut col: Vec<[f32; 3]> = par::map(px.len(), |i| straight(&px[i]));
    // A new drawing every Jitter Frames frames (24 a second).
    let every = fin(p.f("jitterFrames"), 0.0).clamp(0.0, 1000.0).round();
    let take = if every >= 1.0 { (fin(time, 0.0) * 24.0 / every + 1e-6).floor() as i64 as u32 } else { 0 };
    let seed = (fin(p.f("seed"), 0.0).max(0.0) as u32).wrapping_mul(0x9e37_79b9) ^ take.wrapping_mul(0x85eb_ca6b);
    let pct = |id: &str, d: f64| (fin(p.f(id), d) / 100.0) as f32;
    let sharpen = pct("sharpen", 0.0).clamp(0.0, 5.0);
    if sharpen > 0.0 && matches!(mode, 0 | 1 | 5 | 6 | 7) {
        for c in 0..3 {
            let mut soft: Vec<f32> = par::map(col.len(), |i| col[i][c]);
            majestic_core::blur::gaussian1(&mut soft, w, h, 1.5 * s, 1.5 * s);
            par::each(&mut col, |i, q| q[c] = (q[c] + (q[c] - soft[i]) * sharpen).max(0.0));
        }
    }
    let ink = p.color("ink");
    let paper = p.color("paper");
    let spacing = (fin(p.f("spacing"), 6.0).max(1.5) * s) as f32;
    let radius = fin(p.f("radius"), 5.0).clamp(1.0, 50.0) * s;
    let mut out: Vec<[f32; 3]> = match mode {
        5 => brush(&col, w, h, p, s, seed),
        7 => {
            let mut sm = brush(&col, w, h, p, s, seed);
            cartoon(&mut sm, w, h, p, s);
            sm
        }
        6 => {
            let dab = Dab {
                shape: p.e("dabShape"),
                angle: (fin(p.f("dabAngle"), 0.0).rem_euclid(360.0) / 360.0) as f32,
                vary_angle: pct("dabVaryAngle", 0.0).clamp(0.0, 1.0),
                vary_size: pct("dabVarySize", 0.0).clamp(0.0, 1.0),
            };
            pointillize(&col, w, h, radius as f32, dab, paper, seed)
        }
        0 | 1 => {
            let mut sm = kuwahara(&col, w, h, radius.round().max(1.0) as usize);
            if mode == 1 {
                cartoon(&mut sm, w, h, p, s);
            }
            sm
        }
        _ => {
            let turn = (fin(p.f("angle"), 0.0) / 360.0) as f32;
            let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
            let hatch = [pct("hatchFirst", 25.0), pct("hatchSecond", 50.0), pct("hatchThird", 75.0)].map(|v| v.clamp(0.0, 0.999));
            let weight = pct("lineWeight", 100.0).clamp(0.0, 4.0);
            let slide = fin(p.f("lineShift"), 0.0) as f32;
            let wavy = pct("wave", 35.0).clamp(0.0, 4.0);
            let long = fin(p.f("waveLength"), 6.0).clamp(0.5, 200.0) as f32;
            let tinted = pct("sourceColor", 0.0).clamp(0.0, 1.0);
            let under = pct("sourcePaper", 0.0).clamp(0.0, 1.0);
            let inked = pct("inkOutlines", 0.0).clamp(0.0, 4.0);
            let edge = (inked > 0.0).then(|| outlines(&col, w, h, pct("edges", 20.0).clamp(0.0, 1.0), 0));
            let warp = (fin(p.f("etchWarp"), 0.0).clamp(-500.0, 500.0) * s) as f32 / spacing;
            let bend: Option<Vec<f32>> = (mode == 3 && warp != 0.0).then(|| {
                let mut l: Vec<f32> = par::map(w * h, |i| luma(col[i]).clamp(0.0, 1.0));
                let soft = fin(p.f("etchSmooth"), 8.0).clamp(0.0, 200.0) * s / 2.0;
                if soft > 0.05 {
                    majestic_core::blur::gaussian1(&mut l, w, h, soft, soft);
                }
                l
            });
            par::map(w * h, |i| {
                    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                    let d = (1.0 - luma(col[i]).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    // Distance (in spacings) to the nearest line of a family at `t` turns.
                    let line = |t: f32, shift: f32| {
                        let (a, b) = (sin_turns(t + 0.25), sin_turns(t));
                        let u = (x * a + y * b) / spacing + shift + slide;
                        (u - u.round()).abs()
                    };
                    let aa = 0.5 / spacing;
                    let k = if mode == 2 {
                        let mut k = 0.0f32;
                        for (t, from) in [(turn + 0.125, hatch[0]), (turn - 0.125, hatch[1]), (turn, hatch[2])] {
                            if d > from {
                                let width = (0.18 + 0.12 * ((d - from) / (1.0 - from))) * weight;
                                k = k.max(((width / 2.0 - line(t, 0.0)) / aa + 0.5).clamp(0.0, 1.0));
                            }
                        }
                        k
                    } else if mode == 4 {
                        // Chalk: rough light strokes (on Ink Color, the board) where the picture
                        // is bright: two stroke directions, broken up by grain.
                        let b = 1.0 - d;
                        let grain = majestic_core::noise::unit(majestic_core::noise::hash2(x as u32, y as u32, 0xc4a1 ^ seed));
                        let s1 = ((b * 0.6 * weight - line(turn + 0.06, 0.0)) / aa + 0.5).clamp(0.0, 1.0);
                        let s2 = if b > 0.6 { (((b * 0.5 - 0.25) * weight - line(turn - 0.07, 0.3)) / aa + 0.5).clamp(0.0, 1.0) } else { 0.0 };
                        let chalk = s1.max(s2) * (0.55 + 0.45 * grain);
                        1.0 - chalk
                    } else {
                        // Etching: lines across Line Angle, thickness ∝ darkness, waved by it.
                        let wave = wavy * d * sin_turns((x * cs + y * sn) / (spacing * long));
                        let dist = line(turn + 0.25, wave + bend.as_ref().map_or(0.0, |l| (l[i] - 0.5) * warp));
                        ((d * 0.5 * weight - dist) / aa + 0.5).clamp(0.0, 1.0)
                    };
                    let src = straight(&px[i]);
                    let outline = edge.as_ref().map_or(0.0, |e| (e[i] * inked).min(1.0));
                    [0, 1, 2].map(|j| {
                        let sheet = paper[j] + (src[j] - paper[j]) * under;
                        // Chalk is drawn light on the board: its "paper" is the dark side.
                        let line = ink[j] + (src[j] - ink[j]) * tinted;
                        let (top, base) = if mode == 4 { (line, paper[j] + (src[j] - paper[j]) * tinted) } else { (line, sheet) };
                        let v = if mode == 4 {
                            let board = top + (src[j] - top) * under;
                            base + (board - base) * k
                        } else {
                            base + (top - base) * k
                        };
                        v + (ink[j] - v) * outline
                    })
            })
        }
    };
    let (lo, hi) = (p.color("tintDarks"), p.color("tintLights"));
    if lo[..3] != [0.0; 3] || hi[..3] != [1.0; 3] {
        par::each(&mut out, |_, c| *c = [0, 1, 2].map(|j| lo[j] + c[j] * (hi[j] - lo[j])));
    }
    par::rows(frame.pixels, w, |y0, band| {
        for (px, o) in band.iter_mut().zip(&out[y0 * w..]) {
            let (a, c) = (px[3], straight(px));
            for j in 0..3 {
                let v = c[j] + (o[j] - c[j]) * mix;
                px[j] = if v.is_finite() { v.max(0.0) * a } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
