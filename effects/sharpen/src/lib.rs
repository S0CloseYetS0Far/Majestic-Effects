//! # M_Sharpen
//!
//! * **Unsharp Mask**: the darkroom and print-shop sharpener. The picture minus a blurred copy
//!   (σ = *Radius* / 2) is the fine detail; *Amount* of it is added back:
//!   `out = in + Amount · (in − blur(in))`. *Threshold* leaves differences in brightness smaller
//!   than it alone (with a soft knee), so flat areas and grain aren't sharpened.
//! * **Median**: each pixel becomes the pixel of median brightness in its 3 × 3 neighbourhood
//!   (5 × 5: a median of 5 along the row, then of 5 down the column, the usual fast separable
//!   approximation) (a "luma-guided" median: the whole pixel of the middle brightness is taken,
//!   so colours stay real colours). It removes specks, dust and salt-and-pepper noise while
//!   keeping edges sharp, unlike a blur.
//! * **Band Pass**: the difference of two blurs (σ = *Fine* / 2 and *Coarse* / 2) keeps only
//!   the detail between those two sizes, shown as relief on mid grey (`½ + Gain · band`): for
//!   texture, frequency separation and pattern finding.
//!
//! Unsharp Mask can weigh the detail by size (*Tiny*, *Small*, *Medium*, *Large Details*) and
//! sharpen brightness, colour and each channel by different amounts. Median also has a free
//! *Radius* size (*Height* stretches it) and can work on each channel by itself. Band Pass can
//! keep the colour and sit on any grey (*Band Level*).
//!
//! * **Grain Remove**: brightness and colour grain smoothed by their own amounts over *Grain
//!   Smooth*, except where the picture changes across *Grain Edge Width* by more than the
//!   threshold; *Grain Show* = Edges displays what is left alone.
//!
//! Edges repeat past the frame; alpha is kept (except where Median moves pixels). *Mix* blends.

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
use majestic_core::blur::gaussian_edges;
use majestic_core::color::LUMA_709;
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, join, popup, slider};
use majestic_core::sample::Edge;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const MODES: &[&str] = &["Unsharp Mask", "Median", "Band Pass", "Grain Remove"];

const OWN: &[ParamDef] = &[
    popup("mode", "Filter", MODES, 0),
    slider("amount", "Amount %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("radius", "Radius", 2.0, 0.1, 500.0, 0.2, 20.0, 1),
    slider("threshold", "Threshold %", 0.0, 0.0, 100.0, 0.0, 20.0, 1),
    popup("window", "Median Size", &["3 x 3", "5 x 5", "Radius"], 0),
    slider("fine", "Band: Fine", 2.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("coarse", "Band: Coarse", 20.0, 0.1, 2000.0, 1.0, 200.0, 1),
    slider("gain", "Band: Gain %", 400.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("tiny", "Tiny Details %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("small", "Small Details %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("medium", "Medium Details %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("large", "Large Details %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("lumaAmount", "Sharpen Brightness %", 100.0, -400.0, 400.0, 0.0, 200.0, 0),
    slider("chromaAmount", "Sharpen Color %", 100.0, -400.0, 400.0, 0.0, 200.0, 0),
    slider("redAmount", "Sharpen Red %", 100.0, -400.0, 400.0, 0.0, 200.0, 0),
    slider("greenAmount", "Sharpen Green %", 100.0, -400.0, 400.0, 0.0, 200.0, 0),
    slider("blueAmount", "Sharpen Blue %", 100.0, -400.0, 400.0, 0.0, 200.0, 0),
    slider("medianRadius", "Median Radius", 4.0, 0.0, 100.0, 1.0, 20.0, 1),
    slider("medianHeight", "Median Height %", 100.0, 0.0, 500.0, 0.0, 200.0, 0),
    popup("medianBy", "Median By", &["Brightness", "Each Channel"], 0),
    popup("bandColor", "Band Color", &["Grey", "Color"], 0),
    slider("bandLevel", "Band Level %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[
    // Median by Each Channel: each channel's window relative to the median size.
    slider("medianRed", "Median Red %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("medianGreen", "Median Green %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("medianBlue", "Median Blue %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("medianAlpha", "Median Alpha %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    // Grain Remove.
    slider("grainSmooth", "Grain Smooth", 4.0, 0.0, 200.0, 0.0, 20.0, 1),
    slider("grainLuma", "Grain Smooth Brightness %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("grainChroma", "Grain Smooth Color %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("grainWidth", "Grain Edge Width", 3.0, 0.0, 100.0, 0.0, 20.0, 1),
    slider("grainScale", "Grain Edge Scale %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("grainThreshold", "Grain Edge Threshold %", 10.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("grainShow", "Grain Show", &["Result", "Edges"], 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.sharpen",
    name: "M_Sharpen",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Unsharp-mask sharpening with threshold, a luma-guided median that removes specks, and a band-pass detail filter.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(p: &Px) -> f32 {
    LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]
}

/// The pixel of median brightness among (`x`, `y`)'s neighbours within `r` (edges repeated),
/// with `lum` the picture's brightness, worked out once.
pub fn median_at(img: &Image, lum: &[f32], x: usize, y: usize, r: usize) -> Px {
    let (w, h) = (img.width, img.height);
    let mut win: [(f32, u32); 25] = [(0.0, 0); 25];
    let mut n = 0;
    for dy in 0..=2 * r {
        let yy = (y + dy).saturating_sub(r).min(h - 1);
        for dx in 0..=2 * r {
            let xx = (x + dx).saturating_sub(r).min(w - 1);
            let i = yy * w + xx;
            if let (Some(l), Some(slot)) = (lum.get(i), win.get_mut(n)) {
                *slot = (*l, i as u32);
                n += 1;
            }
        }
    }
    if n == 0 {
        return [0.0; 4];
    }
    // Linear-time selection of the middle element.
    let used = &mut win[..n];
    let (_, mid, _) = used.select_nth_unstable_by(n / 2, |a, b| a.0.total_cmp(&b.0));
    img.data.get(mid.1 as usize).copied().unwrap_or([0.0; 4])
}

/// Each pixel replaced by the pixel of median brightness among the 5 around it along the row
/// (`along_rows`) or the column (edges repeated).
pub fn separable_median(img: &Image, lum: &[f32], along_rows: bool) -> Image {
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(w, h);
    majestic_core::par::rows(&mut out.data, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let mut win = [(0.0f32, 0usize); 5];
            for (k, slot) in win.iter_mut().enumerate() {
                let j = if along_rows {
                    y * w + (x + k).saturating_sub(2).min(w - 1)
                } else {
                    (y + k).saturating_sub(2).min(h - 1) * w + x
                };
                *slot = (lum.get(j).copied().unwrap_or(0.0), j);
            }
            // Sort 5 by insertion (10 comparisons at most).
            for a in 1..5 {
                let mut b = a;
                while b > 0 && win[b - 1].0 > win[b].0 {
                    win.swap(b - 1, b);
                    b -= 1;
                }
            }
            *o = img.data.get(win[2].1).copied().unwrap_or([0.0; 4]);
        }
    });
    out
}

/// Each pixel (or each of its channels) replaced by the median of the `2r + 1` around it along
/// the row or the column (edges repeated). `radii` are per channel; brightness uses the first.
fn long_median(img: &Image, radii: [usize; 4], along_rows: bool, each: bool) -> Image {
    let (w, h) = (img.width, img.height);
    let most = if each { radii.iter().copied().max().unwrap_or(0) } else { radii[0] };
    if most == 0 || w == 0 || h == 0 {
        return img.clone();
    }
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        let mut win: Vec<(f32, usize)> = Vec::with_capacity(2 * most + 1);
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let mut middle = |r: usize, value: &dyn Fn(&Px) -> f32| -> Px {
                let at = |k: usize| if along_rows { y * w + (x + k).saturating_sub(r).min(w - 1) } else { (y + k).saturating_sub(r).min(h - 1) * w + x };
                win.clear();
                win.extend((0..=2 * r).filter_map(|k| img.data.get(at(k)).map(|q| (value(q), at(k)))));
                let n = win.len() / 2;
                let (_, mid, _) = win.select_nth_unstable_by(n, |a, b| a.0.total_cmp(&b.0));
                img.data.get(mid.1).copied().unwrap_or([0.0; 4])
            };
            *o = if each { [0, 1, 2, 3].map(|c| middle(radii[c], &|q: &Px| q[c])[c]) } else { middle(radii[0], &|q: &Px| luma(q)) };
        }
    });
    out
}

/// Smooths brightness and colour grain apart, leaving alone what stands out across *Edge Width*.
fn grain_remove(frame: &mut Frame, src: &Image, p: &Params, s: f64, mix: f32) {
    let (w, h) = (src.width, src.height);
    let fin = |id: &str, d: f64| {
        let v = p.f(id);
        if v.is_finite() { v } else { d }
    };
    let pct = |id: &str, d: f64| (fin(id, d).clamp(0.0, 1000.0) / 100.0) as f32;
    let smooth = fin("grainSmooth", 4.0).clamp(0.0, 200.0) * s / 2.0;
    let width = fin("grainWidth", 3.0).clamp(0.0, 100.0) * s;
    let (sl, sc) = (pct("grainLuma", 50.0).min(1.0), pct("grainChroma", 100.0).min(1.0));
    let (gain, thr) = (pct("grainScale", 100.0), pct("grainThreshold", 10.0).min(1.0));
    let soft = gaussian_edges(src, smooth, smooth, Edge::Repeat);
    // Edges are read from a copy with the grain already blurred away.
    let pre = gaussian_edges(src, width / 2.0, width / 2.0, Edge::Repeat);
    let step = (width.round() as usize).max(1);
    let lum: Vec<f32> = par::map(w * h, |i| luma(&pre.data[i]));
    let edges = p.e("grainShow") == 1;
    par::each(frame.pixels, |i, px| {
        let (x, y) = (i % w, i / w);
        let gx = lum[y * w + (x + step).min(w - 1)] - lum[y * w + x.saturating_sub(step)];
        let gy = lum[(y + step).min(h - 1) * w + x] - lum[y.saturating_sub(step) * w + x];
        let before = *px;
        let q = soft.data[i];
        // Where smoothing would move even the grain-free picture there is something to keep: no
        // halo beside an edge and no thin lines lost, however wide the smoothing.
        let moved = (luma(&q) - lum[i]).abs() * 2.0;
        let k = ((gx.hypot(gy).max(moved) * gain - thr) / (thr * 0.5 + 0.02)).clamp(0.0, 1.0);
        let d = [0, 1, 2].map(|c| q[c] - before[c]);
        let dl = LUMA_709[0] * d[0] + LUMA_709[1] * d[1] + LUMA_709[2] * d[2];
        for c in 0..3 {
            let v = if edges { k * before[3] } else { (before[c] + (dl * sl + (d[c] - dl) * sc) * (1.0 - k)).max(0.0) };
            let v = before[c] + (v - before[c]) * mix;
            px[c] = if v.is_finite() { v } else { 0.0 };
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let src = Image::from_pixels(w, h, frame.pixels);
    let mode = p.e("mode");
    match mode {
        1 if p.e("window") == 2 || p.e("medianBy") == 1 => {
            let base = match p.e("window") {
                0 => 1.0,
                1 => 2.0,
                _ => (fin(p.f("medianRadius"), 4.0).clamp(0.0, 100.0) * s).min(100.0),
            };
            let tall = base * fin(p.f("medianHeight"), 100.0).clamp(0.0, 500.0) / 100.0;
            let tall = if p.e("window") == 2 { tall } else { base };
            let each = p.e("medianBy") == 1;
            let size = ["medianRed", "medianGreen", "medianBlue", "medianAlpha"].map(|id| fin(p.f(id), 100.0).clamp(0.0, 200.0) / 100.0);
            let radii = |r: f64| if each { size.map(|k| (r * k).min(100.0).round() as usize) } else { [r.round() as usize; 4] };
            let rows = long_median(&src, radii(base), true, each);
            let both = long_median(&rows, radii(tall.min(100.0)), false, each);
            par::each(frame.pixels, |i, px| {
                for c in 0..4 {
                    px[c] += (both.data[i][c] - px[c]) * mix;
                }
            });
        }
        1 => {
            let lum: Vec<f32> = par::map(w * h, |i| luma(&src.data[i]));
            if p.e("window") == 1 {
                // 5 × 5 as a separable median: 5 along the row, then 5 down the column (a
                // well-known close approximation, at a fraction of the cost).
                let rows = separable_median(&src, &lum, true);
                let rl: Vec<f32> = par::map(w * h, |i| luma(&rows.data[i]));
                let both = separable_median(&rows, &rl, false);
                par::each(frame.pixels, |i, px| {
                    for c in 0..4 {
                        px[c] += (both.data[i][c] - px[c]) * mix;
                    }
                });
                return Ok(());
            }
            par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let m = median_at(&src, &lum, i % w, y0 + i / w, 1);
                    for c in 0..4 {
                        px[c] += (m[c] - px[c]) * mix;
                    }
                }
            });
        }
        2 => {
            let fine = fin(p.f("fine"), 2.0).max(0.0) * s / 2.0;
            let coarse = fin(p.f("coarse"), 20.0).max(0.1) * s / 2.0;
            let gain = (fin(p.f("gain"), 400.0).max(0.0) / 100.0) as f32;
            let a = if fine > 0.0 { gaussian_edges(&src, fine, fine, Edge::Repeat) } else { src.clone() };
            let b = gaussian_edges(&src, coarse, coarse, Edge::Repeat);
            let colour = p.e("bandColor") == 1;
            let level = (fin(p.f("bandLevel"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
            par::each(frame.pixels, |i, px| {
                let grey = luma(&a.data[i]) - luma(&b.data[i]);
                let alpha = px[3];
                for (c, q) in px.iter_mut().take(3).enumerate() {
                    let band = if colour { a.data[i][c] - b.data[i][c] } else { grey };
                    let v = (level + band * gain).clamp(0.0, 1.0) * alpha;
                    *q += (v - *q) * mix;
                }
            });
        }
        3 => grain_remove(frame, &src, p, s, mix),
        _ => {
            let amount = (fin(p.f("amount"), 100.0).max(0.0) / 100.0) as f32;
            let sigma = fin(p.f("radius"), 2.0).max(0.1) * s / 2.0;
            if amount <= 0.0 {
                return Ok(());
            }
            let thr = (fin(p.f("threshold"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
            let b = gaussian_edges(&src, sigma, sigma, Edge::Repeat);
            let pct = |id: &str| (fin(p.f(id), 100.0).clamp(-400.0, 1000.0) / 100.0) as f32;
            // Detail by size: finer and coarser blurs than the radius, only when asked.
            let sizes = [pct("tiny"), pct("small"), pct("medium"), pct("large")];
            let bands = (sizes != [1.0; 4]).then(|| [0.25, 0.5, 2.0].map(|k| gaussian_edges(&src, sigma * k, sigma * k, Edge::Repeat)));
            let (la, ca) = (pct("lumaAmount"), pct("chromaAmount"));
            let rgb = [pct("redAmount"), pct("greenAmount"), pct("blueAmount")];
            let weighed = la != 1.0 || ca != 1.0 || rgb != [1.0; 3];
            if bands.is_none() && !weighed {
                par::each(frame.pixels, |i, px| {
                    let q = &b.data[i];
                    let d = luma(px) - luma(q);
                    // Soft threshold: full strength from twice the threshold up.
                    let k = if thr > 0.0 { ((d.abs() - thr) / thr).clamp(0.0, 1.0) } else { 1.0 };
                    for c in 0..3 {
                        let sharp = (px[c] + amount * k * (px[c] - q[c])).max(0.0);
                        let v = px[c] + (sharp - px[c]) * mix;
                        px[c] = if v.is_finite() { v } else { 0.0 };
                    }
                });
                return Ok(());
            }
            par::each(frame.pixels, |i, px| {
                let q = &b.data[i];
                let mut detail = [px[0] - q[0], px[1] - q[1], px[2] - q[2]];
                if let Some([g0, g1, g3]) = &bands {
                    let (g0, g1, g3) = (g0.data[i], g1.data[i], g3.data[i]);
                    for c in 0..3 {
                        detail[c] += (sizes[0] - 1.0) * (px[c] - g0[c])
                            + (sizes[1] - 1.0) * (g0[c] - g1[c])
                            + (sizes[2] - 1.0) * (g1[c] - q[c])
                            + (sizes[3] - 1.0) * (q[c] - g3[c]);
                    }
                }
                let d = LUMA_709[0] * detail[0] + LUMA_709[1] * detail[1] + LUMA_709[2] * detail[2];
                // Soft threshold: full strength from twice the threshold up.
                let k = if thr > 0.0 { ((d.abs() - thr) / thr).clamp(0.0, 1.0) } else { 1.0 };
                if weighed {
                    detail = [0, 1, 2].map(|c| (d * la + (detail[c] - d) * ca) * rgb[c]);
                }
                for c in 0..3 {
                    let sharp = (px[c] + amount * k * detail[c]).max(0.0);
                    let v = px[c] + (sharp - px[c]) * mix;
                    px[c] = if v.is_finite() { v } else { 0.0 };
                }
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
