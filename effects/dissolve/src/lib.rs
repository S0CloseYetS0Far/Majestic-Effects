//! # M_Dissolve
//!
//! A transition: *Transition Completion* 0 % leaves the layer untouched, 100 % makes it fully
//! transparent (key 100 → 0 % to bring a layer in). In between the layer dissolves in one of
//! these **Styles**:
//!
//! * **Crossfade**: opacity `1 − p`.
//! * **Blur**, **Pixelate**, **Static**, **Waves**, **Vortex**, **Puddle**, **Distort**,
//!   **Shake**: the picture is blurred, cut into growing blocks, covered in noise, waved,
//!   twisted around *Center*, rippled, pushed around by fractal noise or shaken, more and more as
//!   the transition goes on (strength `e = p^0.7` times *Amount*), while it fades out over the
//!   second part (`1 − smoothstep(0.25, 1, p)`).
//! * **Luma**: the darks (or the lights, *Luma Order*) go first: each pixel disappears when the
//!   transition passes its brightness, with a soft edge of *Softness* (threshold reveal, see
//!   `majestic_core::transition`).
//! * **Speckle**: each pixel disappears at its own random moment (seeded noise), in clumps of
//!   *Amount* px.
//!
//! * **Bubble**, **Digital Damage**, **Pixel Mosh**, **Pixel Sort**, **Paint**: cells swelling
//!   like lenses, blocks jumping and tearing (more each frame), blocks smearing along their own
//!   directions (the datamosh look), rows sorting over a widening brightness range, and a
//!   Kuwahara paint filter with growing strokes, each fading out like the other effect styles.
//! * **Diffuse**: every pixel is scattered to a random spot up to *Amount* px away (further as
//!   it goes), so the picture breaks into sand while it fades.
//! * **Film**: an optical-printer dissolve: the fade runs in film density (exposure falls off
//!   faster in the shadows), the picture dips darker and warmer through the middle, and grain
//!   and a little flicker rise there (*Amount* scales the grain), as two exposures overlap on
//!   film stock.
//!
//! The ends are exact: nothing changes at 0 %, nothing is left at 100 %.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::blur::gaussian_edges;
use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::transition::{PROGRESS, keep, progress, threshold};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const STYLES: &[&str] = &[
    "Crossfade", "Blur", "Luma", "Speckle", "Static", "Pixelate", "Waves", "Vortex", "Puddle", "Distort", "Shake", "Bubble",
    "Pixel Sort", "Digital Damage", "Pixel Mosh", "Paint", "Diffuse", "Film",
];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 1),
    slider("amount", "Amount", 60.0, 0.0, 2000.0, 0.0, 300.0, 1),
    point("center", "Center", [0.5, 0.5]),
    popup("lumaOrder", "Luma Order", &["Darks First", "Lights First"], 0),
    slider("softness", "Softness %", 10.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.dissolve",
    name: "M_Dissolve",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Dissolve transitions: crossfade, blur, luma, speckle, static, pixelate, waves, vortex, puddle, distort and shake.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(p: &Px) -> f32 {
    if p[3] <= 1e-6 {
        return 0.0;
    }
    (LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]) / p[3]
}

/// Opacity of the effect styles at progress `p`: full for the first quarter, then a smooth fade.
pub fn fade(p: f32) -> f32 {
    let t = ((p - 0.25) / 0.75).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let pr = progress(p.f("progress"));
    if w == 0 || h == 0 || pr <= 0.0 {
        return Ok(());
    }
    if pr >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let amount = fin(p.f("amount"), 60.0).max(0.0) as f32 * s;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let style = p.e("style").min(STYLES.len() - 1);
    let e = pr.powf(0.7);
    let op = fade(pr);
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let soft = (fin(p.f("softness"), 10.0).clamp(0.0, 100.0) / 100.0) as f32;
    let fr = (fin(time, 0.0) * 1000.0).round() as i64 as u32;

    match style {
        0 => {
            for px in frame.pixels.iter_mut() {
                *px = px.map(|v| v * (1.0 - pr));
            }
        }
        17 => {
            // Film: exposure falls off in density (gamma), a mid-transition dip, warm cast,
            // grain and flicker peaking half way.
            let mid = 1.0 - (2.0 * pr - 1.0).abs();
            let flick = 1.0 + (unit(hash2(fr, 0xf11, seed)) - 0.5) * 0.12 * mid;
            let dip = (1.0 - 0.3 * mid) * flick;
            let gamma = 1.0 + 0.8 * mid;
            let grain = (amount / 60.0).min(4.0) * 0.12 * mid;
            let warm = [1.0 + 0.06 * mid, 1.0, 1.0 - 0.1 * mid];
            majestic_core::par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let a = px[3];
                    if a <= 1e-6 {
                        continue;
                    }
                    let n = if grain > 0.0 {
                        majestic_core::noise::white_gauss((i % w) as u32, (y0 + i / w) as u32, fr ^ seed) * grain
                    } else {
                        0.0
                    };
                    for c in 0..3 {
                        let v = (px[c] / a).max(0.0).powf(gamma) * dip * warm[c] + n;
                        px[c] = v.max(0.0) * a;
                    }
                    *px = px.map(|v| v * (1.0 - pr));
                }
            });
        }
        2 | 3 => {
            let th = threshold(pr, soft / 2.0);
            let lights = p.e("lumaOrder") == 1;
            let cell = amount.max(1.0);
            let noise = Gradient::new(seed);
            for (i, px) in frame.pixels.iter_mut().enumerate() {
                let sv = if style == 2 {
                    let l = luma(px).clamp(0.0, 1.0);
                    if lights { 1.0 - l } else { l }
                } else {
                    // Clumpy random order: fine white noise mixed with noise of Amount px.
                    let (x, y) = ((i % w) as f32, (i / w) as f32);
                    let fine = unit(hash2(i as u32 % w as u32, i as u32 / w as u32, seed));
                    let coarse = (0.5 + noise.fbm(x / cell, y / cell, 0.0, 2.0, 0.5) * 0.9).clamp(0.0, 1.0);
                    0.35 * fine + 0.65 * coarse
                };
                let k = keep(sv - th, soft);
                *px = px.map(|v| v * k);
            }
        }
        _ => {
            let src = Image::from_pixels(w, h, frame.pixels);
            let edge = Edge::Repeat;
            let out: Vec<Px> = match style {
                12 => {
                    // Rows sorted by brightness over a range that widens from the middle.
                    let mut o = src.data.clone();
                    let (lo, hi) = (0.5 - 0.5 * e, 0.5 + 0.5 * e);
                    for row in o.chunks_exact_mut(w) {
                        majestic_core::stylize::sort_line(row, lo, hi, 0, 0, false);
                    }
                    o
                }
                15 => {
                    // Paint: a Kuwahara filter whose strokes grow.
                    let r = (e * amount / 4.0).round().max(1.0) as usize;
                    let col: Vec<[f32; 3]> = src
                        .data
                        .iter()
                        .map(|p| if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] })
                        .collect();
                    let k = majestic_core::stylize::kuwahara(&col, w, h, r);
                    k.iter().zip(&src.data).map(|(c, p)| [c[0] * p[3], c[1] * p[3], c[2] * p[3], p[3]]).collect()
                }
                1 => {
                    let sg = f64::from(e * amount / 2.0);
                    gaussian_edges(&src, sg, sg, edge).data
                }
                4 => {
                    let mut o = src.data.clone();
                    for (i, px) in o.iter_mut().enumerate() {
                        let n = unit(hash2(i as u32, fr, seed)) - 0.5;
                        let a = px[3];
                        // Towards noise around mid grey as the static takes over.
                        let g = (0.25 + n * 1.6) * e * a;
                        for v in px.iter_mut().take(3) {
                            *v = (*v * (1.0 - 0.5 * e) + g).max(0.0);
                        }
                    }
                    o
                }
                5 => {
                    let block = (1.0 + e * amount).max(1.0);
                    let pad = Padded::new(&src, edge);
                    (0..w * h)
                        .map(|i| {
                            let (x, y) = ((i % w) as f32, (i / w) as f32);
                            let bx = ((x - cx) / block).floor() * block + cx + block / 2.0;
                            let by = ((y - cy) / block).floor() * block + cy + block / 2.0;
                            pad.at(bx, by)
                        })
                        .collect()
                }
                _ => {
                    let pad = Padded::new(&src, edge);
                    let noise = Gradient::new(seed);
                    let shake = [
                        (unit(hash2(fr, 1, seed)) - 0.5) * 2.0 * e * amount,
                        (unit(hash2(fr, 2, seed)) - 0.5) * 2.0 * e * amount,
                    ];
                    let wl = (amount * 1.5).max(4.0);
                    let diag = ((w * w + h * h) as f32).sqrt();
                    // Distort's noise displacement is smooth (its waves are at least 4 px), so it
                    // is worked out every 4 px and interpolated between.
                    let (gw, gh) = (w / 4 + 2, h / 4 + 2);
                    let field: Vec<[f32; 2]> = if style == 9 {
                        (0..gw * gh)
                            .map(|k| {
                                let (x, y) = ((k % gw) as f32 * 4.0, (k / gw) as f32 * 4.0);
                                [noise.fbm(x / wl, y / wl, 0.3, 3.0, 0.5), noise.fbm(x / wl, y / wl, 7.7, 3.0, 0.5)]
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let field_at = |x: f32, y: f32| -> [f32; 2] {
                        let (fx, fy) = ((x / 4.0).min((gw - 1) as f32 - 1e-3), (y / 4.0).min((gh - 1) as f32 - 1e-3));
                        let (ix, iy) = (fx as usize, fy as usize);
                        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                        let g = |a: usize, b: usize| field.get(b * gw + a).copied().unwrap_or([0.0; 2]);
                        let (p00, p10, p01, p11) = (g(ix, iy), g(ix + 1, iy), g(ix, iy + 1), g(ix + 1, iy + 1));
                        [0, 1].map(|c| (p00[c] * (1.0 - tx) + p10[c] * tx) * (1.0 - ty) + (p01[c] * (1.0 - tx) + p11[c] * tx) * ty)
                    };
                    let mut o = vec![[0.0f32; 4]; w * h];
                    majestic_core::par::rows(&mut o, w, |y0, band| {
                        for (i, px) in band.iter_mut().enumerate() {
                            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                            let (dx, dy) = (x - cx, y - cy);
                            let q = match style {
                                6 => [x + e * amount * 0.5 * sin_turns(y / wl + pr), y],
                                7 => {
                                    let r = (dx * dx + dy * dy).sqrt();
                                    let turn = e * 0.6 * (1.0 - (r / (diag * 0.6)).min(1.0)).powi(2);
                                    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                                    [cx + dx * cs - dy * sn, cy + dx * sn + dy * cs]
                                }
                                8 => {
                                    let r = (dx * dx + dy * dy).sqrt().max(1e-3);
                                    let k = e * amount * 0.3 * sin_turns(r / wl - pr * 2.0) / r;
                                    [x + dx * k, y + dy * k]
                                }
                                9 => {
                                    let [a, b] = field_at(x, y);
                                    [x + a * e * amount, y + b * e * amount]
                                }
                                11 => {
                                    // Bubbles: each Amount-size cell swells like a lens.
                                    let cell = amount.max(4.0);
                                    let (gx, gy) = ((x / cell).floor(), (y / cell).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32, seed);
                                    let (bx, by) = ((gx + 0.5) * cell, (gy + 0.5) * cell);
                                    let r = cell * (0.35 + 0.15 * unit(hh));
                                    let d = ((x - bx).powi(2) + (y - by).powi(2)).sqrt() / r;
                                    if d < 1.0 {
                                        let k = 1.0 - e * 0.8 * (1.0 - d * d);
                                        [bx + (x - bx) * k, by + (y - by) * k]
                                    } else {
                                        [x, y]
                                    }
                                }
                                13 => {
                                    // Digital damage: blocks jump and tear, more and more of them.
                                    let block = (amount * 0.5).max(4.0);
                                    let (gx, gy) = ((x / (block * 2.0)).floor(), (y / block).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32 ^ fr, seed);
                                    if unit(hh) < e {
                                        [x + (unit(hash32(hh)) - 0.5) * 4.0 * block, y + (unit(hash32(hh ^ 7)) - 0.5) * block]
                                    } else {
                                        [x, y]
                                    }
                                }
                                14 => {
                                    // Pixel mosh: each block smears along its own direction,
                                    // further as it goes.
                                    let block = amount.max(8.0);
                                    let (gx, gy) = ((x / block).floor(), (y / block).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32, seed);
                                    let a = unit(hh) * std::f32::consts::TAU;
                                    let len = e * e * amount * 3.0 * (0.3 + unit(hash32(hh)));
                                    let k = ((x - gx * block) + (y - gy * block)) / (2.0 * block);
                                    [x - a.cos() * len * k, y - a.sin() * len * k]
                                }
                                16 => {
                                    let hh = hash2((i % w) as u32, (y0 + i / w) as u32, seed ^ 0xd1ff);
                                    let r = e * amount * unit(hash32(hh)).sqrt();
                                    let a = unit(hh);
                                    [x + r * sin_turns(a + 0.25), y + r * sin_turns(a)]
                                }
                                _ => [x + shake[0], y + shake[1]],
                            };
                            *px = pad.at(q[0], q[1]);
                        }
                    });
                    o
                }
            };
            for (px, q) in frame.pixels.iter_mut().zip(&out) {
                *px = q.map(|v| if v.is_finite() { v * op } else { 0.0 });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
