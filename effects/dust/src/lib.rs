//! # M_Dust
//!
//! * **Dust**: *Count* motes floating in the air, as seen in a beam of light. Each has a depth:
//!   near ones are bigger, softer (out of focus) and move faster; far ones are small, sharp
//!   and slow. They drift with *Wind* and wander along smooth noise paths (*Turbulence*),
//!   wrapping around the frame, and glint now and then.
//! * **Static**: video static: new random grain on every frame, black-and-white or coloured
//!   (*Color Static*), *Amount* % laid over the picture with *Grain Size* px grains.
//!
//! Positions and grain come from seeded hashes of the mote, the frame and *Seed*, so renders
//! repeat.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::Fraction as _;
use majestic_core::fast::sin_turns;
use majestic_core::finish::hue_sat;
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Kind", &["Dust", "Static"], 0),
    slider("count", "Count", 300.0, 0.0, 10_000.0, 0.0, 2000.0, 0),
    slider("size", "Size", 3.0, 0.3, 100.0, 0.5, 15.0, 1),
    slider("wind", "Wind", 15.0, 0.0, 2000.0, 0.0, 200.0, 1),
    angle("windDir", "Wind Direction", 100.0),
    slider("turbulence", "Turbulence", 40.0, 0.0, 1000.0, 0.0, 200.0, 1),
    slider("brightness", "Brightness %", 70.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [1.0, 0.96, 0.88, 1.0]),
    slider("amount", "Amount % (Static)", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("grain", "Grain Size (Static)", 1.0, 1.0, 20.0, 1.0, 6.0, 0),
    checkbox("colorStatic", "Color Static", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("varyHue", "Vary Hue %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varySat", "Vary Saturation %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varyBright", "Vary Brightness %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softness", "Softness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("varySpeed", "Vary Drift Speed %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("varyAngle", "Vary Drift Angle", 20.0, 0.0, 360.0, 0.0, 180.0, 1),
    // Depth ranges (far to near) per second.
    slider("depthDrift", "Depth Drift", 0.0, -10.0, 10.0, -1.0, 1.0, 3),
    slider("nearFade", "Near Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("turbScale", "Turbulence Scale %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    slider("turbSpeed", "Turbulence Speed %", 100.0, -1000.0, 1000.0, 0.0, 400.0, 0),
    slider("turbX", "Turbulence X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("turbY", "Turbulence Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("turbOctaves", "Turbulence Octaves", 2.0, 1.0, 6.0, 1.0, 6.0, 1),
    slider("flicker", "Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerSpeed", "Flicker Speed", 8.0, 0.0, 120.0, 0.0, 40.0, 1),
    slider("flickerRandom", "Flicker Randomness %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("glint", "Glint %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("depthBlur", "Depth Blur %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("focus", "Focus Depth %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dof", "Depth Of Field %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("combine", "Combine", &["Add", "Screen", "Multiply", "Difference", "Overlay", "Dust Only"], 0),
    slider("monoNoise", "Mono Noise % (Static)", 0.0, 0.0, 200.0, 0.0, 50.0, 1),
    slider("colorNoise", "Color Noise % (Static)", 0.0, 0.0, 200.0, 0.0, 50.0, 1),
    color("staticTint", "Noise Color (Static)", [1.0, 1.0, 1.0, 1.0]),
    slider("varyTurb", "Vary Turbulence %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerOctaves", "Flicker Octaves", 1.0, 1.0, 6.0, 1.0, 4.0, 0),
    // Added in 1.24.
    slider("perspective", "Perspective %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.dust",
    name: "M_Dust",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Floating dust motes with depth, wind and glints, or animated video static.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let t = fin(time, 0.0) as f32;
    if p.e("mode") == 1 {
        let amount = (fin(p.f("amount"), 35.0).clamp(0.0, 100.0) / 100.0) as f32;
        let g = (fin(p.f("grain"), 1.0).clamp(1.0, 20.0) as f32 * s).max(1.0) as usize;
        let colored = p.b("colorStatic");
        let fr = (t * 1000.0).round() as i64 as u32;
        let (mono, chroma) = ((p.f("monoNoise") / 100.0) as f32, (p.f("colorNoise") / 100.0) as f32);
        let tint = p.color("staticTint");
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (gx, gy) = ((i % w / g) as u32, ((y0 + i / w) / g) as u32);
                let hh = hash2(gx, gy ^ fr.rotate_left(13), seed);
                let n = if colored { [unit(hh), unit(hash32(hh)), unit(hash32(hh ^ 1))] } else { [unit(hh); 3] };
                let a = px[3];
                for c in 0..3 {
                    px[c] += (n[c] * tint[c] * a - px[c]) * amount;
                }
                // Noise added around zero, on top of the mix.
                if mono > 0.0 || chroma > 0.0 {
                    let grain = unit(hash32(hh ^ 2)) - 0.5;
                    for c in 0..3 {
                        let own = unit(hash32(hh ^ (3 + c as u32))) - 0.5;
                        px[c] = (px[c] + (grain * mono + own * chroma) * tint[c] * a).max(0.0);
                    }
                }
            }
        });
        return Ok(());
    }
    let (wf, hf) = (w as f32, h as f32);
    let n = fin(p.f("count"), 300.0).clamp(0.0, 10_000.0) as u32;
    let size = fin(p.f("size"), 3.0).max(0.3) as f32 * s;
    let wind = fin(p.f("wind"), 15.0).max(0.0) as f32 * s;
    let wd = (fin(p.f("windDir"), 100.0) as f32).to_radians();
    let (wx, wy) = (wd.sin() * wind, -wd.cos() * wind);
    let turb = fin(p.f("turbulence"), 40.0).max(0.0) as f32 * s;
    let bright = (fin(p.f("brightness"), 70.0).max(0.0) / 100.0) as f32;
    let col = p.color("color");
    let noise = Gradient::new(seed);
    let pct = |id: &str| (p.f(id) / 100.0) as f32;
    let (vary_hue, vary_sat, vary_bright) = (pct("varyHue"), pct("varySat"), pct("varyBright"));
    let colored = vary_hue > 0.0 || vary_sat > 0.0;
    let softness = pct("softness");
    let (vary_speed, vary_angle) = (pct("varySpeed"), (p.f("varyAngle") as f32).to_radians());
    let drift = p.f("depthDrift") as f32;
    let near_fade = pct("nearFade");
    let (turb_scale, turb_speed) = (1.0 / pct("turbScale"), 0.15 * pct("turbSpeed"));
    let (turb_x, turb_y, octaves) = (pct("turbX"), pct("turbY"), p.f("turbOctaves") as f32);
    let (flicker, flicker_t, flicker_random) = (pct("flicker"), t * p.f("flickerSpeed") as f32, pct("flickerRandom"));
    let glint_amount = pct("glint");
    let vary_turb = pct("varyTurb");
    let flicks = p.f("flickerOctaves").round().clamp(1.0, 6.0) as u32;
    let (blur, focus, dof) = (pct("depthBlur"), pct("focus"), pct("dof"));
    let perspective = pct("perspective");
    let mut motes = Vec::with_capacity(n as usize);
    for i in 0..n {
        let hh = hash2(i, 0xd057, seed);
        let depth = unit(hash32(hh ^ 1)); // 0 far … 1 near
        // Drifting in depth, motes come back at the far (or near) end, faded out in between.
        let (depth, ends) = if drift == 0.0 {
            (depth, 1.0)
        } else {
            let d = (depth + drift * t).fraction();
            (d, (d.min(1.0 - d) * 8.0).min(1.0))
        };
        let speed = (0.3 + depth * 1.4) * (1.0 + vary_speed * (unit(hash32(hh ^ 5)) * 2.0 - 1.0));
        let r = size * (0.4 + depth * 2.0);
        let soft = ((0.3 + depth * 0.7) * softness).min(4.0);
        // Out of the depth of field: wider and fainter.
        let wider = 1.0 + blur * 4.0 * ((depth - focus).abs() - dof * 0.5).max(0.0);
        let r = r * wider;
        let z = i as f32 * 0.37;
        let at = t * turb_speed * turb_scale + z;
        let turb = turb * (1.0 + vary_turb * (unit(hash32(hh ^ 11)) * 2.0 - 1.0));
        let jx = noise.fbm(at, 0.5, z, octaves, 0.5) * turb * turb_x;
        let jy = noise.fbm(at, 7.5, z, octaves, 0.5) * turb * turb_y;
        let pad = r * 3.0 + turb * turb_x.max(turb_y);
        let (wx, wy) = if vary_angle > 0.0 {
            let a = vary_angle * (unit(hash32(hh ^ 6)) - 0.5);
            (wx * a.cos() - wy * a.sin(), wx * a.sin() + wy * a.cos())
        } else {
            (wx, wy)
        };
        let (pw, ph) = (wf + 2.0 * pad, hf + 2.0 * pad);
        let cx = (unit(hh) * pw + wx * speed * t + jx).rem_euclid(pw) - pad;
        let cy = (unit(hash32(hh ^ 2)) * ph + wy * speed * t + jy).rem_euclid(ph) - pad;
        // Seen through a lens: near motes sit farther from the middle, so with Depth Drift
        // they stream past the camera.
        let (cx, cy) = if perspective > 0.0 {
            let zoom = 1.0 + 3.0 * perspective * depth * depth;
            (wf * 0.5 + (cx - wf * 0.5) * zoom, hf * 0.5 + (cy - hf * 0.5) * zoom)
        } else {
            (cx, cy)
        };
        let glint = 1.0 + 2.0 * glint_amount * sin_turns(t * (0.3 + unit(hash32(hh ^ 3))) + unit(hash32(hh ^ 4))).max(0.0).powi(8);
        let mut k = bright * (0.35 + 0.65 * (1.0 - depth * 0.5)) * glint * ends / (wider * wider);
        k *= (1.0 - vary_bright * unit(hash32(hh ^ 7))) * (1.0 - near_fade * depth * depth);
        if flicker > 0.0 {
            let beat = sin_turns(flicker_t + unit(hash32(hh ^ 8)));
            let jumpy = unit(hash2(flicker_t.floor() as i64 as u32, i, seed ^ 0xf1)) * 2.0 - 1.0;
            let mut wave = beat + (jumpy - beat) * flicker_random;
            // Faster, weaker copies on top.
            let mut total = 1.0f32;
            for o in 1..flicks {
                let amp = 0.5f32.powi(o as i32);
                let fast_t = flicker_t * (1u32 << o) as f32;
                wave += amp * (unit(hash2(fast_t.floor() as i64 as u32, i, seed ^ (0xf2 + o))) * 2.0 - 1.0);
                total += amp;
            }
            k *= 1.0 - flicker * (0.5 + 0.5 * wave / total);
        }
        let tint = if colored {
            let turn = f64::from((unit(hash32(hh ^ 9)) - 0.5) * vary_hue) * 360.0;
            let sat = 1.0 + (unit(hash32(hh ^ 10)) * 2.0 - 1.0) * vary_sat;
            hue_sat(turn, sat).map(|row| (row[0] * col[0] + row[1] * col[1] + row[2] * col[2]).max(0.0))
        } else {
            [col[0], col[1], col[2]]
        };
        let rr = r * (1.0 + soft);
        let (x0, x1) = ((cx - rr).floor().max(0.0) as usize, ((cx + rr).ceil().max(0.0) as usize).min(w));
        let (y0, y1) = ((cy - rr).floor().max(0.0) as usize, ((cy + rr).ceil().max(0.0) as usize).min(h));
        motes.push((cx, cy, r, rr, soft, k, x0, x1, y0, y1, tint));
    }
    // Each band of rows draws its own rows of every mote, in the same order. Motes of one colour
    // only need their strength summed; varied colours need three channels.
    let combine = p.e("combine");
    let lanes = if colored { 3 } else { 1 };
    majestic_core::par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        let mut light = vec![0.0f32; band.len() * lanes];
        for &(cx, cy, r, rr, soft, k, x0, x1, y0, y1, tint) in &motes {
            for y in y0.max(b0)..y1.min(b1) {
                for x in x0..x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let v = ((rr - d) / (rr - r * (1.0 - soft)).max(0.5)).clamp(0.0, 1.0);
                    let i = ((y - b0) * w + x) * lanes;
                    if colored {
                        if let Some(o) = light.get_mut(i..i + 3) {
                            for c in 0..3 {
                                o[c] += v * v * k * tint[c];
                            }
                        }
                    } else if let Some(o) = light.get_mut(i) {
                        *o += v * v * k;
                    }
                }
            }
        }
        // The usual case (one colour, added) stays a plain loop over the frame.
        if !colored && combine == 0 {
            for (px, l) in band.iter_mut().zip(&light) {
                if *l <= 0.0 {
                    continue;
                }
                for c in 0..3 {
                    px[c] += l * col[c];
                }
                px[3] = px[3].max(l.min(1.0));
            }
            return;
        }
        for (px, l) in band.iter_mut().zip(light.chunks_exact(lanes)) {
            let (g, a) = match *l {
                [r, g, b] => ([r, g, b], r.max(g).max(b)),
                [v, ..] => ([v * col[0], v * col[1], v * col[2]], v),
                [] => continue,
            };
            if combine == 5 {
                *px = [g[0], g[1], g[2], a.clamp(0.0, 1.0)];
                continue;
            }
            if a <= 0.0 {
                continue;
            }
            for c in 0..3 {
                let (u, v) = (px[c], g[c]);
                px[c] = match combine {
                    1 => u + v.min(1.0) * (1.0 - u).max(0.0),
                    // Where there is dust, the picture takes its colour.
                    2 => u * (1.0 + (v - 1.0) * a.min(1.0)),
                    3 => (u - v).abs(),
                    4 if u < 0.5 => u + 2.0 * u * v,
                    4 => u + 2.0 * v * (1.0 - u).max(0.0),
                    _ => u + v,
                };
            }
            px[3] = px[3].max(a.min(1.0));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
