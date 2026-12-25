//! # M_LightLeak
//!
//! Film light leaks: big soft blooms of coloured light drifting across the frame, as when light
//! gets into a camera or onto the film at the end of a roll.
//!
//! *Blobs* glows, each a stretched Gaussian `exp(−d²/2r²)` of radius *Size* % of the frame
//! diagonal (60–120 % of it, per blob), coloured *Color 1/2/3* in turn. Their centres wander
//! along smooth noise paths at *Drift Speed* (from the frame edges inwards with *Enter From
//! Edges*), and each breathes with *Flicker*. The light is smooth, so it is worked out on a
//! quarter-size grid and scaled up (no visible difference, a sixteenth of the work).
//!
//! Laid over the picture with Screen or Add at *Intensity*, or alone with *Output*.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{Gradient, hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, popup, slider};
use majestic_core::pyramid::up2;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    slider("intensity", "Intensity %", 80.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blobs", "Blobs", 3.0, 1.0, 12.0, 1.0, 8.0, 0),
    slider("size", "Size %", 35.0, 1.0, 300.0, 5.0, 100.0, 0),
    slider("speed", "Drift Speed", 0.15, 0.0, 10.0, 0.0, 1.0, 3),
    slider("flicker", "Flicker %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("color1", "Color 1", [1.0, 0.45, 0.1, 1.0]),
    color("color2", "Color 2", [1.0, 0.15, 0.35, 1.0]),
    color("color3", "Color 3", [1.0, 0.85, 0.35, 1.0]),
    checkbox("edges", "Enter From Edges", true),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("blend", "Blend Mode", &["Screen", "Add"], 0),
    popup("output", "Output", &["Over the Layer", "Light Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lightleak",
    name: "M_LightLeak",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Film light leaks: soft coloured blooms drifting in from the edges, breathing and flickering.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// One blob at a moment: centre and radii (buffer px), turn, colour × brightness.
#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub c: [f32; 2],
    pub r: [f32; 2],
    pub cos: f32,
    pub sin: f32,
    pub light: [f32; 3],
}

pub fn blobs(p: &Params, w: f32, h: f32, t: f32) -> Vec<Blob> {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let n = fin(p.f("blobs"), 3.0).clamp(1.0, 12.0) as u32;
    let size = (fin(p.f("size"), 35.0).clamp(1.0, 300.0) / 100.0) as f32 * (w * w + h * h).sqrt();
    let speed = fin(p.f("speed"), 0.15).clamp(0.0, 10.0) as f32;
    let flicker = (fin(p.f("flicker"), 25.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let edges = p.b("edges");
    let g = Gradient::new(seed);
    let cols = [p.color("color1"), p.color("color2"), p.color("color3")];
    (0..n)
        .map(|i| {
            let hh = hash2(i, 0x1ea, seed);
            let z = i as f32 * 13.7;
            let tt = t * speed;
            // A wandering point in 0–1 (fbm is about ±0.6).
            let mut u = (0.5 + g.fbm(tt + z, 0.3, z, 2.0, 0.5) * 0.9).clamp(0.0, 1.0);
            let mut v = (0.5 + g.fbm(tt + z, 9.1, z, 2.0, 0.5) * 0.9).clamp(0.0, 1.0);
            if edges {
                // Pushed towards the nearest edge: leaks come from outside the frame.
                let side = (unit(hh) * 4.0) as u32;
                match side {
                    0 => u *= 0.25,
                    1 => u = 1.0 - (1.0 - u) * 0.25,
                    2 => v *= 0.25,
                    _ => v = 1.0 - (1.0 - v) * 0.25,
                }
            }
            let r = size * (0.6 + 0.6 * unit(hh ^ 0x33)) * 0.5;
            let a = unit(hh ^ 0x44) * std::f32::consts::PI;
            let breathe = 1.0 - flicker * (0.5 + 0.5 * g.fbm(t * 3.0 + z, 4.4, z, 2.0, 0.5) * 1.6).clamp(0.0, 1.0);
            let c = cols[(i % 3) as usize];
            Blob { c: [u * w, v * h], r: [r * 1.4, r * 0.8], cos: a.cos(), sin: a.sin(), light: [c[0] * breathe, c[1] * breathe, c[2] * breathe] }
        })
        .collect()
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let intensity = (fin(p.f("intensity"), 80.0).max(0.0) / 100.0) as f32;
    let only = p.e("output") == 1;
    if w == 0 || h == 0 || (intensity <= 0.0 && !only) {
        return Ok(());
    }
    let (wf, hf) = (w as f32, h as f32);
    let bl = blobs(p, wf, hf, fin(time, 0.0) as f32);
    // Quarter-size grid (pixel centres in buffer coordinates), then two doublings.
    let (w2, h2) = (w.div_ceil(2), h.div_ceil(2));
    let (w4, h4) = (w2.div_ceil(2), h2.div_ceil(2));
    let mut small = Image::new(w4, h4);
    par::each(&mut small.data, |i, o| {
        let (x, y) = (((i % w4) as f32 + 0.5) * 4.0, ((i / w4) as f32 + 0.5) * 4.0);
        let mut acc = [0.0f32; 3];
        for b in &bl {
            let (dx, dy) = (x - b.c[0], y - b.c[1]);
            let (a, c) = ((dx * b.cos + dy * b.sin) / b.r[0], (-dx * b.sin + dy * b.cos) / b.r[1]);
            let k = (-(a * a + c * c) / 2.0).exp();
            for (a, l) in acc.iter_mut().zip(&b.light) {
                *a += l * k;
            }
        }
        *o = [acc[0] * intensity, acc[1] * intensity, acc[2] * intensity, 0.0];
    });
    let big = up2(&up2(&small, w2, h2), w, h);
    let add = p.e("blend") == 1;
    par::rows(frame.pixels, w, |y0, band| {
        for (px, l) in band.iter_mut().zip(&big.data[y0 * w..]) {
            let a = l[0].max(l[1]).max(l[2]).clamp(0.0, 1.0);
            if only {
                *px = [l[0], l[1], l[2], a];
                continue;
            }
            for j in 0..3 {
                px[j] = if add { px[j] + l[j] } else { px[j] + l[j] - px[j] * l[j].min(1.0) };
            }
            px[3] = px[3].max(a);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
