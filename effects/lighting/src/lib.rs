//! # M_Lighting
//!
//! * **Spot Light**: a pool of light where a spot at *Light Position* points at *Target*: an
//!   ellipse stretched along the beam (as a cone meets a surface at a slant), its radius set by
//!   *Cone Angle* and the distance, with a soft rim (*Softness*). Inside, the picture is lit by
//!   *Color* × *Intensity*; outside it falls to *Ambient* %.
//! * **Light 3D**: the picture's brightness (softened by *Bump Softness*) taken as a height map,
//!   lit by a light at *Azimuth* and *Elevation*: the surface normal from the brightness slope ×
//!   *Depth*, Lambert diffuse plus a Blinn-Phong highlight (*Shine*, *Shininess*). Paint,
//!   paper and metal reliefs.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Light", &["Spot Light", "Light 3D"], 0),
    point("light", "Light Position", [0.2, 0.1]),
    point("target", "Target", [0.5, 0.55]),
    slider("cone", "Cone Angle", 25.0, 1.0, 89.0, 5.0, 70.0, 1),
    slider("softness", "Softness %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("intensity", "Intensity %", 130.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("ambient", "Ambient %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("color", "Color", [1.0, 0.95, 0.85, 1.0]),
    angle("azimuth", "Azimuth", 315.0),
    slider("elevation", "Elevation", 40.0, 1.0, 90.0, 1.0, 90.0, 1),
    slider("depth", "Depth", 5.0, 0.0, 100.0, 0.0, 30.0, 2),
    slider("bump", "Bump Softness", 1.5, 0.0, 50.0, 0.0, 10.0, 1),
    slider("shine", "Shine %", 40.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("shininess", "Shininess", 30.0, 1.0, 200.0, 1.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lighting",
    name: "M_Lighting",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Lighting: a spot light pool with soft rim and ambient, or 3D relief lighting of the picture with diffuse and specular.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// How lit point `p` is by a spot from `light` aimed at `target` (0–1).
pub fn spot(p: [f32; 2], light: [f32; 2], target: [f32; 2], cone_deg: f32, soft: f32) -> f32 {
    let (bx, by) = (target[0] - light[0], target[1] - light[1]);
    let dist = (bx * bx + by * by).sqrt().max(1.0);
    let (ux, uy) = (bx / dist, by / dist);
    let r = dist * cone_deg.to_radians().tan();
    // Stretched along the beam by 1.6 (a slanted cone), centred on the target.
    let (dx, dy) = (p[0] - target[0], p[1] - target[1]);
    let along = (dx * ux + dy * uy) / (r * 1.6);
    let across = (-dx * uy + dy * ux) / r;
    let d = (along * along + across * across).sqrt();
    let inner = 1.0 - soft.clamp(0.0, 0.99);
    let t = ((1.0 - d) / (1.0 - inner).max(1e-3)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let col = p.color("color");
    let intensity = (fin(p.f("intensity"), 130.0).max(0.0) / 100.0) as f32;
    let ambient = (fin(p.f("ambient"), 25.0).clamp(0.0, 100.0) / 100.0) as f32;
    if p.e("mode") == 0 {
        let l = p.point("light", [w as f64, h as f64]);
        let t = p.point("target", [w as f64, h as f64]);
        let (l, t) = ([l[0] as f32, l[1] as f32], [t[0] as f32, t[1] as f32]);
        let cone = fin(p.f("cone"), 25.0).clamp(1.0, 89.0) as f32;
        let soft = (fin(p.f("softness"), 40.0).clamp(0.0, 100.0) / 100.0) as f32;
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let k = spot([(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5], l, t, cone, soft);
                for c in 0..3 {
                    px[c] *= ambient + (1.0 - ambient) * k * intensity * col[c];
                }
            }
        });
        return Ok(());
    }
    // Light 3D: brightness as height.
    let mut hv: Vec<f32> = frame
        .pixels
        .iter()
        .map(|q| if q[3] > 1e-6 { (LUMA_709[0] * q[0] + LUMA_709[1] * q[1] + LUMA_709[2] * q[2]) / q[3] } else { 0.0 })
        .collect();
    let bump = fin(p.f("bump"), 1.5).max(0.0) * s;
    if bump > 0.05 {
        majestic_core::blur::gaussian1(&mut hv, w, h, bump, bump);
    }
    let depth = fin(p.f("depth"), 5.0).max(0.0) as f32;
    let az = (fin(p.f("azimuth"), 315.0) as f32).to_radians();
    let el = (fin(p.f("elevation"), 40.0).clamp(1.0, 90.0) as f32).to_radians();
    // Light direction (towards the light), screen x right, y down, z out of the screen.
    let ld = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
    let half = {
        let hx = [ld[0], ld[1], ld[2] + 1.0];
        let n = (hx[0] * hx[0] + hx[1] * hx[1] + hx[2] * hx[2]).sqrt();
        hx.map(|v| v / n)
    };
    let shine = (fin(p.f("shine"), 40.0).max(0.0) / 100.0) as f32;
    let shininess = fin(p.f("shininess"), 30.0).clamp(1.0, 200.0) as f32;
    // The highlight `(n·h)^shininess` from a table: `powf` per pixel is the costliest call in
    // EffectCraft's plug-in interpreter.
    const SPEC_N: usize = 1024;
    let spec_lut: Vec<f32> = (0..=SPEC_N).map(|i| (i as f32 / SPEC_N as f32).powf(shininess) * shine).collect();
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (r, row) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + r;
            // The rows above and below (edges repeat).
            let (ya, yb) = (y.saturating_sub(1), (y + 1).min(h - 1));
            let (up, mid, down) = (&hv[ya * w..ya * w + w], &hv[y * w..y * w + w], &hv[yb * w..yb * w + w]);
            for (x, px) in row.iter_mut().enumerate() {
                let (xa, xb) = (x.saturating_sub(1), (x + 1).min(w - 1));
                let gx = (mid[xb] - mid[xa]) * 0.5 * depth;
                let gy = (down[x] - up[x]) * 0.5 * depth;
                let inv = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                let n = [-gx * inv, -gy * inv, inv];
                let diffuse = (n[0] * ld[0] + n[1] * ld[1] + n[2] * ld[2]).max(0.0);
                let nh = (n[0] * half[0] + n[1] * half[1] + n[2] * half[2]).clamp(0.0, 1.0) * SPEC_N as f32;
                let i0 = (nh as usize).min(SPEC_N - 1);
                let spec = spec_lut[i0] + (spec_lut[i0 + 1] - spec_lut[i0]) * (nh - i0 as f32);
                let a = px[3];
                for c in 0..3 {
                    px[c] = (px[c] * (ambient + (1.0 - ambient) * diffuse * intensity * col[c]) + spec * col[c] * a).max(0.0);
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
