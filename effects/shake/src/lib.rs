//! # M_Shake
//!
//! Hand-held or impact camera shake. Position, rotation and zoom each follow their own smooth
//! random curve over time: fractal gradient noise (`fbm`) sampled at `time · Frequency`, on its
//! own track per motion and per *Seed*, so it is the same on every render and frames can be
//! rendered in any order. *Roughness* adds faster, smaller jitter on top (more octaves).
//!
//! The picture is moved by `Amplitude · (nx, ny)` px, turned by `Rotation · nr` degrees and
//! scaled by `1 + Zoom % · |nz|` about *Center*, all multiplied by *Amount* (key it to start and
//! stop the shake). *Scale to Hide Edges* zooms in just enough that the moved frame never shows
//! its edges at full amplitude. The motion's own blur is left to the host's motion blur.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::Gradient;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("amplitude", "Amplitude", 20.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("rotation", "Rotation (degrees)", 1.5, 0.0, 180.0, 0.0, 20.0, 2),
    slider("zoom", "Zoom %", 0.0, 0.0, 200.0, 0.0, 30.0, 1),
    slider("frequency", "Frequency (Hz)", 6.0, 0.0, 120.0, 0.0, 30.0, 2),
    slider("roughness", "Roughness", 2.0, 1.0, 6.0, 1.0, 6.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    point("center", "Center", [0.5, 0.5]),
    checkbox("cover", "Scale to Hide Edges", false),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.shake",
    name: "M_Shake",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Smooth random camera shake: position, rotation and zoom from fractal noise over time, seeded and repeatable.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The shake at layer time `time`: offset (px, before Amount and scale), rotation (radians)
/// and zoom factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: [f32; 2],
    pub turn: f32,
    pub zoom: f32,
}

pub fn pose(p: &Params, time: f64, px_scale: f32) -> Pose {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let g = Gradient::new(seed);
    let t = (fin(time, 0.0) * fin(p.f("frequency"), 6.0).clamp(0.0, 120.0)) as f32;
    let oct = fin(p.f("roughness"), 2.0).clamp(1.0, 6.0) as f32;
    // Four tracks of the same noise, far apart (fbm is roughly ±0.6: × 1.6, kept within ±1).
    let n = |track: f32| (g.fbm(t, track * 37.17 + 0.5, 3.3, oct, 0.5) * 1.6).clamp(-1.0, 1.0);
    let amp = fin(p.f("amplitude"), 20.0).max(0.0) as f32 * px_scale * amount;
    let rot = (fin(p.f("rotation"), 1.5).clamp(0.0, 180.0) as f32).to_radians() * amount;
    let zoom = (fin(p.f("zoom"), 0.0).clamp(0.0, 200.0) / 100.0) as f32 * amount;
    Pose { offset: [n(0.0) * amp, n(1.0) * amp], turn: n(2.0) * rot, zoom: 1.0 + zoom * n(3.0).abs() }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let px_scale = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let ps = pose(p, time, px_scale);
    let mut zoom = ps.zoom;
    if p.b("cover") {
        // Enough to cover the largest offset and the corners' swing at the largest turn.
        let fin = |v: f64| if v.is_finite() { v as f32 } else { 0.0 };
        let amount = fin(p.f("amount")).clamp(0.0, 100.0) / 100.0;
        let amp = fin(p.f("amplitude")).max(0.0) * px_scale * amount * 1.2;
        let rot = fin(p.f("rotation")).clamp(0.0, 180.0).to_radians() * amount * 1.2;
        let (wf, hf) = (w as f32, h as f32);
        let need = 1.0 + 2.0 * amp / wf.min(hf) + rot.sin().abs() * (wf.max(hf) / wf.min(hf));
        zoom *= need;
    }
    if ps.offset == [0.0, 0.0] && ps.turn == 0.0 && zoom == 1.0 {
        return Ok(());
    }
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let (sn, cs) = ps.turn.sin_cos();
    let inv = 1.0 / zoom.max(1e-3);
    let edge = if p.e("edges") == 1 { Edge::Repeat } else { Edge::Transparent };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            // Output point -> undo the move, the turn and the zoom about the centre.
            let x = (i % w) as f32 + 0.5 - cx - ps.offset[0];
            let y = (y0 + i / w) as f32 + 0.5 - cy - ps.offset[1];
            let (rx, ry) = ((x * cs + y * sn) * inv, (-x * sn + y * cs) * inv);
            *px = src.at(cx + rx, cy + ry);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
