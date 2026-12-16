//! # M_CloudsFX
//!
//! Fractal clouds (`fbm` of gradient noise, *Complexity* octaves, *Roughness*) in four styles:
//!
//! * **Multi Color**: the cloud value mapped through four colours (*Color 1–4*, dark to light).
//! * **Perspective**: clouds on a plane seen from below, receding to a horizon at *Horizon*:
//!   a point at height `y` above the horizon looks at `(x/d, 1/d)` on the plane with
//!   `d = (horizon − y)/H`, so near clouds are big and far ones small and dense; they fade into
//!   *Color 1* at the horizon. Below the horizon stays *Color 1*.
//! * **Psyko**: the clouds' positions warped by two more cloud layers, and the value wound into
//!   repeating rainbow bands: psychedelic oil-on-water swirls.
//! * **Vortex**: the clouds turned around *Center* by an angle growing towards the middle
//!   (*Twist*), a spiralling storm.
//!
//! *Evolution Speed* moves through the noise over time; *Drift* pushes the clouds sideways.
//! Laid over the layer with the shared composite modes. Clouds are smooth down to their finest
//! octave, so they are worked out every few pixels and interpolated.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::sin_turns;
use majestic_core::fill::{COMPOSITE_OPTIONS, Composite, composite};
use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider,
};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const STYLES: &[&str] = &["Multi Color", "Perspective", "Psyko", "Vortex"];

pub const PARAMS: &[ParamDef] = &[
    popup("style", "Style", STYLES, 0),
    slider("size", "Size", 300.0, 2.0, 20_000.0, 20.0, 1500.0, 1),
    point("center", "Center", [0.5, 0.5]),
    slider("complexity", "Complexity", 5.0, 1.0, 10.0, 1.0, 10.0, 1),
    slider("roughness", "Roughness %", 50.0, 10.0, 90.0, 10.0, 90.0, 0),
    slider("speed", "Evolution Speed", 0.1, -20.0, 20.0, -1.0, 1.0, 3),
    slider("drift", "Drift", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    slider("horizon", "Horizon %", 40.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("twist", "Twist", 1.0, -10.0, 10.0, -3.0, 3.0, 2),
    color("color1", "Color 1", [0.05, 0.08, 0.2, 1.0]),
    color("color2", "Color 2", [0.3, 0.35, 0.6, 1.0]),
    color("color3", "Color 3", [0.85, 0.6, 0.55, 1.0]),
    color("color4", "Color 4", [1.0, 0.95, 0.85, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("composite", "Composite", COMPOSITE_OPTIONS, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.cloudsfx",
    name: "M_CloudsFX",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Fractal clouds: four-colour, a perspective sky to a horizon, psychedelic swirls or a spiralling vortex.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Colour at `t` along four evenly spaced stops.
pub fn ramp(c: &[[f32; 4]; 4], t: f32) -> [f32; 4] {
    let x = t.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    let f = x - i as f32;
    [0, 1, 2, 3].map(|k| c[i][k] + (c[i + 1][k] - c[i][k]) * f)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let opacity = (fin(p.f("opacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 {
        frame.scale
    } else {
        1.0
    };
    let size = (fin(p.f("size"), 300.0).max(2.0) * s) as f32;
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let oct = fin(p.f("complexity"), 5.0).clamp(1.0, 10.0) as f32;
    let rough = (fin(p.f("roughness"), 50.0).clamp(10.0, 90.0) / 100.0) as f32;
    let t = fin(time, 0.0);
    let z = (t * fin(p.f("speed"), 0.1)) as f32;
    let drift = (t * fin(p.f("drift"), 0.0) * s) as f32 / size;
    let g = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let style = p.e("style").min(3);
    let cols = [
        p.color("color1"),
        p.color("color2"),
        p.color("color3"),
        p.color("color4"),
    ];
    let horizon = (fin(p.f("horizon"), 40.0).clamp(0.0, 100.0) / 100.0) as f32 * h as f32;
    let twist = fin(p.f("twist"), 1.0).clamp(-10.0, 10.0) as f32;
    let hf = h as f32;
    let diag = ((w * w + h * h) as f32).sqrt();
    let mode = Composite::from_index(p.e("composite"));
    let cloud = |u: f32, v: f32, w3: f32| (0.5 + g.fbm(u, v, w3, oct, rough) * 0.8).clamp(0.0, 1.0);
    // Clouds are smooth down to their finest octave: worked out every few pixels and
    // interpolated (Perspective's far clouds get smaller, so it stays finer).
    let finest = size / 2f32.powf(oct - 1.0) * if style == 1 { 0.25 } else { 1.0 };
    let field =
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(finest), |x, y| {
            let (u, v) = ((x - cx) / size + drift, (y - cy) / size);
            match style {
                1 => {
                    if y >= horizon {
                        cols[0]
                    } else {
                        let d = ((horizon - y) / hf).max(1e-3);
                        let (pu, pv) = ((x - cx) / size / d * 0.3 + drift, 1.0 / d * 0.6);
                        let val = cloud(pu, pv, z);
                        let fog = (1.0 - d * 6.0).clamp(0.0, 1.0);
                        let col = ramp(&cols, val);
                        [0, 1, 2, 3].map(|k| col[k] + (cols[0][k] - col[k]) * fog)
                    }
                }
                2 => {
                    let a = g.fbm(u, v, z + 7.0, oct.min(4.0), rough);
                    let b = g.fbm(u + 3.3, v - 1.7, z + 9.0, oct.min(4.0), rough);
                    let val = cloud(u + 1.5 * a, v + 1.5 * b, z);
                    let sp = [0.0, 1.0 / 3.0, 2.0 / 3.0]
                        .map(|o| 0.5 + 0.5 * sin_turns(val * 3.0 + o + 0.25));
                    [sp[0], sp[1], sp[2], 1.0]
                }
                3 => {
                    let (dx, dy) = (x - cx, y - cy);
                    let r = (dx * dx + dy * dy).sqrt() / (diag * 0.5);
                    let turn = twist * (1.0 - r.min(1.0)).powi(2);
                    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                    let (rx, ry) = (dx * cs - dy * sn, dx * sn + dy * cs);
                    ramp(&cols, cloud(rx / size + drift, ry / size, z))
                }
                _ => ramp(&cols, cloud(u, v, z)),
            }
        });
    for (px, rgba) in frame.pixels.iter_mut().zip(&field) {
        *px = composite(*px, *rgba, mode, opacity);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
