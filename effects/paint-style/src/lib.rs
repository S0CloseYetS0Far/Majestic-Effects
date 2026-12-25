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

use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Oil", "Cartoon", "Crosshatch", "Etching", "Chalk", "Brush Strokes"];

pub const PARAMS: &[ParamDef] = &[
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
];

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

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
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
    let col: Vec<[f32; 3]> = par::map(px.len(), |i| straight(&px[i]));
    let ink = p.color("ink");
    let paper = p.color("paper");
    let spacing = (fin(p.f("spacing"), 6.0).max(1.5) * s) as f32;
    let out: Vec<[f32; 3]> = match mode {
        5 => {
            // Worked out at half size on large frames (soft strokes lose nothing), in one smear
            // of colour and bristle noise together.
            let half = w >= 512 && h >= 288;
            let (base, bw, bh) = if half { majestic_core::stylize::halve(&col, w, h) } else { (col.clone(), w, h) };
            let k = if half { 0.5 } else { 1.0 };
            let r = ((fin(p.f("radius"), 5.0).clamp(1.0, 50.0) * s * k).round() as usize).max(1);
            let sm = kuwahara(&base, bw, bh, r);
            let lum: Vec<f32> = par::map(sm.len(), |i| luma(sm[i]));
            let dir = majestic_core::stylize::orientation(&lum, bw, bh, r.max(2));
            let len = (fin(p.f("strokeLength"), 12.0).clamp(1.0, 200.0) * s * k) as f32;
            let n = ((len / 2.0) as usize).clamp(2, 6);
            let tex = (fin(p.f("strokeTexture"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
            let four: Vec<[f32; 4]> = par::map(sm.len(), |i| {
                let c = sm[i];
                [c[0], c[1], c[2], majestic_core::noise::unit(majestic_core::noise::hash2((i % bw) as u32, (i / bw) as u32, 0xb25))]
            });
            let smeared = majestic_core::stylize::smear(&four, bw, bh, &dir, len, n);
            let painted: Vec<[f32; 3]> = par::map(smeared.len(), |i| {
                let q = smeared[i];
                let g = 1.0 + (q[3] - 0.5) * 2.5 * tex;
                [q[0] * g, q[1] * g, q[2] * g]
            });
            if half { majestic_core::stylize::double(&painted, bw, bh, w, h) } else { painted }
        }
        0 | 1 => {
            let r = (fin(p.f("radius"), 5.0).clamp(1.0, 50.0) * s).round().max(1.0) as usize;
            let mut sm = kuwahara(&col, w, h, r);
            if mode == 1 {
                let levels = fin(p.f("levels"), 5.0).clamp(2.0, 32.0) as f32 - 1.0;
                let thr = (fin(p.f("edges"), 20.0).clamp(0.0, 100.0) / 100.0) as f32;
                let lum: Vec<f32> = par::map(sm.len(), |i| luma(sm[i]));
                let l_at = |x: isize, y: isize| lum.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
                // Outline strength per pixel, thickened by Outline Width.
                let mut edge: Vec<f32> = par::map(w * h, |i| {
                        let (x, y) = ((i % w) as isize, (i / w) as isize);
                        let gx = l_at(x + 1, y - 1) + 2.0 * l_at(x + 1, y) + l_at(x + 1, y + 1) - l_at(x - 1, y - 1) - 2.0 * l_at(x - 1, y) - l_at(x - 1, y + 1);
                        let gy = l_at(x - 1, y + 1) + 2.0 * l_at(x, y + 1) + l_at(x + 1, y + 1) - l_at(x - 1, y - 1) - 2.0 * l_at(x, y - 1) - l_at(x + 1, y - 1);
                        let g = (gx * gx + gy * gy).sqrt() / 4.0;
                        if thr < 1.0 { ((g - thr * 0.5) / (thr * 0.5 + 0.02)).clamp(0.0, 1.0) } else { 0.0 }
                });
                let ow = (fin(p.f("outline"), 0.0).clamp(0.0, 20.0) * s).round() as usize;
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
                par::each(&mut sm, |i, c| {
                    let l = lum.get(i).copied().unwrap_or(0.0).max(1e-4);
                    let q = ((l * levels).round() / levels).max(0.0);
                    *c = c.map(|v| v * q / l);
                    let k = edge[i];
                    *c = [0, 1, 2].map(|j| c[j] + (ink[j] - c[j]) * k);
                });
            }
            sm
        }
        _ => {
            let turn = (fin(p.f("angle"), 0.0) / 360.0) as f32;
            let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
            par::map(w * h, |i| {
                    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                    let d = (1.0 - luma(col[i]).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    // Distance (in spacings) to the nearest line of a family at `t` turns.
                    let line = |t: f32, shift: f32| {
                        let (a, b) = (sin_turns(t + 0.25), sin_turns(t));
                        let u = (x * a + y * b) / spacing + shift;
                        (u - u.round()).abs()
                    };
                    let aa = 0.5 / spacing;
                    let k = if mode == 2 {
                        let mut k = 0.0f32;
                        for (t, from) in [(turn + 0.125, 0.25), (turn - 0.125, 0.5), (turn, 0.75)] {
                            if d > from {
                                let width = 0.18 + 0.12 * ((d - from) / (1.0 - from));
                                k = k.max(((width / 2.0 - line(t, 0.0)) / aa + 0.5).clamp(0.0, 1.0));
                            }
                        }
                        k
                    } else if mode == 4 {
                        // Chalk: rough light strokes (on Ink Color, the board) where the picture
                        // is bright: two stroke directions, broken up by grain.
                        let b = 1.0 - d;
                        let grain = majestic_core::noise::unit(majestic_core::noise::hash2(x as u32, y as u32, 0xc4a1));
                        let s1 = ((b * 0.6 - line(turn + 0.06, 0.0)) / aa + 0.5).clamp(0.0, 1.0);
                        let s2 = if b > 0.6 { ((b * 0.5 - 0.25 - line(turn - 0.07, 0.3)) / aa + 0.5).clamp(0.0, 1.0) } else { 0.0 };
                        let chalk = s1.max(s2) * (0.55 + 0.45 * grain);
                        1.0 - chalk
                    } else {
                        // Etching: lines across Line Angle, thickness ∝ darkness, waved by it.
                        let wave = 0.35 * d * sin_turns((x * cs + y * sn) / (spacing * 6.0));
                        let dist = line(turn + 0.25, wave);
                        ((d * 0.5 - dist) / aa + 0.5).clamp(0.0, 1.0)
                    };
                    [0, 1, 2].map(|j| paper[j] + (ink[j] - paper[j]) * k)
            })
        }
    };
    par::rows(frame.pixels, w, |y0, band| {
        for ((px, o), c) in band.iter_mut().zip(&out[y0 * w..]).zip(&col[y0 * w..]) {
            let a = px[3];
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
