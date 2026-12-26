//! # M_Deflicker
//!
//! Evens out brightness flicker (time-lapse, fluorescent lights, old film) by looking at other
//! frames. Native helper only: it reads the layer at other times.
//!
//! * **Remove**: the frame's average brightness is brought to the average of the frames
//!   around it (*Frames* each side): slow changes stay, frame-to-frame jumps go. Frames
//!   beyond a scene cut don't count.
//! * **Match**: the frame's average brightness is brought to that of the frame at *Match To*
//!   (seconds of layer time), so every frame matches a chosen one.
//!
//! * **Match Layer**: the frame's brightness follows a *Match Layer* (adds its flicker): the gain
//!   is the Match Layer's average brightness over *Match Level* (at that level, unchanged).
//!
//! * **Hold Level**: every frame is brought to *Match Level* (with *Per Channel*, to *Hold
//!   Color*), without looking at other frames: flat brightness even over a slow fade.
//!
//! *Area Top Left* and *Area Bottom Right* are the rectangle the averages are measured in.
//! *Measure Matte* (optional, a layer: its alpha or luminance, *Invert Matte*) limits where the
//! averages are measured: the flickering wall, not the actor walking past it. In Match Layer mode
//! it limits the Match Layer's area.
//!
//! The averages are taken on every fourth pixel each way (beyond six frames away, *Remove*
//! looks at one frame in three, weighted to stand for its neighbours). With *Per Channel* red, green and
//! blue get their own gains (colour flicker too); otherwise one gain for all (brightness only).
//! *Strength* blends the gain towards 1.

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
use majestic_core::cut::Thumb;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, layer, point, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Mode", &["Remove", "Match", "Match Layer", "Hold Level"], 0),
    slider("frames", "Frames (each side)", 3.0, 1.0, 15.0, 1.0, 15.0, 0),
    slider("matchTo", "Match To (seconds)", 0.0, -100_000.0, 100_000.0, 0.0, 60.0, 3),
    checkbox("perChannel", "Per Channel", false),
    slider("strength", "Strength %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // 1.19.0: where to measure, and a layer to take the flicker from.
    layer("matte", "Measure Matte"),
    popup("matteUse", "Matte From", &["Alpha", "Luminance"], 0),
    checkbox("invertMatte", "Invert Matte", false),
    layer("matchLayer", "Match Layer"),
    slider("matchLevel", "Match Level %", 50.0, 0.1, 100.0, 1.0, 100.0, 1),
    point("areaMin", "Area Top Left", [0.0, 0.0]),
    point("areaMax", "Area Bottom Right", [1.0, 1.0]),
    color("holdColor", "Hold Color", [0.5, 0.5, 0.5, 1.0]),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.deflicker",
    name: "M_Deflicker",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Removes brightness or colour flicker using the frames around, or matches every frame to a chosen one. Native helper only.",
    params: PARAMS,
};

/// The average R, G, B and brightness of `px` (`w` wide), on every 4th pixel each way.
pub fn means(px: &[Px], w: usize) -> [f64; 4] {
    weighted_means(px, w, None)
}

/// [`means`] weighted by `matte` (0–1 per pixel) when there is one.
pub fn weighted_means(px: &[Px], w: usize, matte: Option<&[f32]>) -> [f64; 4] {
    means_in(px, w, matte, [0.0, 0.0, f64::INFINITY, f64::INFINITY])
}

/// The frames *Remove* looks at with `k` frames each side, as `(offset, weight)`. Up to six
/// away all of them; further out one frame stands for each group of three (the middle one
/// ahead, the first one behind, so odd and even frames count alike). At 15 each side that is
/// 18 frames fetched instead of 30.
fn window(k: i64) -> Vec<(i64, f64)> {
    let mut out: Vec<(i64, f64)> = (1..=k.min(6)).flat_map(|d| [(-d, 1.0), (d, 1.0)]).collect();
    let mut a = 7;
    while a <= k {
        let b = (a + 2).min(k);
        let n = (b - a + 1) as f64;
        out.push((-a, n));
        out.push(((a + 1).min(b), n));
        a += 3;
    }
    out
}

/// [`weighted_means`] of the pixels whose centres are inside `[x0, y0, x1, y1]`.
fn means_in(px: &[Px], w: usize, matte: Option<&[f32]>, [x0, y0, x1, y1]: [f64; 4]) -> [f64; 4] {
    let (mut s, mut n) = ([0.0f64; 4], 0.0f64);
    let h = px.len() / w.max(1);
    for y in (0..h).step_by(4) {
        if (y as f64 + 0.5) < y0 || y as f64 + 0.5 > y1 {
            continue;
        }
        for x in (0..w).step_by(4) {
            if (x as f64 + 0.5) < x0 || x as f64 + 0.5 > x1 {
                continue;
            }
            if let Some(p) = px.get(y * w + x) {
                let k = matte.map_or(1.0, |m| f64::from(m.get(y * w + x).copied().unwrap_or(0.0)));
                if k <= 0.0 {
                    continue;
                }
                let l = LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2];
                for (c, v) in [p[0], p[1], p[2], l].iter().enumerate() {
                    s[c] += f64::from(*v) * k;
                }
                n += k;
            }
        }
    }
    s.map(|v| v / n.max(1.0))
}

fn apply(pixels: &mut [Px], g: [f32; 3]) {
    par::each(pixels, |_, px| {
        for c in 0..3 {
            px[c] = (px[c] * g[c]).max(0.0);
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let strength = (fin(p.f("strength"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || strength <= 0.0 || !time.is_finite() {
        return Ok(());
    }
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let n = w * h;
    // The measure matte at layer time `t`, when one is chosen.
    let use_luma = p.e("matteUse") == 1;
    let invert = p.b("invertMatte");
    let has_matte = p.layer("matte").is_some();
    // The measured rectangle, when it isn't the whole frame.
    let (lo, hi) = (p.point("areaMin", [w as f64, h as f64]), p.point("areaMax", [w as f64, h as f64]));
    let area = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[0].max(hi[0]), lo[1].max(hi[1])];
    let matte_at = |host: &mut dyn TimeHost, t: f64| -> Option<Vec<f32>> {
        if !has_matte {
            return None;
        }
        let m = host.layer_at("matte", t).filter(|v| v.len() == n)?;
        Some(par::map(m.len(), |i| {
            let q = m[i];
            let v = if use_luma { (LUMA_709[0] * q[0] + LUMA_709[1] * q[1] + LUMA_709[2] * q[2]).clamp(0.0, 1.0) } else { q[3].clamp(0.0, 1.0) };
            if invert { 1.0 - v } else { v }
        }))
    };
    let mode = p.e("mode").min(3);
    if mode == 2 {
        if p.layer("matchLayer").is_none() {
            return Err(Error::Message("pick a Match Layer (Match Layer mode copies its flicker)"));
        }
        let Some(m) = host.layer_at("matchLayer", time).filter(|v| v.len() == n) else { return Ok(()) };
        let mt = matte_at(host, time);
        let level = fin(p.f("matchLevel"), 50.0).clamp(0.1, 100.0) / 100.0;
        let mm = means_in(&m, w, mt.as_deref(), area);
        let gain = |c: usize| (mm[c] / level) as f32;
        let g = if p.b("perChannel") { [gain(0), gain(1), gain(2)] } else { [gain(3); 3] };
        let g = g.map(|v| 1.0 + (v.clamp(0.0, 8.0) - 1.0) * strength);
        apply(frame.pixels, g);
        return Ok(());
    }
    let mt = matte_at(host, time);
    let here = means_in(frame.pixels, w, mt.as_deref(), area);
    let target = if mode == 3 {
        if p.b("perChannel") {
            let c = p.color("holdColor").map(f64::from);
            [c[0], c[1], c[2], here[3]]
        } else {
            let level = fin(p.f("matchLevel"), 50.0).clamp(0.1, 100.0) / 100.0;
            [level; 4]
        }
    } else if mode == 1 {
        let t = fin(p.f("matchTo"), 0.0);
        match host.frame_at(t).filter(|v| v.len() == n) {
            Some(f) => {
                let mt = matte_at(host, t);
                means_in(&f, w, mt.as_deref(), area)
            }
            None => return Ok(()),
        }
    } else {
        let k = fin(p.f("frames"), 3.0).clamp(1.0, 15.0) as i64;
        let mut acc = here;
        let mut count = 1.0;
        let here = Thumb::new(frame.pixels, w, h);
        for ahead in [false, true] {
            // Outwards from this frame on one side, up to a cut.
            let side: Vec<(i64, f64)> = window(k).into_iter().filter(|(d, _)| (*d > 0) == ahead).collect();
            let times: Vec<f64> = side.iter().map(|(d, _)| time + *d as f64 / fps).collect();
            let mut last = here.clone();
            let mut add = |i: usize, f: Option<Vec<Px>>, mt: Option<Vec<f32>>| {
                let Some(f) = f.filter(|v| v.len() == n) else { return true };
                let seen = Thumb::new(&f, w, h);
                if last.is_cut(&seen) {
                    return false;
                }
                last = seen;
                let (m, weight) = (means_in(&f, w, mt.as_deref(), area), side[i].1);
                for c in 0..4 {
                    acc[c] += m[c] * weight;
                }
                count += weight;
                true
            };
            if has_matte {
                for (i, t) in times.iter().enumerate() {
                    let f = host.frame_at(*t);
                    if !add(i, f, matte_at(host, *t)) {
                        break;
                    }
                }
            } else {
                host.frames(&times, &mut |i, f| add(i, f, None));
            }
        }
        acc.map(|v| v / count)
    };
    let gain = |c: usize| if here[c] > 1e-6 { (target[c] / here[c]) as f32 } else { 1.0 };
    let g = if p.b("perChannel") { [gain(0), gain(1), gain(2)] } else { [gain(3); 3] };
    let g = g.map(|v| 1.0 + (v.clamp(0.0, 8.0) - 1.0) * strength);
    apply(frame.pixels, g);
    Ok(())
}

#[cfg(test)]
mod tests;
