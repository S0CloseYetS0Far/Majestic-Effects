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

use majestic_core::fast;
use majestic_core::noise::Gradient;
use majestic_core::finish::{LIGHT, SCREEN_FIRST};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS};

const OWN: &[ParamDef] = &[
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
    popup("blend", "Blend Mode", SCREEN_FIRST, 0),
    popup("output", "Output", &["Over the Layer", "Aurora Only"], 0),
    // 1.22.0: where the curtains run, swirls, edge, colour shift and a bright patch.
    point("start", "Start Point", [0.0, 0.5]),
    point("end", "End Point", [1.0, 0.5]),
    slider("swirl", "Swirl %", 0.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("swirlSize", "Swirl Size %", 20.0, 1.0, 200.0, 5.0, 100.0, 1),
    slider("swirlSpeed", "Swirl Speed", 0.1, -10.0, 10.0, -1.0, 1.0, 2),
    slider("softness", "Edge Softness %", 100.0, 5.0, 2000.0, 10.0, 500.0, 0),
    slider("colorShift", "Color Shift %", 0.0, -100.0, 100.0, -100.0, 100.0, 1),
    point("lightPos", "Light Position", [0.35, 0.25]),
    slider("lightBright", "Light Brightness %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("lightRadius", "Light Radius %", 30.0, 1.0, 500.0, 5.0, 150.0, 1),
    // Two points to bend the line with, the swirl's shape and drift, and the light's look.
    point("bend1", "Bend Point 1", [0.333, 0.5]),
    point("bend2", "Bend Point 2", [0.667, 0.5]),
    slider("swirlDetail", "Swirl Complexity", 2.0, 1.0, 6.0, 1.0, 6.0, 1),
    slider("swirlY", "Swirl Height %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("swirlSizeY", "Swirl Size Down %", 100.0, 5.0, 1000.0, 10.0, 500.0, 0),
    slider("swirlDriftX", "Swirl Drift X", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    slider("swirlDriftY", "Swirl Drift Y", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    color("lightColor", "Light Color", [1.0, 1.0, 1.0, 1.0]),
    slider("lightSoft", "Light Softness %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("ambient", "Ambient Light %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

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
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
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
    let size = [f64::from(wf), f64::from(hf)];
    let at = |id: &str| p.point(id, size).map(|v| if v.is_finite() { v as f32 } else { 0.0 });
    // The curtains run from Start to End: their lower edge follows the line between the two
    // (the middle of the frame = no change), and they fade out past either end.
    let (mut a, mut b) = (at("start"), at("end"));
    if b[0] < a[0] {
        std::mem::swap(&mut a, &mut b);
    }
    let soft_end = 0.15 * wf;
    let edge_soft = 0.06 * (fin(p.f("softness"), 100.0).clamp(5.0, 2000.0) / 100.0) as f32;
    let below = height * edge_soft;
    let shift_color = (fin(p.f("colorShift"), 0.0).clamp(-100.0, 100.0) / 100.0) as f32;
    let swirl = (fin(p.f("swirl"), 0.0).clamp(0.0, 400.0) / 100.0) as f32 * 0.2 * hf;
    // Swirls bend the whole picture of the curtains: a smooth displacement, worked out coarsely.
    let bend = (swirl > 0.0).then(|| {
        let cell = ((fin(p.f("swirlSize"), 20.0).clamp(1.0, 200.0) / 100.0) as f32 * hf).max(2.0);
        let ts = (fin(time, 0.0) * fin(p.f("swirlSpeed"), 0.1)) as f32;
        let tall = (cell * (fin(p.f("swirlSizeY"), 100.0).clamp(5.0, 1000.0) / 100.0) as f32).max(2.0);
        let up = (fin(p.f("swirlY"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
        let detail = fin(p.f("swirlDetail"), 2.0).clamp(1.0, 6.0) as f32;
        let drift = ["swirlDriftX", "swirlDriftY"].map(|id| (fin(time, 0.0) * fin(p.f(id), 0.0)) as f32);
        let finest = cell.min(tall) / (detail.ceil() - 1.0).exp2() * 2.0;
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(finest), |x, y| {
            let (u, v) = (x / cell - drift[0], y / tall - drift[1]);
            [g.fbm(u, v, ts + 31.7, detail, 0.5) * swirl * 1.6, g.fbm(u + 5.2, v + 1.3, ts + 47.1, detail, 0.5) * swirl * 1.6 * up, 0.0, 0.0]
        })
    });
    let spot = at("lightPos");
    let spot_k = (fin(p.f("lightBright"), 0.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let spot_r = ((fin(p.f("lightRadius"), 30.0).clamp(1.0, 500.0) / 100.0) as f32 * hf).max(1.0);
    // How far each bend point pulls the line from straight (at the middle height: not at all).
    let pull = |id: &str| at(id)[1] - 0.5 * hf;
    let knots = [0.0, pull("bend1"), pull("bend2"), 0.0];
    // A smooth curve through the four heights (Catmull-Rom), `u` 0–1 along the line.
    let bent = |u: f32| {
        let v = fast::clamp(u * 3.0, 0.0, 3.0);
        let i = (v as usize).min(2);
        let t = v - i as f32;
        let (p0, p1, p2, p3) = (knots[i.saturating_sub(1)], knots[i], knots[i + 1], knots[(i + 2).min(3)]);
        0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t)
    };
    let light_color = p.color("lightColor");
    let soft_power = (100.0 / fin(p.f("lightSoft"), 100.0).clamp(10.0, 1000.0)) as f32;
    let ambient = (fin(p.f("ambient"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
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
                    let xc = x as f32 + 0.5;
                    let along = if b[0] - a[0] > 1.0 { ((xc - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0) } else { 0.5 };
                    let edge = edge + a[1] + (b[1] - a[1]) * along - 0.5 * hf + bent(along);
                    let past = (a[0] - xc).max(xc - b[0]).max(0.0) / soft_end;
                    let ends = (1.0 - past).clamp(0.0, 1.0);
                    (edge, r * body * ends / (1.0 + c as f32 * 0.4))
                })
                .collect()
        })
        .collect();
    let add = p.e("blend") == 1;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (mut x, mut y) = (i % w, (y0 + i / w) as f32 + 0.5);
            let (px_x, px_y) = (x as f32 + 0.5, y);
            if let Some(d) = bend.as_ref().and_then(|f| f.get(y0 * w + i)) {
                x = (x as f32 + d[0]).clamp(0.0, wf - 1.0) as usize;
                y += d[1];
            }
            let mut light = [0.0f32; 3];
            // The light patch: this much of each colour on top of the ambient light.
            let lit = if spot_k > 0.0 {
                let (dx, dy) = (px_x - spot[0], px_y - spot[1]);
                let q = (dx * dx + dy * dy) / (spot_r * spot_r);
                let q = if soft_power == 1.0 { q } else { q.powf(soft_power) };
                spot_k * fast::exp(-q)
            } else {
                0.0
            };
            let gain: [f32; 3] = std::array::from_fn(|j| intensity * (ambient + lit * light_color[j]));
            for col in &cols {
                let Some(&(edge, ray)) = col.get(x) else { continue };
                let d = edge - y;
                let f = if d >= 0.0 { fast::exp(-d / height) } else { fast::exp(-(d / below).powi(2)) };
                let k = (d / height + shift_color).clamp(0.0, 1.0);
                for j in 0..3 {
                    light[j] += f * ray * (lo[j] + (hi[j] - lo[j]) * k) * gain[j];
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
