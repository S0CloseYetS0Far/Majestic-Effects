//! # M_LightDissolve
//!
//! Dissolves through light (*Transition Completion* 0 % untouched, 100 % gone; key 100 → 0 %
//! to bring a layer in). The layer fades out over the middle of the transition
//! (`1 − smoothstep(0.35, 0.85, p)`) while light made from it peaks at the half-way point
//! (`k = sin²(πp) · Intensity`), so the cut hides in a burst of light. **Styles**:
//!
//! * **Glow**: the picture blurred at several sizes out to *Size* (the shared pyramid glow).
//! * **Glare** / **Glint** / **Rainbow Glint**: the bright parts throw 4- or 6-pointed star
//!   streaks *Size* long (rainbow-coloured along the spikes for Rainbow Glint).
//! * **Rays** / **Edge Rays**: light (or the picture's edges, Sobel) streaming out from
//!   *Center* (a radial blur gathering towards it).
//! * **Lens Flare**: a hot glow at *Center* with a chain of coloured rings along the line
//!   through the frame centre.
//! * **Light Leak**: warm coloured blooms washing over the frame.
//! * **Flashbulbs**: camera flashes popping at random places, more around the middle.
//! * **Zap**: lightning bolts crackling across the frame.
//! * **Film Burn**: the frame burns away in growing holes with glowing orange edges.
//!
//! Streaks, rays and flares are gathered on a quarter-size copy and scaled up. Light can spill
//! over transparent areas. The ends are exact.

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
use majestic_core::glow::{glow, layer_sigmas, layer_weights, levels};
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider};
use majestic_core::pyramid::{down_to, up2};
use majestic_core::sample::{Edge, Padded};
use majestic_core::transition::{PROGRESS, bump, keep, progress, threshold};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const STYLES: &[&str] = &[
    "Glow", "Glare", "Glint", "Rainbow Glint", "Rays", "Edge Rays", "Lens Flare", "Light Leak", "Flashbulbs", "Zap", "Film Burn",
];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 0),
    slider("intensity", "Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("size", "Size", 150.0, 1.0, 5000.0, 10.0, 600.0, 1),
    point("center", "Center", [0.3, 0.35]),
    color("tint", "Tint", [1.0, 0.85, 0.6, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lightdissolve",
    name: "M_LightDissolve",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Dissolves through light: glow, glare, glints, rays, edge rays, lens flare, light leak, flashbulbs, zap and film burn.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Layer opacity at progress `p`.
pub fn fade(p: f32) -> f32 {
    let t = ((p - 0.35) / 0.5).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Light strength at progress `p` (before Intensity): 0 at both ends, 1 half way.
pub fn burst(p: f32) -> f32 {
    let s = sin_turns(p.clamp(0.0, 1.0) * 0.5);
    s * s
}

fn spectrum(t: f32) -> [f32; 3] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|o| 0.5 + 0.5 * sin_turns(t * 0.8 + o + 0.25))
}

/// Upsample a quarter-size image back to `w × h`.
fn up_from_quarter(img: &Image, w: usize, h: usize) -> Image {
    up2(&up2(img, w.div_ceil(2), h.div_ceil(2)), w, h)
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
    let style = p.e("style").min(STYLES.len() - 1);
    let k = burst(pr) * (fin(p.f("intensity"), 100.0).max(0.0) / 100.0) as f32;
    let size = (fin(p.f("size"), 150.0).max(1.0) as f32 * s).max(1.0);
    let c = p.point("center", [w as f64, h as f64]);
    let (ccx, ccy) = (c[0] as f32, c[1] as f32);
    let tint = p.color("tint");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let fr = (fin(time, 0.0) * 24.0).floor() as i64 as u32;
    let (wf, hf) = (w as f32, h as f32);
    let op = fade(pr);

    // The light source: the picture's brighter parts (or its edges), premultiplied.
    let lumap = |q: &[f32; 4]| LUMA_709[0] * q[0] + LUMA_709[1] * q[1] + LUMA_709[2] * q[2];
    let base = Image {
        width: w,
        height: h,
        data: match style {
            5 => {
                let l: Vec<f32> = frame.pixels.iter().map(lumap).collect();
                let at = |x: isize, y: isize| l.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
                (0..w * h)
                    .map(|i| {
                        let (x, y) = ((i % w) as isize, (i / w) as isize);
                        let g = ((at(x + 1, y) - at(x - 1, y)).powi(2) + (at(x, y + 1) - at(x, y - 1)).powi(2)).sqrt() * 2.0;
                        [g * tint[0], g * tint[1], g * tint[2], 0.0]
                    })
                    .collect()
            }
            _ => frame
                .pixels
                .iter()
                .map(|q| {
                    let l = lumap(q);
                    let m = ((l - 0.3) / 0.7).clamp(0.0, 1.0);
                    [q[0] * m, q[1] * m, q[2] * m, 0.0]
                })
                .collect(),
        },
    };
    let quarter = || down_to(&down_to(&base, 1), 2);
    let light: Image = match style {
        0 => {
            let sig = layer_sigmas(f64::from(size), 4);
            let lv = levels(&sig, w, h);
            let mut g = glow(base.clone(), 0, &sig, &layer_weights(4, 0.9), &lv);
            for q in &mut g.data {
                for j in 0..3 {
                    q[j] *= tint[j] * 1.5;
                }
            }
            g
        }
        1..=3 => {
            let small = quarter();
            let (sw, sh) = (small.width, small.height);
            let spikes = if style == 1 { 4 } else { 6 };
            let len = size / 4.0;
            let n = len.ceil().clamp(4.0, 16.0) as usize;
            let src = Padded::new(&small, Edge::Transparent);
            let mut out = Image::new(sw, sh);
            for (i, o) in out.data.iter_mut().enumerate() {
                let (x, y) = ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 3];
                for sp in 0..spikes {
                    let t = 0.125 + sp as f32 / spikes as f32;
                    let d = [sin_turns(t), sin_turns(t + 0.25)];
                    for j in 1..=n {
                        let f = j as f32 / n as f32;
                        let wgt = (1.0 - f).powi(2) * 3.0 / n as f32;
                        let q = src.at(x - d[0] * len * f, y - d[1] * len * f);
                        let col = if style == 3 { spectrum(f) } else { [tint[0], tint[1], tint[2]] };
                        for c in 0..3 {
                            acc[c] += q[c] * wgt * col[c];
                        }
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            }
            let mut big = up_from_quarter(&out, w, h);
            // The glints sit on a soft glow.
            for (q, b) in big.data.iter_mut().zip(&base.data) {
                for c in 0..3 {
                    q[c] += b[c] * 0.5;
                }
            }
            big
        }
        4 | 5 => {
            let small = quarter();
            let (sw, sh) = (small.width, small.height);
            let (qx, qy) = (ccx / 4.0, ccy / 4.0);
            let n = 32;
            let src = Padded::new(&small, Edge::Transparent);
            let mut out = Image::new(sw, sh);
            let reach = (size / (wf.max(hf))).clamp(0.05, 1.0);
            for (i, o) in out.data.iter_mut().enumerate() {
                let (x, y) = ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 4];
                for j in 0..n {
                    // Gather towards the centre: light streams outwards from it.
                    let f = 1.0 - reach * j as f32 / n as f32;
                    let q = src.at(qx + (x - qx) * f, qy + (y - qy) * f);
                    for c in 0..3 {
                        acc[c] += q[c] / n as f32 * 2.0;
                    }
                }
                *o = acc;
            }
            let mut big = up_from_quarter(&out, w, h);
            if style == 4 {
                for q in &mut big.data {
                    for c in 0..3 {
                        q[c] *= tint[c];
                    }
                }
            }
            big
        }
        6 => {
            // Hot spot plus rings along the axis through the frame centre.
            let (fx, fy) = (wf / 2.0, hf / 2.0);
            let ring_pos = [-0.4f32, 0.3, 0.7, 1.2, 1.6];
            let ring_col = [[1.0, 0.5, 0.2], [0.3, 1.0, 0.5], [0.4, 0.6, 1.0], [1.0, 0.3, 0.8], [0.8, 0.8, 1.0]];
            let mut out = Image::new(w, h);
            for (i, o) in out.data.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let d0 = ((x - ccx).powi(2) + (y - ccy).powi(2)).sqrt() / size;
                let mut acc = [0.0f32; 3];
                let hot = (-d0 * d0 * 2.0).exp() * 2.0 + (-d0 * 0.6).exp() * 0.4;
                for c in 0..3 {
                    acc[c] += hot * tint[c];
                }
                for (r, (t, col)) in ring_pos.iter().zip(&ring_col).enumerate() {
                    let (rx, ry) = (ccx + (fx - ccx) * 2.0 * t, ccy + (fy - ccy) * 2.0 * t);
                    let rr = size * (0.15 + 0.1 * r as f32);
                    let d = ((x - rx).powi(2) + (y - ry).powi(2)).sqrt() / rr;
                    let ring = bump((d - 0.85) / 0.15) * 0.35 + if d < 1.0 { 0.08 } else { 0.0 };
                    for c in 0..3 {
                        acc[c] += ring * col[c];
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            }
            out
        }
        7 => {
            let g = Gradient::new(seed);
            let t = pr * 2.0;
            let blobs: Vec<([f32; 2], f32, [f32; 3])> = (0..4u32)
                .map(|i| {
                    let z = i as f32 * 9.7;
                    let u = (0.5 + g.fbm(t + z, 0.3, z, 2.0, 0.5) * 1.2).clamp(-0.2, 1.2);
                    let v = (0.5 + g.fbm(t + z, 5.1, z, 2.0, 0.5) * 1.2).clamp(-0.2, 1.2);
                    let col = [[1.0, 0.45, 0.1], [1.0, 0.2, 0.35], [1.0, 0.85, 0.4], [0.9, 0.6, 0.2]][i as usize];
                    ([u * wf, v * hf], size * (1.2 + 0.6 * unit(hash2(i, 3, seed))), col)
                })
                .collect();
            let mut out = Image::new(w, h);
            for (i, o) in out.data.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut acc = [0.0f32; 3];
                for (bc, r, col) in &blobs {
                    let d2 = ((x - bc[0]).powi(2) + (y - bc[1]).powi(2)) / (r * r);
                    let f = (-d2).exp() * 1.4;
                    for c in 0..3 {
                        acc[c] += f * col[c];
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            }
            out
        }
        8 => {
            let n_flash = 3;
            let mut out = Image::new(w, h);
            let flashes: Vec<([f32; 2], f32)> = (0..n_flash)
                .filter_map(|i| {
                    let hh = hash2(fr, i, seed);
                    (unit(hh) < 0.35 + 0.5 * burst(pr)).then(|| ([unit(hash32(hh)) * wf, unit(hash32(hh ^ 5)) * hf], 0.5 + unit(hash32(hh ^ 9))))
                })
                .collect();
            for (i, o) in out.data.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut v = 0.0f32;
                for (fc, st) in &flashes {
                    let d2 = ((x - fc[0]).powi(2) + (y - fc[1]).powi(2)) / (size * size);
                    v += st * ((-d2 * 3.0).exp() * 2.5 + (-d2 * 0.3).exp() * 0.5);
                }
                *o = [v * tint[0], v * tint[1], v * tint[2], 0.0];
            }
            out
        }
        9 => {
            // A few bolts across the frame, redrawn every frame.
            let mut core = vec![0.0f32; w * h];
            let bolts = 1 + (burst(pr) * 3.0) as u32;
            for b in 0..bolts {
                let hh = hash2(fr, b, seed ^ 0x2a9);
                let a = [unit(hh) * wf, 0.0];
                let z = [unit(hash32(hh)) * wf, hf];
                let mut pts = vec![a, z];
                let mut hs = hh;
                for _ in 0..7 {
                    let mut next = Vec::with_capacity(pts.len() * 2);
                    for pair in pts.windows(2) {
                        let (p0, p1) = (pair[0], pair[1]);
                        hs = hash32(hs);
                        let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
                        let len = (dx * dx + dy * dy).sqrt().max(1e-3);
                        let off = (unit(hs) - 0.5) * 0.4 * len;
                        next.push(p0);
                        next.push([(p0[0] + p1[0]) / 2.0 - dy / len * off, (p0[1] + p1[1]) / 2.0 + dx / len * off]);
                    }
                    next.push(z);
                    pts = next;
                }
                for pair in pts.windows(2) {
                    let (p0, p1) = (pair[0], pair[1]);
                    let steps = ((p1[0] - p0[0]).abs().max((p1[1] - p0[1]).abs()) * 1.5).ceil().max(1.0) as usize;
                    for st in 0..=steps {
                        let t = st as f32 / steps as f32;
                        let (x, y) = (p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t);
                        if x >= 0.0
                            && y >= 0.0
                            && (x as usize) < w
                            && (y as usize) < h
                            && let Some(v) = core.get_mut(y as usize * w + x as usize)
                        {
                            *v = 1.0;
                        }
                    }
                }
            }
            let mut base2 = Image::new(w, h);
            for (o, v) in base2.data.iter_mut().zip(&core) {
                *o = [*v, *v, *v, 0.0];
            }
            let sig = layer_sigmas(f64::from(size * 0.3), 3);
            let lv = levels(&sig, w, h);
            let mut g = glow(base2, 0, &sig, &layer_weights(3, 0.9), &lv);
            for (q, v) in g.data.iter_mut().zip(&core) {
                for c in 0..3 {
                    q[c] = q[c] * 3.0 * [0.5, 0.65, 1.0][c] + v;
                }
            }
            g
        }
        _ => {
            // Film burn: holes burn open (noise reveal) with glowing edges.
            let g = Gradient::new(seed);
            let th = threshold(pr, 0.12);
            let mut out = Image::new(w, h);
            // The burn pattern is smooth noise: worked out every few pixels and interpolated.
            let field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 8.0), |x, y| {
                [(0.5 + g.fbm(x / size, y / size, 0.0, 4.0, 0.55) * 0.9).clamp(0.0, 1.0), 0.0, 0.0, 0.0]
            });
            for (i, (o, px)) in out.data.iter_mut().zip(frame.pixels.iter_mut()).enumerate() {
                let sv = field.get(i).map_or(0.5, |f| f[0]);
                let d = sv - th;
                let keep_k = keep(d, 0.02);
                let edge = bump(d / 0.12);
                *px = px.map(|v| v * keep_k);
                let a = px[3].max(edge);
                *o = [edge * 1.6 * a, edge * 0.7 * a, edge * 0.15 * a, 0.0];
            }
            // Film burn is the reveal itself: its light isn't scaled by the burst.
            for (px, q) in frame.pixels.iter_mut().zip(&out.data) {
                for c in 0..3 {
                    px[c] += q[c];
                }
                px[3] = px[3].max(q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0));
            }
            return Ok(());
        }
    };
    for (px, q) in frame.pixels.iter_mut().zip(&light.data) {
        let l = [q[0] * k, q[1] * k, q[2] * k];
        let a = (l[0].max(l[1]).max(l[2])).clamp(0.0, 1.0);
        for c in 0..3 {
            let v = px[c] * op + l[c];
            px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        px[3] = (px[3] * op).max(a);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
