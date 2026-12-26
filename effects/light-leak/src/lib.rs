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
//! *Edge to Center* colouring runs each blob from *Color 1* at its rim through *Color 2* to
//! *Color 3* in the middle; *Noise Amount* warps the blobs into ragged, boiling shapes;
//! *Glow* adds a wide halo around the light above *Glow Threshold*.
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

use majestic_core::fast;
use majestic_core::noise::{Gradient, hash2, unit};
use majestic_core::finish::{LIGHT, SCREEN_FIRST};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, popup, slider, join, angle, point};
use majestic_core::pyramid::up2;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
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
    popup("blend", "Blend Mode", SCREEN_FIRST, 0),
    popup("output", "Output", &["Over the Layer", "Light Only"], 0),
    color("leakColor", "Leak Color", [1.0, 1.0, 1.0, 1.0]),
    slider("leakGamma", "Leak Gamma", 1.0, 0.1, 10.0, 0.2, 4.0, 2),
    slider("leakGain", "Scale Lights %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("leakLift", "Offset Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    popup("coloring", "Blob Coloring", &["One Color Each", "Edge to Center"], 0),
    slider("midpoint", "Color Midpoint %", 50.0, 1.0, 99.0, 1.0, 99.0, 0),
    slider("softness", "Softness %", 100.0, 5.0, 400.0, 10.0, 200.0, 0),
    slider("blobHeight", "Blob Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    angle("blobAngle", "Blob Angle", 0.0),
    slider("noiseAmp", "Noise Amount %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("noiseFreq", "Noise Frequency", 3.0, 0.1, 100.0, 0.5, 12.0, 2),
    slider("noiseDetail", "Noise Detail %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("noiseBoil", "Noise Boil Speed", 1.0, 0.0, 100.0, 0.0, 5.0, 2),
    slider("flickerRate", "Flicker Speed", 1.0, 0.0, 100.0, 0.0, 5.0, 2),
    slider("jitter", "Random Motion %", 0.0, 0.0, 200.0, 0.0, 50.0, 1),
    slider("jitterRate", "Random Motion Speed", 4.0, 0.0, 100.0, 0.0, 20.0, 1),
    point("shift", "Shift", [0.5, 0.5]),
    slider("glow", "Glow %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    // Percent of the frame width.
    slider("glowWidth", "Glow Width %", 10.0, 0.0, 100.0, 0.0, 40.0, 1),
    slider("glowThreshold", "Glow Threshold %", 40.0, 0.0, 400.0, 0.0, 100.0, 0),
    // The blobs of each of the three colours, on their own.
    slider("size1", "Color 1 Blob Size %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("bright1", "Color 1 Blob Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("speed1", "Color 1 Blob Speed %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("size2", "Color 2 Blob Size %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("bright2", "Color 2 Blob Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("speed2", "Color 2 Blob Speed %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("size3", "Color 3 Blob Size %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("bright3", "Color 3 Blob Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("speed3", "Color 3 Blob Speed %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("noiseHeight", "Noise Height %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    // Added in 1.24: each colour group turned and moved on its own.
    angle("angle1", "Color 1 Blob Angle", 0.0),
    point("shift1", "Color 1 Blob Shift", [0.5, 0.5]),
    angle("angle2", "Color 2 Blob Angle", 0.0),
    point("shift2", "Color 2 Blob Shift", [0.5, 0.5]),
    angle("angle3", "Color 3 Blob Angle", 0.0),
    point("shift3", "Color 3 Blob Shift", [0.5, 0.5]),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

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
    let rate = 3.0 * p.f("flickerRate") as f32;
    let height = (p.f("blobHeight") / 100.0) as f32;
    let turn = p.f("blobAngle").to_radians() as f32;
    let jitter = (p.f("jitter") / 100.0) as f32 * w;
    let jt = t * p.f("jitterRate") as f32;
    let sh = p.point("shift", [f64::from(w), f64::from(h)]);
    let shift = [fin(sh[0] - f64::from(w) * 0.5, 0.0) as f32, fin(sh[1] - f64::from(h) * 0.5, 0.0) as f32];
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let edges = p.b("edges");
    let g = Gradient::new(seed);
    let cols = [p.color("color1"), p.color("color2"), p.color("color3")];
    (0..n)
        .map(|i| {
            let hh = hash2(i, 0x1ea, seed);
            let z = i as f32 * 13.7;
            let element = (i % 3) as usize;
            let own = |ids: [&str; 3]| (p.f(ids[element]) / 100.0) as f32;
            let tt = t * speed * own(["speed1", "speed2", "speed3"]);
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
            let r = size * (0.6 + 0.6 * unit(hh ^ 0x33)) * 0.5 * own(["size1", "size2", "size3"]);
            let a = unit(hh ^ 0x44) * std::f32::consts::PI + turn + p.f(["angle1", "angle2", "angle3"][element]).to_radians() as f32;
            let moved = p.point(["shift1", "shift2", "shift3"][element], [f64::from(w), f64::from(h)]);
            let moved = [fin(moved[0] - f64::from(w) * 0.5, 0.0) as f32, fin(moved[1] - f64::from(h) * 0.5, 0.0) as f32];
            let breathe = (1.0 - flicker * (0.5 + 0.5 * g.fbm(t * rate + z, 4.4, z, 2.0, 0.5) * 1.6).clamp(0.0, 1.0)) * own(["bright1", "bright2", "bright3"]);
            let shake = if jitter > 0.0 { [g.fbm(jt + z, 17.3, z, 1.0, 0.5), g.fbm(jt + z, 23.9, z, 1.0, 0.5)] } else { [0.0; 2] };
            let c = cols[element];
            let at = [u * w + shift[0] + moved[0] + shake[0] * jitter, v * h + shift[1] + moved[1] + shake[1] * jitter];
            Blob { c: at, r: [fast::max(r * 1.4, 1e-3), fast::max(r * 0.8 * height, 1e-3)], cos: a.cos(), sin: a.sin(), light: [c[0] * breathe, c[1] * breathe, c[2] * breathe] }
        })
        .collect()
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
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
    let t = fin(time, 0.0) as f32;
    let bl = blobs(p, wf, hf, t);
    // Quarter-size grid (pixel centres in buffer coordinates), then two doublings.
    let (w2, h2) = (w.div_ceil(2), h.div_ceil(2));
    let (w4, h4) = (w2.div_ceil(2), h2.div_ceil(2));
    let mut small = Image::new(w4, h4);
    // A Gaussian's exponent, sharpened (soft < 100 %) or spread.
    let power = (100.0 / p.f("softness")) as f32;
    let ramp = (p.e("coloring") == 1).then(|| [p.color("color1"), p.color("color2"), p.color("color3")]);
    let mid = (p.f("midpoint") / 100.0) as f32;
    let warp = (p.f("noiseAmp") / 100.0) as f32 * 0.08 * wf;
    let freq = p.f("noiseFreq") as f32 / wf;
    let tall = (100.0 / p.f("noiseHeight")) as f32;
    let octaves = 1.0 + 3.0 * (p.f("noiseDetail") / 100.0) as f32;
    let boil = t * p.f("noiseBoil") as f32 * 0.3;
    let grain = Gradient::new(0x1eac ^ fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let tint = p.color("leakColor");
    let plain = warp == 0.0 && power == 1.0 && ramp.is_none() && tint[..3] == [1.0; 3];
    par::each(&mut small.data, |i, o| {
        if plain {
            let (x, y) = (((i % w4) as f32 + 0.5) * 4.0, ((i / w4) as f32 + 0.5) * 4.0);
            let mut acc = [0.0f32; 3];
            for b in &bl {
                let (dx, dy) = (x - b.c[0], y - b.c[1]);
                let (a, c) = ((dx * b.cos + dy * b.sin) / b.r[0], (-dx * b.sin + dy * b.cos) / b.r[1]);
                let k = fast::exp(-(a * a + c * c) / 2.0);
                for (a, l) in acc.iter_mut().zip(&b.light) {
                    *a += l * k;
                }
            }
            *o = [acc[0] * intensity, acc[1] * intensity, acc[2] * intensity, 0.0];
            return;
        }
        let (mut x, mut y) = (((i % w4) as f32 + 0.5) * 4.0, ((i / w4) as f32 + 0.5) * 4.0);
        if warp > 0.0 {
            let (nx, ny) = (x * freq, y * freq * tall);
            x += warp * grain.fbm(nx, ny, boil, octaves, 0.6);
            y += warp * grain.fbm(nx + 31.7, ny + 11.9, boil, octaves, 0.6);
        }
        let mut acc = [0.0f32; 3];
        for b in &bl {
            let (dx, dy) = (x - b.c[0], y - b.c[1]);
            let (a, c) = ((dx * b.cos + dy * b.sin) / b.r[0], (-dx * b.sin + dy * b.cos) / b.r[1]);
            let mut d2 = a * a + c * c;
            if power != 1.0 {
                d2 = d2.powf(power);
            }
            let k = fast::exp(-d2 / 2.0);
            match &ramp {
                None => {
                    for (a, l) in acc.iter_mut().zip(&b.light) {
                        *a += l * k;
                    }
                }
                // Color 1 at the rim, Color 2 at the midpoint, Color 3 in the middle; the
                // blob's flicker is its own colour's strength.
                Some(cols) => {
                    let (from, to, f) = if k < mid { (cols[0], cols[1], k / mid) } else { (cols[1], cols[2], (k - mid) / (1.0 - mid)) };
                    let top = fast::max(fast::max(b.light[0], b.light[1]), b.light[2]);
                    for j in 0..3 {
                        acc[j] += (from[j] + (to[j] - from[j]) * f) * top * k;
                    }
                }
            }
        }
        *o = [acc[0] * intensity * tint[0], acc[1] * intensity * tint[1], acc[2] * intensity * tint[2], 0.0];
    });
    let inv_gamma = (1.0 / p.f("leakGamma")) as f32;
    let (gain, lift) = ((p.f("leakGain") / 100.0) as f32, (p.f("leakLift") / 100.0) as f32);
    if inv_gamma != 1.0 || gain != 1.0 || lift != 0.0 {
        par::each(&mut small.data, |_, o| {
            for v in o.iter_mut().take(3) {
                let g = if inv_gamma != 1.0 { fast::min(fast::max(*v, 0.0).powf(inv_gamma), 65_504.0) } else { *v };
                *v = fast::max(g * gain + lift * fast::max(1.0 - g, 0.0), 0.0);
            }
        });
    }
    let glow = (p.f("glow") / 100.0) as f32;
    let sigma = p.f("glowWidth") / 100.0 * w as f64 / 4.0;
    if glow > 0.0 && sigma > 0.0 {
        let over = (p.f("glowThreshold") / 100.0) as f32;
        let mut bright = small.clone();
        par::each(&mut bright.data, |_, o| *o = o.map(|v| fast::max(v - over, 0.0)));
        majestic_core::blur::gaussian(&mut bright, sigma, sigma);
        for (o, b) in small.data.iter_mut().zip(&bright.data) {
            for j in 0..3 {
                o[j] += b[j] * glow;
            }
        }
    }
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
