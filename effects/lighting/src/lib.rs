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
//!
//! *Second Light* adds another spot (or another direction in Light 3D) with its own colour and
//! strength (Light 3D takes a third and fourth), *All Lights* brightness, colour and shifts move
//! and tint them together, *Ambient Color* tints the unlit part, *Spot Falloff* dims a spot with distance and
//! *Combine* multiplies the picture by the light (default), shows the light alone, or lays it
//! over with Add, Screen or Overlay. No extra buffers are used.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Light", &["Spot Light", "Light 3D"], 0),
    point("light", "Light Position", [0.2, 0.1]),
    point("target", "Target", [0.5, 0.55]),
    slider("cone", "Cone Angle", 25.0, 1.0, 89.0, 5.0, 70.0, 1),
    slider("softness", "Softness %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("intensity", "Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("ambient", "Ambient %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("color", "Color", [1.0, 1.0, 1.0, 1.0]),
    angle("azimuth", "Azimuth", 315.0),
    slider("elevation", "Elevation", 40.0, 1.0, 90.0, 1.0, 90.0, 1),
    slider("depth", "Depth", 5.0, 0.0, 100.0, 0.0, 30.0, 2),
    slider("bump", "Bump Softness", 1.5, 0.0, 50.0, 0.0, 10.0, 1),
    slider("shine", "Shine %", 40.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("shininess", "Shininess", 30.0, 1.0, 200.0, 1.0, 100.0, 0),
    // 1.22.0: a second light, ambient colour, distance falloff and combine modes.
    checkbox("light2On", "Second Light", false),
    point("light2", "Light 2 Position", [0.8, 0.1]),
    point("target2", "Light 2 Target", [0.55, 0.55]),
    color("color2", "Light 2 Color", [0.7, 0.8, 1.0, 1.0]),
    slider("intensity2", "Light 2 Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("azimuth2", "Light 2 Azimuth", 135.0),
    slider("elevation2", "Light 2 Elevation", 30.0, 1.0, 90.0, 1.0, 90.0, 1),
    color("ambientColor", "Ambient Color", [1.0, 1.0, 1.0, 1.0]),
    slider("falloff", "Spot Falloff", 0.0, 0.0, 4.0, 0.0, 2.0, 2),
    popup("combine", "Combine", &["Multiply", "Lights Only", "Add", "Screen", "Overlay"], 0),
    slider("allBright", "All Lights Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("allColor", "All Lights Color", [1.0, 1.0, 1.0, 1.0]),
    point("allShift", "All Lights Shift", [0.5, 0.5]),
    point("aimShift", "All Targets Shift", [0.5, 0.5]),
    slider("diffuse", "Diffuse %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("shine1", "Light 1 Highlight %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("shine2", "Light 2 Highlight %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    checkbox("light3On", "Third Light (3D)", false),
    angle("azimuth3", "Light 3 Azimuth", 232.0),
    slider("elevation3", "Light 3 Elevation", 30.0, 1.0, 90.0, 1.0, 90.0, 1),
    color("color3", "Light 3 Color", [1.0, 1.0, 1.0, 1.0]),
    slider("intensity3", "Light 3 Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    checkbox("light4On", "Fourth Light (3D)", false),
    angle("azimuth4", "Light 4 Azimuth", 128.0),
    slider("elevation4", "Light 4 Elevation", 30.0, 1.0, 90.0, 1.0, 90.0, 1),
    color("color4", "Light 4 Color", [1.0, 1.0, 1.0, 1.0]),
    slider("intensity4", "Light 4 Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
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

/// A spot's cone, worked out once: asking it about a point is a few multiplications.
#[derive(Clone, Copy)]
pub struct Cone {
    target: [f32; 2],
    u: [f32; 2],
    /// One over the ellipse's radius along and across the beam.
    along: f32,
    across: f32,
    /// One over the width of the soft rim.
    rim: f32,
}

impl Cone {
    pub fn new(light: [f32; 2], target: [f32; 2], cone_deg: f32, soft: f32) -> Cone {
        let (bx, by) = (target[0] - light[0], target[1] - light[1]);
        let dist = (bx * bx + by * by).sqrt().max(1.0);
        let r = dist * cone_deg.to_radians().tan();
        let inner = 1.0 - soft.clamp(0.0, 0.99);
        // Stretched along the beam by 1.6 (a slanted cone), centred on the target.
        Cone { target, u: [bx / dist, by / dist], along: 1.0 / (r * 1.6), across: 1.0 / r, rim: 1.0 / (1.0 - inner).max(1e-3) }
    }

    /// How lit point `p` is (0–1).
    #[inline(always)]
    pub fn at(&self, p: [f32; 2]) -> f32 {
        let (dx, dy) = (p[0] - self.target[0], p[1] - self.target[1]);
        let along = (dx * self.u[0] + dy * self.u[1]) * self.along;
        let across = (-dx * self.u[1] + dy * self.u[0]) * self.across;
        let d = (along * along + across * across).sqrt();
        let t = ((1.0 - d) * self.rim).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// How lit point `p` is by a spot from `light` aimed at `target` (0–1).
pub fn spot(p: [f32; 2], light: [f32; 2], target: [f32; 2], cone_deg: f32, soft: f32) -> f32 {
    Cone::new(light, target, cone_deg, soft).at(p)
}

/// The picture channel `v` (premultiplied, alpha `a`) with light `l`, as *Combine* says.
#[inline(always)]
fn combine(mode: usize, v: f32, a: f32, l: f32) -> f32 {
    match mode {
        0 => v * l,
        1 => l * a,
        2 => v + l * a,
        3 => v + l.clamp(0.0, 1.0) * (a - v).max(0.0),
        _ => {
            if v < 0.5 * a {
                2.0 * v * l
            } else {
                a - 2.0 * (a - v).max(0.0) * (1.0 - l).max(0.0)
            }
        }
    }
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
    // All Lights Brightness and Color go over every lamp (ambient light stays as it is).
    let all = (fin(p.f("allBright"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let all_col = p.color("allColor");
    let col = [col[0] * all_col[0], col[1] * all_col[1], col[2] * all_col[2], 1.0];
    let intensity = (fin(p.f("intensity"), 100.0).max(0.0) / 100.0) as f32 * all;
    let ambient = (fin(p.f("ambient"), 20.0).clamp(0.0, 100.0) / 100.0) as f32;
    let two = p.b("light2On");
    let amb_col = p.color("ambientColor");
    let amb = [0, 1, 2].map(|c| ambient * amb_col[c].max(0.0));
    let mode = p.e("combine");
    let strength = |id: &str| (fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let tinted = |id: &str| {
        let c = p.color(id);
        [c[0] * all_col[0], c[1] * all_col[1], c[2] * all_col[2], 1.0]
    };
    let intensity2 = strength("intensity2") * all;
    let col2 = tinted("color2");
    if p.e("mode") == 0 {
        let size = [w as f64, h as f64];
        let spot_at = |light: &str, target: &str, colour: [f32; 4], k: f32| {
            let (mut l, mut t) = (p.point(light, size), p.point(target, size));
            // The shifts move every light, and every target, by their distance from the middle.
            let (shift, aim) = (p.point("allShift", size), p.point("aimShift", size));
            for c in 0..2 {
                l[c] += shift[c] - size[c] * 0.5;
                t[c] += aim[c] - size[c] * 0.5;
            }
            let f = |v: f64| if v.is_finite() { v as f32 } else { 0.0 };
            ([f(l[0]), f(l[1])], [f(t[0]), f(t[1])], [colour[0] * k, colour[1] * k, colour[2] * k])
        };
        let mut spots = vec![spot_at("light", "target", col, intensity)];
        if two {
            spots.push(spot_at("light2", "target2", col2, intensity2));
        }
        let falloff = (fin(p.f("falloff"), 0.0).clamp(0.0, 4.0)) as f32;
        let cone = fin(p.f("cone"), 25.0).clamp(1.0, 89.0) as f32;
        let soft = (fin(p.f("softness"), 40.0).clamp(0.0, 100.0) / 100.0) as f32;
        let spots: Vec<_> = spots.into_iter().map(|(l, t, colour)| (Cone::new(l, t, cone, soft), l, (t[0] - l[0]).powi(2) + (t[1] - l[1]).powi(2), colour)).collect();
        // The usual case, one spot multiplying the picture, on its own short loop.
        if let ([(cone, _, _, colour)], 0, true) = (spots.as_slice(), mode, falloff == 0.0) {
            let (cone, lift) = (*cone, colour.map(|c| (1.0 - ambient) * c));
            majestic_core::par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let k = cone.at([(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5]);
                    for c in 0..3 {
                        px[c] *= amb[c] + lift[c] * k;
                    }
                }
            });
            return Ok(());
        }
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let q = [(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5];
                let mut sum = [0.0f32; 3];
                for (cone, l, reach, colour) in &spots {
                    let mut k = cone.at(q);
                    if falloff > 0.0 && k > 0.0 {
                        // Full at the target's distance from the light, less further out.
                        let (dx, dy) = (q[0] - l[0], q[1] - l[1]);
                        k *= (reach.max(1.0) / (dx * dx + dy * dy).max(1.0)).powf(falloff * 0.5).min(4.0);
                    }
                    for c in 0..3 {
                        sum[c] += k * colour[c];
                    }
                }
                let a = px[3];
                for c in 0..3 {
                    px[c] = combine(mode, px[c], a, amb[c] + (1.0 - ambient) * sum[c]).max(0.0);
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
    // Each light: direction towards it (screen x right, y down, z out of the screen), the half
    // way vector for its highlight, and its colour times strength.
    let lamp = |az: &str, el: &str, daz: f64, del: f64, colour: [f32; 4], k: f32| {
        let az = (fin(p.f(az), daz) as f32).to_radians();
        let el = (fin(p.f(el), del).clamp(1.0, 90.0) as f32).to_radians();
        let ld = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
        let hx = [ld[0], ld[1], ld[2] + 1.0];
        let n = (hx[0] * hx[0] + hx[1] * hx[1] + hx[2] * hx[2]).sqrt().max(1e-6);
        // The last value scales this lamp's highlight.
        (ld, hx.map(|v| v / n), [colour[0], colour[1], colour[2]], k, 1.0f32)
    };
    let mut lamps = vec![lamp("azimuth", "elevation", 315.0, 40.0, col, intensity)];
    if two {
        lamps.push(lamp("azimuth2", "elevation2", 135.0, 30.0, col2, intensity2));
    }
    lamps[0].4 = strength("shine1");
    if two {
        lamps[1].4 = strength("shine2");
    }
    if p.b("light3On") {
        lamps.push(lamp("azimuth3", "elevation3", 232.0, 30.0, tinted("color3"), strength("intensity3") * all));
    }
    if p.b("light4On") {
        lamps.push(lamp("azimuth4", "elevation4", 128.0, 30.0, tinted("color4"), strength("intensity4") * all));
    }
    // Diffuse scales the lamps' matte light, not their highlights.
    let diffuse_k = strength("diffuse");
    for l in &mut lamps {
        l.3 *= diffuse_k;
    }
    let shine = (fin(p.f("shine"), 40.0).max(0.0) / 100.0) as f32;
    let shininess = fin(p.f("shininess"), 30.0).clamp(1.0, 200.0) as f32;
    // The highlight `(n·h)^shininess` from a table: `powf` per pixel is the costliest call in
    // EffectCraft's plug-in interpreter.
    const SPEC_N: usize = 1024;
    let spec_lut: Vec<f32> = (0..=SPEC_N).map(|i| (i as f32 / SPEC_N as f32).powf(shininess) * shine * all).collect();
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
                let (mut light, mut glint) = (amb, [0.0f32; 3]);
                for (ld, half, colour, k, gloss) in &lamps {
                    let diffuse = (n[0] * ld[0] + n[1] * ld[1] + n[2] * ld[2]).max(0.0);
                    let nh = (n[0] * half[0] + n[1] * half[1] + n[2] * half[2]).clamp(0.0, 1.0) * SPEC_N as f32;
                    let i0 = (nh as usize).min(SPEC_N - 1);
                    let spec = spec_lut[i0] + (spec_lut[i0 + 1] - spec_lut[i0]) * (nh - i0 as f32);
                    for c in 0..3 {
                        light[c] += (1.0 - ambient) * diffuse * k * colour[c];
                        glint[c] += spec * gloss * colour[c];
                    }
                }
                let a = px[3];
                for c in 0..3 {
                    px[c] = (combine(mode, px[c], a, light[c]) + glint[c] * a).max(0.0);
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
