//! # M_Aurora
//!
//! Northern lights: *Curtains* hanging folds of light over the layer (a night sky).
//!
//! Each curtain has a lower edge that waves across the frame, `y = Position + Waviness ·
//! fbm(x, t)`, and is made of fine vertical **rays** (gradient noise in x only, sharpened,
//! drifting at *Speed*). Light rises from the sharp lower edge and fades upward over
//! *Height*: `exp(−d / Height)` above the edge, a quick falloff below it. Its colour runs from
//! *Low Color* at the edge to *High Color* at the top, as oxygen glows green low down and red
//! or violet higher up. Everything except the vertical fade depends only on x, so the noise is
//! worked out once per column.
//!
//! Added or screened over the layer at *Intensity*, or alone with *Output*.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("intensity", "Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("curtains", "Curtains", 2.0, 1.0, 6.0, 1.0, 6.0, 0),
    slider("position", "Position %", 65.0, -50.0, 150.0, 0.0, 100.0, 1),
    slider("height", "Height %", 35.0, 1.0, 200.0, 5.0, 100.0, 1),
    slider("waviness", "Waviness %", 15.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("rays", "Ray Density", 40.0, 1.0, 500.0, 5.0, 150.0, 0),
    slider("speed", "Speed", 0.15, 0.0, 10.0, 0.0, 1.0, 3),
    color("low", "Low Color", [0.2, 1.0, 0.5, 1.0]),
    color("high", "High Color", [0.6, 0.2, 0.9, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("blend", "Blend Mode", &["Screen", "Add"], 0),
    popup("output", "Output", &["Over the Layer", "Aurora Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.aurora",
    name: "M_Aurora",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Northern lights: waving curtains of fine rays, green at the edge fading to violet above, drifting over time.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let intensity = (fin(p.f("intensity"), 100.0).max(0.0) / 100.0) as f32;
    let only = p.e("output") == 1;
    if w == 0 || h == 0 || (intensity <= 0.0 && !only) {
        return Ok(());
    }
    let (wf, hf) = (w as f32, h as f32);
    let curtains = fin(p.f("curtains"), 2.0).clamp(1.0, 6.0) as usize;
    let pos = (fin(p.f("position"), 65.0) / 100.0) as f32 * hf;
    let height = ((fin(p.f("height"), 35.0).max(1.0) / 100.0) as f32 * hf).max(1.0);
    let wave = (fin(p.f("waviness"), 15.0).clamp(0.0, 100.0) / 100.0) as f32 * hf;
    let rays = fin(p.f("rays"), 40.0).clamp(1.0, 500.0) as f32;
    let t = (fin(time, 0.0) * fin(p.f("speed"), 0.15)) as f32;
    let g = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let (lo, hi) = (p.color("low"), p.color("high"));
    // Per column and curtain: the lower edge and the ray brightness.
    let cols: Vec<Vec<(f32, f32)>> = (0..curtains)
        .map(|c| {
            let z = c as f32 * 17.3;
            let shift = c as f32 * 0.08 * hf;
            (0..w)
                .map(|x| {
                    let u = x as f32 / wf;
                    let edge = pos - shift + wave * g.fbm(u * 2.0 + t * 0.5, z, t * 0.3, 3.0, 0.5) * 1.6;
                    let r = (0.5 + g.fbm(u * rays + t * 2.0, z + 3.3, t, 2.0, 0.5) * 1.6).clamp(0.0, 1.0);
                    let r = r * r * (3.0 - 2.0 * r);
                    let body = (0.6 + 0.4 * g.fbm(u * 3.0 - t, z + 7.7, 0.5, 2.0, 0.5) * 1.6).clamp(0.0, 1.0);
                    (edge, r * body / (1.0 + c as f32 * 0.4))
                })
                .collect()
        })
        .collect();
    let add = p.e("blend") == 1;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, (y0 + i / w) as f32 + 0.5);
            let mut light = [0.0f32; 3];
            for col in &cols {
                let Some(&(edge, ray)) = col.get(x) else { continue };
                let d = edge - y;
                let f = if d >= 0.0 { (-d / height).exp() } else { (-(d / (height * 0.06)).powi(2)).exp() };
                let k = (d / height).clamp(0.0, 1.0);
                for j in 0..3 {
                    light[j] += f * ray * (lo[j] + (hi[j] - lo[j]) * k) * intensity;
                }
            }
            let a = light[0].max(light[1]).max(light[2]).clamp(0.0, 1.0);
            if only {
                *px = [light[0], light[1], light[2], a];
            } else {
                for j in 0..3 {
                    px[j] = if add { px[j] + light[j] } else { px[j] + light[j] - px[j] * light[j].min(1.0) };
                }
                px[3] = px[3].max(a);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
