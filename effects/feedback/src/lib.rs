//! # M_Feedback
//!
//! Video feedback, the look of a camera pointed at its own monitor: earlier frames come back
//! again and again, each time zoomed, turned and fainter, tunnelling into (or out of) the
//! picture. Native helper only: it reads the layer at other times.
//!
//! Echo `k` (1 … *Echoes*) is the frame *Echo Step* × k frames earlier, transformed k times:
//! scaled by *Zoom* % per echo and turned by *Rotation* per echo about *Center*, its hue turned
//! by *Hue Shift* per echo, and weighted *Decay*^k. The echoes are added, screened or put
//! behind the current frame. (A true feedback loop would feed each output back in; this builds
//! the same tunnel from the source frames, so every frame can be rendered on its own.)
//!
//! (1.20.0) Each echo can also be warped, k times over for echo k, so the tunnel melts as it
//! goes: *Bubble* px of drifting noise displacement (*Bubble Size*, *Bubble Speed*), and
//! *Distort* px along the brightness slope of a *Distort Layer* (a lens image, smoothed by
//! *Distort Smoothness*).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, layer, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const PARAMS: &[ParamDef] = &[
    slider("echoes", "Echoes", 8.0, 1.0, 24.0, 1.0, 16.0, 0),
    slider("step", "Echo Step (frames)", 1.0, 0.0, 30.0, 0.0, 10.0, 0),
    slider("zoom", "Zoom % (per echo)", 92.0, 10.0, 300.0, 50.0, 150.0, 1),
    angle("rotation", "Rotation (per echo)", 3.0),
    point("center", "Center", [0.5, 0.5]),
    slider("decay", "Decay %", 75.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("hue", "Hue Shift (per echo)", 0.0),
    popup("blend", "Blend", &["Behind", "Add", "Screen"], 0),
    // 1.20.0: warps per echo.
    slider("bubble", "Bubble (per echo)", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("bubbleSize", "Bubble Size", 80.0, 4.0, 5000.0, 10.0, 400.0, 1),
    slider("bubbleSpeed", "Bubble Speed", 0.5, 0.0, 20.0, 0.0, 3.0, 2),
    layer("distortLayer", "Distort Layer"),
    slider("distort", "Distort (per echo)", 10.0, -500.0, 500.0, -60.0, 60.0, 1),
    slider("distortSmooth", "Distort Smoothness", 6.0, 0.5, 200.0, 0.5, 40.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.feedback",
    name: "M_Feedback",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Video feedback tunnels: earlier frames echoed again and again, zoomed, turned, fading and hue-shifted. Native helper only.",
    params: PARAMS,
};

fn hue_matrix(theta: f32) -> [[f32; 3]; 3] {
    let (s, c) = theta.sin_cos();
    let k = (1.0 - c) / 3.0;
    let q = s / 3f32.sqrt();
    [[c + k, k - q, k + q], [k + q, c + k, k - q], [k - q, k + q, c + k]]
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let echoes = fin(p.f("echoes"), 8.0).clamp(1.0, 24.0) as usize;
    let keep = (fin(p.f("decay"), 75.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || keep <= 0.0 || !time.is_finite() {
        return Ok(());
    }
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let step = fin(p.f("step"), 1.0).clamp(0.0, 30.0).round();
    let zoom = (fin(p.f("zoom"), 92.0).clamp(10.0, 300.0) / 100.0) as f32;
    let rot = (fin(p.f("rotation"), 3.0) as f32).to_radians();
    let hue = (fin(p.f("hue"), 0.0) as f32).to_radians();
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let n = w * h;
    let cur: Vec<Px> = frame.pixels.to_vec();
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    // The per-echo warp field (px per echo), from bubble noise and a distort layer.
    let mut warp: Option<Vec<[f32; 2]>> = None;
    let bubble = (fin(p.f("bubble"), 0.0).clamp(0.0, 500.0) * sc) as f32;
    if bubble > 0.0 {
        let size = (fin(p.f("bubbleSize"), 80.0).clamp(4.0, 5000.0) * sc) as f32;
        let z = (time * fin(p.f("bubbleSpeed"), 0.5)) as f32;
        let g1 = majestic_core::noise::Gradient::new(0xb0b1);
        let g2 = majestic_core::noise::Gradient::new(0xb0b2);
        let f = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 2.0), |x, y| {
            [g1.fbm(x / size, y / size, z, 3.0, 0.5) * 2.0 * bubble, g2.fbm(x / size, y / size, z, 3.0, 0.5) * 2.0 * bubble, 0.0, 0.0]
        });
        warp = Some(f.iter().map(|q| [q[0], q[1]]).collect());
    }
    if p.layer("distortLayer").is_some() {
        if let Some(lens) = host.layer_at("distortLayer", time).filter(|v| v.len() == n) {
            let amt = (fin(p.f("distort"), 10.0).clamp(-500.0, 500.0) * sc) as f32;
            let sm = fin(p.f("distortSmooth"), 6.0).clamp(0.5, 200.0) * sc;
            let mut l = Image::new(w, h);
            for (o, q) in l.data.iter_mut().zip(&lens) {
                let v = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2];
                *o = [v, 0.0, 0.0, 0.0];
            }
            majestic_core::blur::gaussian(&mut l, sm, sm);
            let gain = (sm * 2.5) as f32 * amt;
            let wf = warp.get_or_insert_with(|| vec![[0.0; 2]; n]);
            for (i, o) in wf.iter_mut().enumerate() {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                let gx = (l.get(x + 1, y)[0] - l.get(x - 1, y)[0]) * 0.5;
                let gy = (l.get(x, y + 1)[0] - l.get(x, y - 1)[0]) * 0.5;
                o[0] += gx * gain;
                o[1] += gy * gain;
            }
        }
    }
    let mut acc = vec![[0.0f32; 4]; n];
    let mut wt = 1.0f32;
    let mut got = false;
    for k in 1..=echoes {
        wt *= keep;
        if wt < 1e-3 {
            break;
        }
        let src_px = if step == 0.0 { Some(cur.clone()) } else { host.frame_at(time - k as f64 * step / fps).filter(|v| v.len() == n) };
        let Some(src_px) = src_px else { continue };
        got = true;
        let src = Padded::new(&Image { width: w, height: h, data: src_px }, Edge::Transparent);
        let s = zoom.powi(k as i32);
        let (sn, cs) = ((rot * k as f32).sin(), (rot * k as f32).cos());
        let m = hue_matrix(hue * k as f32);
        let inv = 1.0 / s.max(1e-4);
        majestic_core::par::rows(&mut acc, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
                // Output point back to the echo: unturn, unscale.
                let (rx, ry) = ((dx * cs + dy * sn) * inv, (-dx * sn + dy * cs) * inv);
                let (wx, wy) = warp.as_ref().and_then(|f| f.get(y0 * w + i)).map_or((0.0, 0.0), |d| (d[0] * k as f32, d[1] * k as f32));
                let q = src.at(cx + rx + wx, cy + ry + wy);
                let rgb = [0, 1, 2].map(|j| m[j][0] * q[0] + m[j][1] * q[1] + m[j][2] * q[2]);
                for j in 0..3 {
                    o[j] += rgb[j].max(0.0) * wt;
                }
                o[3] = o[3].max(q[3] * wt);
            }
        });
    }
    if !got {
        return Ok(());
    }
    let blend = p.e("blend");
    for ((px, o), e) in frame.pixels.iter_mut().zip(&cur).zip(&acc) {
        let v: Px = match blend {
            1 => [o[0] + e[0], o[1] + e[1], o[2] + e[2], o[3].max(e[3])],
            2 => [0, 1, 2, 3].map(|j| o[j] + e[j] - o[j] * e[j].min(1.0)),
            _ => {
                // Behind: the echoes (clamped to valid coverage) under the current frame.
                let ea = e[3].min(1.0);
                let scale = if e[3] > 1.0 { 1.0 / e[3] } else { 1.0 };
                let k = 1.0 - o[3];
                [o[0] + e[0] * scale * k, o[1] + e[1] * scale * k, o[2] + e[2] * scale * k, o[3] + ea * k]
            }
        };
        *px = v.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
