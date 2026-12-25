//! # M_EdgeBlur
//!
//! * **Edge-Aware Blur**: smooths flat areas and keeps edges sharp, with the **guided filter**
//!   (He, Sun and Tang, 2010) guided by the picture's own brightness `I`: in every window of
//!   radius *Radius* each channel is modelled as `a·I + b`, with
//!   `a = cov(I, p) / (var(I) + ε)` and `b = mean(p) − a·mean(I)`; the per-window `a` and `b`
//!   are averaged and applied. Where `var(I) ≫ ε` (an edge) `a ≈ 1` and the detail stays;
//!   where `var(I) ≪ ε` (flat) `a ≈ 0` and the pixel becomes the window mean. *Edge Keeping*
//!   sets `ε` (as a brightness difference: 10 % means steps below about 0.1 get smoothed).
//!   Every mean is a box mean from running sums, so the radius costs nothing extra. Good for
//!   skin, noise and compression mush (a beauty pass).
//! * **Edge Blur**: the opposite: only the edges are blurred (by *Radius*), found with a Sobel
//!   filter, to soften harsh outlines, aliasing and over-sharpened footage.
//! * **Deband**: a gentle edge-aware smoothing tuned to the tiny steps of banded gradients
//!   (skies, vignettes), followed by a ±½-level triangular dither (*Dither* %) so the bands
//!   don't come back when the result is saved at 8 bits.
//!
//! * **Skin Smooth**: the edge-aware blur only where the colour is near *Skin Color* (within
//!   *Skin Range*, judged on colour more than brightness), with *Keep Texture* giving back some
//!   of the fine detail.
//!
//! *Width X* / *Width Y* stretch the radius. In Edge Blur, *Edge Threshold* ignores faint edges,
//! *Edge Strength* scales what is found and *Edge Width* widens the blurred band around it.
//! *Smooth Luma* and *Smooth Chroma* say how much of the change reaches brightness and colour
//! (grain removal that keeps one of them). *Show* = Matte displays where the effect works.
//!
//! *Amount* blends with the original. Alpha is kept.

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
use majestic_core::fill::{LSB_8, tpdf};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, join, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, par};
use std::sync::Mutex;

pub const MODES: &[&str] = &["Edge-Aware Blur", "Edge Blur", "Deband", "Skin Smooth"];

const OWN: &[ParamDef] = &[
    popup("mode", "Filter", MODES, 0),
    slider("radius", "Radius", 8.0, 1.0, 200.0, 1.0, 40.0, 1),
    slider("keep", "Edge Keeping %", 10.0, 0.1, 100.0, 0.5, 40.0, 1),
    slider("dither", "Dither %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("widthX", "Width X %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("widthY", "Width Y %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("edgeThreshold", "Edge Threshold %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("edgeStrength", "Edge Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("edgeWidth", "Edge Width", 0.0, 0.0, 200.0, 0.0, 30.0, 1),
    slider("smoothLuma", "Smooth Luma %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("smoothChroma", "Smooth Chroma %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    color("skinColor", "Skin Color", [0.749, 0.498, 0.345, 1.0]),
    slider("skinRange", "Skin Range %", 40.0, 1.0, 200.0, 1.0, 100.0, 0),
    slider("texture", "Keep Texture %", 30.0, 0.0, 200.0, 0.0, 100.0, 0),
    popup("show", "Show", &["Result", "Matte"], 0),
    // Edge Blur: the layer's outline counts as an edge too.
    checkbox("alphaEdges", "Use Alpha Edges", false),
    // Skin Smooth.
    slider("shine", "Reduce Shine %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("shineThreshold", "Shine Threshold %", 90.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("shadows", "Soften Shadows %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("shadowThreshold", "Shadow Threshold %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.edgeblur",
    name: "M_EdgeBlur",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Edge-aware blur (guided filter) for smoothing skin and noise, blur of the edges only, and debanding with dither.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Mean over the `(2r + 1)²` window centred on each value (edges repeated), separable running
/// sums.
pub fn box_mean<const N: usize>(v: &[[f32; N]], w: usize, h: usize, r: usize) -> Vec<[f32; N]> {
    box_mean_xy(v, w, h, r, r)
}

/// [`box_mean`] over `(2·rx + 1) × (2·ry + 1)`.
pub fn box_mean_xy<const N: usize>(v: &[[f32; N]], w: usize, h: usize, rx: usize, ry: usize) -> Vec<[f32; N]> {
    box_mean_into(v.to_vec(), w, h, rx, ry)
}

/// [`box_mean_xy`] that gives up `v`: the result is made in its place (a buffer less).
fn box_mean_into<const N: usize>(mut v: Vec<[f32; N]>, w: usize, h: usize, rx: usize, ry: usize) -> Vec<[f32; N]> {
    let n = (2 * rx + 1) as f64;
    let at = |src: &[[f32; N]], x: isize, y: isize| -> [f32; N] {
        let (x, y) = (x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize);
        src.get(y * w + x).copied().unwrap_or([0.0; N])
    };
    let ri = rx as isize;
    let mut rows = vec![[0.0f32; N]; w * h];
    par::rows(&mut rows, w, |y0, band| {
        for (dy, row) in band.chunks_exact_mut(w).enumerate() {
            let y = (y0 + dy) as isize;
            let mut acc = [0.0f64; N];
            for x in -ri..=ri {
                let q = at(&v, x, y);
                for c in 0..N {
                    acc[c] += f64::from(q[c]);
                }
            }
            for (x, o) in row.iter_mut().enumerate() {
                let x = x as isize;
                *o = acc.map(|a| (a / n) as f32);
                let (add, sub) = (at(&v, x + ri + 1, y), at(&v, x - ri, y));
                for c in 0..N {
                    acc[c] += f64::from(add[c]) - f64::from(sub[c]);
                }
            }
        }
    });
    // The column pass, a block of columns per job, walked row by row.
    let n = (2 * ry + 1) as f64;
    let ri = ry as isize;
    let blocks = if par::threads() > 1 { (par::threads() * 2).min(w) } else { 1 };
    let per = w.div_ceil(blocks.max(1)).max(1);
    // Each block's slice of every output row (only its own job locks it).
    let mut parts: Vec<Vec<&mut [[f32; N]]>> = (0..w.div_ceil(per)).map(|_| Vec::with_capacity(h)).collect();
    for row in v.chunks_mut(w.max(1)) {
        for (part, s) in parts.iter_mut().zip(row.chunks_mut(per)) {
            part.push(s);
        }
    }
    let parts: Vec<_> = parts.into_iter().map(Mutex::new).collect();
    par::jobs(parts.len(), |j| {
        let mut dst = parts[j].lock().unwrap_or_else(|e| e.into_inner());
        let (x0, x1) = (j * per, ((j + 1) * per).min(w));
        let row = |y: isize| {
            let y = y.clamp(0, h as isize - 1) as usize;
            rows.get(y * w + x0..y * w + x1).unwrap_or_default()
        };
        let mut acc = vec![[0.0f64; N]; x1 - x0];
        for y in -ri..=ri {
            for (acc, q) in acc.iter_mut().zip(row(y)) {
                for c in 0..N {
                    acc[c] += f64::from(q[c]);
                }
            }
        }
        for (y, out) in dst.iter_mut().enumerate() {
            for (o, acc) in out.iter_mut().zip(&acc) {
                *o = acc.map(|a| (a / n) as f32);
            }
            let y = y as isize;
            for ((acc, add), sub) in acc.iter_mut().zip(row(y + ri + 1)).zip(row(y - ri)) {
                for c in 0..N {
                    acc[c] += f64::from(add[c]) - f64::from(sub[c]);
                }
            }
        }
    });
    drop(parts);
    v
}

/// The guided filter of straight colours `c` guided by their luma, radius `r`, `eps`.
pub fn guided(c: &[[f32; 3]], w: usize, h: usize, r: usize, eps: f32) -> Vec<[f32; 3]> {
    guided_xy(c, w, h, [r, r], eps)
}

/// [`guided`] over windows of radius `r = [across, down]`.
pub fn guided_xy(c: &[[f32; 3]], w: usize, h: usize, r: [usize; 2], eps: f32) -> Vec<[f32; 3]> {
    let lum = |p: &[f32; 3]| LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2];
    // I, I², p0..2, I·p0..2
    let stats: Vec<[f32; 8]> = par::map(c.len(), |j| {
        let p = &c[j];
        let i = lum(p);
        [i, i * i, p[0], p[1], p[2], i * p[0], i * p[1], i * p[2]]
    });
    let m = box_mean_into(stats, w, h, r[0], r[1]);
    let ab: Vec<[f32; 6]> = par::map(m.len(), |j| {
        let s = &m[j];
        let var = (s[1] - s[0] * s[0]).max(0.0);
        let mut o = [0.0f32; 6];
        for k in 0..3 {
            let cov = s[5 + k] - s[0] * s[2 + k];
            let a = cov / (var + eps);
            o[k] = a;
            o[3 + k] = s[2 + k] - a * s[0];
        }
        o
    });
    drop(m);
    let mab = box_mean_into(ab, w, h, r[0], r[1]);
    par::map(c.len().min(mab.len()), |j| {
        let (i, q) = (lum(&c[j]), &mab[j]);
        [0, 1, 2].map(|k| q[k] * i + q[3 + k])
    })
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || amount <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let r = (fin(p.f("radius"), 8.0).clamp(1.0, 200.0) * s).round().max(1.0);
    let pct = |id: &str, d: f64| (fin(p.f(id), d) / 100.0) as f32;
    let [wx, wy] = [pct("widthX", 100.0), pct("widthY", 100.0)].map(|v| v.clamp(0.0, 10.0));
    let radii = [wx, wy].map(|k| (r * f64::from(k)).round() as usize);
    let half = [wx, wy].map(|k| ((r / 2.0).floor().max(1.0) * f64::from(k)).round() as usize);
    let keep = (fin(p.f("keep"), 10.0).clamp(0.1, 100.0) / 100.0) as f32;
    let px = &*frame.pixels;
    let col: Vec<[f32; 3]> = par::map(px.len(), |i| {
        let p = px[i];
        if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }
    });
    let lum_of = |c: [f32; 3]| LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2];
    let mode = p.e("mode");
    // Where the effect works (Edge Blur and Skin Smooth).
    let mut matte: Option<Vec<f32>> = None;
    let mut out: Vec<[f32; 3]> = match mode {
        1 => {
            let lum: Vec<f32> = par::map(col.len(), |i| lum_of(col[i]));
            let once = box_mean_xy(&col, w, h, half[0], half[1]);
            let blurred = box_mean_xy(&once, w, h, half[0], half[1]);
            let l = |x: isize, y: isize| lum.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
            let thr = pct("edgeThreshold", 0.0).clamp(0.0, 1.0);
            let strength = pct("edgeStrength", 100.0).clamp(0.0, 20.0);
            let alpha_edges = p.b("alphaEdges");
            let mut edge: Vec<f32> = par::map(w * h, |i| {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                let gx = l(x + 1, y) - l(x - 1, y);
                let gy = l(x, y + 1) - l(x, y - 1);
                let mut g = (gx * gx + gy * gy).sqrt();
                if alpha_edges {
                    let a = |x: isize, y: isize| px[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize][3];
                    g = g.max((a(x + 1, y) - a(x - 1, y)).hypot(a(x, y + 1) - a(x, y - 1)));
                }
                (((g - thr).max(0.0) / (keep + 0.02)) * strength).clamp(0.0, 1.0)
            });
            let spread = (fin(p.f("edgeWidth"), 0.0).clamp(0.0, 200.0) * s).round() as usize;
            if spread > 0 {
                let one: Vec<[f32; 1]> = par::map(edge.len(), |i| [edge[i]]);
                let wide = box_mean(&one, w, h, spread);
                edge = par::map(edge.len(), |i| (wide[i][0] * (spread as f32 + 1.0)).min(1.0).max(edge[i]));
            }
            let done = par::map(w * h, |i| {
                let (a, b) = (col[i], blurred[i]);
                [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * edge[i])
            });
            matte = Some(edge);
            done
        }
        2 => {
            // Steps of a few 8-bit levels are smoothed; real edges are kept.
            let g = guided_xy(&col, w, h, radii, (keep * 0.1).powi(2));
            let d = pct("dither", 100.0).clamp(0.0, 4.0) * LSB_8;
            par::map(g.len(), |i| {
                let n = tpdf((i % w) as u32, (i / w) as u32, 0x0deb) * d;
                g[i].map(|v| v + n)
            })
        }
        3 => {
            let skin = p.color("skinColor");
            let skin = [skin[0], skin[1], skin[2]];
            let range = pct("skinRange", 40.0).clamp(0.01, 2.0);
            let sl = lum_of(skin);
            let mask: Vec<f32> = par::map(col.len(), |i| {
                let c = col[i];
                let l = lum_of(c);
                // Colour counts fully, brightness a third: skin in light and shade.
                let chroma: f32 = (0..3).map(|k| ((c[k] - l) - (skin[k] - sl)).powi(2)).sum::<f32>().sqrt();
                let d = (chroma * chroma + ((l - sl) / 3.0).powi(2)).sqrt();
                ((range - d) / (range * 0.5)).clamp(0.0, 1.0)
            });
            let g = guided_xy(&col, w, h, radii, keep * keep);
            let back = pct("texture", 30.0).clamp(0.0, 2.0);
            let fine = (back > 0.0).then(|| box_mean(&col, w, h, 1));
            let (shine, shine_at) = (pct("shine", 0.0).clamp(0.0, 1.0), pct("shineThreshold", 90.0));
            let (lift, lift_at) = (pct("shadows", 0.0).clamp(-1.0, 1.0), pct("shadowThreshold", 60.0));
            let done = par::map(col.len(), |i| {
                let c = col[i];
                let mut o = [0, 1, 2].map(|k| {
                    let detail = fine.as_ref().map_or(0.0, |f| (c[k] - f[i][k]) * back);
                    c[k] + (g[i][k] + detail - c[k]) * mask[i]
                });
                if shine > 0.0 || lift != 0.0 {
                    // Highlights are pulled down to the threshold, shadows up towards theirs.
                    let l = lum_of(o);
                    let d = ((lift_at - l).max(0.0) * lift - (l - shine_at).max(0.0) * shine) * mask[i];
                    o = o.map(|v| v + d);
                }
                o
            });
            matte = Some(mask);
            done
        }
        _ => guided_xy(&col, w, h, radii, keep * keep),
    };
    let (sl, sc) = (pct("smoothLuma", 100.0).clamp(0.0, 2.0), pct("smoothChroma", 100.0).clamp(0.0, 2.0));
    if sl != 1.0 || sc != 1.0 {
        par::each(&mut out, |i, o| {
            let c = col[i];
            let d = [0, 1, 2].map(|k| o[k] - c[k]);
            let dl = lum_of(d);
            *o = [0, 1, 2].map(|k| c[k] + dl * sl + (d[k] - dl) * sc);
        });
    }
    if p.e("show") == 1
        && let Some(m) = &matte
    {
        par::each(&mut out, |i, o| *o = [m[i]; 3]);
    }
    par::rows(frame.pixels, w, |y0, band| {
        for ((px, o), c) in band.iter_mut().zip(&out[y0 * w..]).zip(&col[y0 * w..]) {
            let a = px[3];
            for k in 0..3 {
                let v = c[k] + (o[k] - c[k]) * amount;
                px[k] = if v.is_finite() { v.max(0.0) * a } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
