//! # M_FilmDamage
//!
//! The wear of old projected film, new on every frame:
//!
//! * **Gate weave**: the frame drifts a little, as film does in a projector gate (smooth noise
//!   over time, ± *Weave* px).
//! * **Flicker**: the brightness of each frame varies by up to ± *Flicker* %.
//! * **Scratches**: thin vertical lines down the whole frame. Each scratch keeps its place for
//!   a couple of seconds (a scratch runs along the reel), shaking by a pixel or two from frame
//!   to frame and coming and going in strength.
//! * **Dust**: specks, mostly small, a few larger, in different places on every frame.
//! * **Hair**: now and then (*Hair Chance* % of frames) a thin curved hair across the frame.
//!
//!
//! The film look and burn kit (1.20.0):
//!
//! * **Fade** %: faded print colour (less saturation, lifted blacks, a warm cast).
//! * **Softness**: an old lens / generation-loss blur (px). **Vignette** %: darker corners.
//! * **Stains** %: brownish blotches (thresholded fractal noise), each staying a second or so.
//! * **Flashes** %: warm light-leak flashes washing in and out (two drifting blobs, orange at
//!   the rim, hot at the core), as when the film is fogged near a splice.
//! * **Sprockets**: the film's edges with sprocket holes on both sides, as if the gate were
//!   opened wide. **Leader Marks**: now and then a punched sync hole flashes in a corner.
//! * **Grain** %: fresh grain every frame, strongest in the mid-tones.
//!
//! Damage is dark (dirt on the print), light (dirt on the negative) or mixed. All randomness is
//! hashed from the frame time and *Seed*, so a frame always renders the same. *Amount* scales
//! everything at once.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scratches", "Scratches", 4.0, 0.0, 50.0, 0.0, 20.0, 0),
    slider("scratchOpacity", "Scratch Opacity %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dust", "Dust (specks per frame)", 30.0, 0.0, 2000.0, 0.0, 200.0, 0),
    slider("dustSize", "Dust Size", 3.0, 0.5, 50.0, 0.5, 12.0, 1),
    slider("hair", "Hair Chance %", 10.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flicker", "Flicker %", 6.0, 0.0, 100.0, 0.0, 30.0, 1),
    slider("weave", "Gate Weave", 1.5, 0.0, 100.0, 0.0, 10.0, 1),
    popup("tone", "Damage", &["Dark", "Light", "Mixed"], 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    // 1.20.0: film look and burn kit.
    slider("fade", "Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softness", "Softness", 0.0, 0.0, 50.0, 0.0, 6.0, 1),
    slider("vignette", "Vignette %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stains", "Stains %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flashes", "Flashes %", 0.0, 0.0, 300.0, 0.0, 150.0, 0),
    checkbox("sprockets", "Sprockets", false),
    checkbox("leader", "Leader Marks", false),
    slider("grain", "Grain %", 0.0, 0.0, 100.0, 0.0, 60.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.filmdamage",
    name: "M_FilmDamage",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Old film wear: scratches, dust, hairs, flicker and gate weave, different on every frame.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A random number in [0, 1) for (`a`, `b`) under `seed`.
fn rnd(a: u32, b: u32, seed: u32) -> f32 {
    unit(hash2(a, b, seed))
}

/// Paints `value` (straight grey, 0 dark or 1 light) over the pixel with coverage `k`.
fn paint(px: &mut [f32; 4], value: f32, k: f32) {
    let k = k.clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let target = value * px[3];
    for v in px.iter_mut().take(3) {
        *v += (target - *v) * k;
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || amount <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let t = fin(time, 0.0);
    // One random draw per frame time (milliseconds).
    let fr = (t * 1000.0).round() as i64 as u32;
    let tone = p.e("tone");
    let shade = |h: u32| -> f32 {
        match tone {
            0 => 0.0,
            1 => 1.0,
            _ => {
                if unit(h) < 0.5 { 0.0 } else { 1.0 }
            }
        }
    };
    let (wf, hf) = (w as f32, h as f32);

    // Gate weave and flicker.
    let weave = fin(p.f("weave"), 1.5).max(0.0) as f32 * s * amount;
    let g = Gradient::new(seed ^ 0x5eed);
    let (dx, dy) = (g.fbm(t as f32 * 2.0, 0.5, 0.0, 2.0, 0.5) * 1.6 * weave, g.fbm(t as f32 * 2.0, 7.5, 0.0, 2.0, 0.5) * 1.6 * weave);
    let flick = 1.0 + (rnd(fr, 1, seed) - 0.5) * 2.0 * (fin(p.f("flicker"), 6.0).clamp(0.0, 100.0) as f32 / 100.0) * amount;
    if dx != 0.0 || dy != 0.0 {
        let src = Padded::of(w, h, frame.pixels, Edge::Repeat);
        par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                *px = src.at((i % w) as f32 + 0.5 - dx, (y0 + i / w) as f32 + 0.5 - dy);
            }
        });
    }
    if flick != 1.0 {
        par::each(frame.pixels, |_, px| {
            for v in px.iter_mut().take(3) {
                *v = (*v * flick).max(0.0);
            }
        });
    }

    // The film look: fade, softness, vignette.
    let pc = |id: &str| (fin(p.f(id), 0.0).clamp(0.0, 300.0) / 100.0) as f32;
    let soft = fin(p.f("softness"), 0.0).clamp(0.0, 50.0) * f64::from(s);
    if soft > 0.05 {
        let b = majestic_core::blur::gaussian_edges(&Image::from_pixels(w, h, frame.pixels), soft, soft, Edge::Repeat);
        par::copy(frame.pixels, &b.data);
    }
    let (fade, vig) = (pc("fade").min(1.0) * amount, pc("vignette").min(1.0) * amount);
    if fade > 0.0 || vig > 0.0 {
        let (cx, cy) = (wf / 2.0, hf / 2.0);
        let r2 = cx * cx + cy * cy;
        par::each(frame.pixels, |i, px| {
            let a = px[3];
            if a <= 1e-6 {
                return;
            }
            let mut c = [px[0] / a, px[1] / a, px[2] / a];
            if fade > 0.0 {
                let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let warm = [1.06, 1.0, 0.86];
                for k in 0..3 {
                    let d = l + (c[k] - l) * (1.0 - 0.6 * fade);
                    c[k] = (0.08 * fade + d * (1.0 - 0.12 * fade)) * (1.0 + (warm[k] - 1.0) * fade);
                }
            }
            if vig > 0.0 {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (i / w) as f32 + 0.5 - cy);
                let d = (dx * dx + dy * dy) / r2;
                let k = 1.0 - vig * 0.75 * d * d;
                c = c.map(|v| v * k.max(0.0));
            }
            for k in 0..3 {
                px[k] = c[k].max(0.0) * a;
            }
        });
    }
    // Stains: brownish blotches, a new set about every second.
    let stains = pc("stains").min(1.0) * amount;
    if stains > 0.0 {
        let slot = (t * 1.0).floor() as i64 as u32;
        let ns = Gradient::new(hash2(slot, 0x57a1, seed));
        let size = hf.min(wf) * 0.12;
        let field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 3.0), |x, y| {
            [ns.fbm(x / size, y / size, 0.0, 4.0, 0.55), 0.0, 0.0, 0.0]
        });
        par::each(frame.pixels, |i, px| {
            let f = field[i];
            let k = ((f[0] - (0.45 - 0.25 * stains)) * 6.0).clamp(0.0, 1.0) * 0.55 * stains;
            if k > 0.0 {
                let st = [0.42, 0.3, 0.16];
                for c in 0..3 {
                    px[c] *= 1.0 - k * (1.0 - st[c]);
                }
            }
        });
    }

    // Scratches: each holds its place for a stretch of about 2 s.
    let n_scr = fin(p.f("scratches"), 4.0).clamp(0.0, 50.0).round() as u32;
    let scr_op = fin(p.f("scratchOpacity"), 50.0).clamp(0.0, 100.0) as f32 / 100.0 * amount;
    // Each band of rows draws its own rows of every mark, in the same order.
    let mut scratches = Vec::new();
    for i in 0..n_scr {
        let stretch = ((t * 0.5) + f64::from(rnd(i, 2, seed))).floor() as i64 as u32;
        let id = hash2(i, stretch, seed);
        if rnd(id, fr, 3) < 0.25 {
            continue; // not on this frame
        }
        let x = unit(id) * wf + (rnd(id, fr, 4) - 0.5) * 3.0 * s;
        let width = (0.6 + unit(hash32(id ^ 5)) * 1.2) * s;
        let op = scr_op * (0.4 + 0.6 * rnd(id, fr, 6));
        let v = shade(hash32(id ^ 7));
        // Some scratches run only part of the frame.
        let (y_a, y_b) = if unit(hash32(id ^ 9)) < 0.3 {
            let a = unit(hash32(id ^ 10)) * hf;
            (a, (a + hf * 0.5).min(hf))
        } else {
            (0.0, hf)
        };
        let x0 = (x - width - 1.0).floor().max(0.0) as usize;
        let x1 = ((x + width + 1.0).ceil() as usize).min(w);
        scratches.push((x, width, op, v, x0, x1, y_a as usize, (y_b as usize).min(h)));
    }
    par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        for &(x, width, op, v, x0, x1, y_a, y_b) in &scratches {
            for y in y_a.max(b0)..y_b.min(b1) {
                for xx in x0..x1 {
                    let d = ((xx as f32 + 0.5) - x).abs();
                    let k = ((width / 2.0 + 0.5 - d).clamp(0.0, 1.0)) * op;
                    if let Some(px) = band.get_mut((y - b0) * w + xx) {
                        paint(px, v, k);
                    }
                }
            }
        }
    });

    // Dust specks.
    let n_dust = (fin(p.f("dust"), 30.0).clamp(0.0, 2000.0) as f32 * amount).round() as u32;
    let dsize = fin(p.f("dustSize"), 3.0).clamp(0.5, 50.0) as f32 * s;
    let mut specks = Vec::new();
    for i in 0..n_dust {
        let id = hash2(i, fr, seed ^ 0xd057);
        let (cx, cy) = (unit(id) * wf, unit(hash32(id ^ 1)) * hf);
        // Mostly small, a few large (a cube makes big ones rare).
        let r = dsize * (0.3 + 1.7 * unit(hash32(id ^ 2)).powi(3));
        let v = shade(hash32(id ^ 3));
        let op = 0.6 + 0.4 * unit(hash32(id ^ 4));
        let (x0, x1) = ((cx - r - 1.0).max(0.0) as usize, ((cx + r + 1.0) as usize).min(w));
        let (y0, y1) = ((cy - r - 1.0).max(0.0) as usize, ((cy + r + 1.0) as usize).min(h));
        specks.push((cx, cy, r, v, op, x0, x1, y0, y1));
    }
    par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        for &(cx, cy, r, v, op, x0, x1, y0, y1) in &specks {
            for y in y0.max(b0)..y1.min(b1) {
                for x in x0..x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    if let Some(px) = band.get_mut((y - b0) * w + x) {
                        paint(px, v, (r + 0.5 - d).clamp(0.0, 1.0) * op);
                    }
                }
            }
        }
    });

    // A hair: a curve stamped as a thin line.
    let chance = fin(p.f("hair"), 10.0).clamp(0.0, 100.0) as f32 / 100.0 * amount;
    if rnd(fr, 11, seed) < chance {
        let id = hash2(fr, 12, seed);
        let pt = |k: u32| [unit(hash32(id ^ (k * 2 + 1))) * wf, unit(hash32(id ^ (k * 2 + 2))) * hf];
        let (a, b, c) = (pt(0), pt(1), pt(2));
        // Keep the hair short: pull the ends towards the middle point.
        let a = [b[0] + (a[0] - b[0]) * 0.35, b[1] + (a[1] - b[1]) * 0.35];
        let c = [b[0] + (c[0] - b[0]) * 0.35, b[1] + (c[1] - b[1]) * 0.35];
        let v = shade(hash32(id ^ 99));
        let rad = 0.8 * s;
        let len = (a[0] - b[0]).hypot(a[1] - b[1]) + (b[0] - c[0]).hypot(b[1] - c[1]);
        let steps = (len * 2.0).ceil().clamp(2.0, 20_000.0) as usize;
        let ctrl = [2.0 * b[0] - 0.5 * (a[0] + c[0]), 2.0 * b[1] - 0.5 * (a[1] + c[1])];
        for k in 0..=steps {
            let u = k as f32 / steps as f32;
            let q = [
                (1.0 - u).powi(2) * a[0] + 2.0 * (1.0 - u) * u * ctrl[0] + u * u * c[0],
                (1.0 - u).powi(2) * a[1] + 2.0 * (1.0 - u) * u * ctrl[1] + u * u * c[1],
            ];
            let (xi, yi) = (q[0] as isize, q[1] as isize);
            for yy in yi - 1..=yi + 1 {
                for xx in xi - 1..=xi + 1 {
                    if xx < 0 || yy < 0 || xx as usize >= w || yy as usize >= h {
                        continue;
                    }
                    let d = ((xx as f32 + 0.5 - q[0]).powi(2) + (yy as f32 + 0.5 - q[1]).powi(2)).sqrt();
                    if let Some(px) = frame.pixels.get_mut(yy as usize * w + xx as usize) {
                        // Neighbouring stamps overlap, so each paints a little and the line
                        // builds up to a soft, even stroke.
                        let k = (rad + 0.5 - d).clamp(0.0, 1.0) * 0.35;
                        paint(px, v, k);
                    }
                }
            }
        }
    }
    // Flashes: warm light leaks washing in and out.
    let flashes = pc("flashes") * amount;
    if flashes > 0.0 {
        let gn = Gradient::new(seed ^ 0xf1a5);
        let level = ((gn.fbm(t as f32 * 0.9, 3.3, 0.0, 3.0, 0.5) + 0.15) * 2.2).clamp(0.0, 1.0) * flashes;
        if level > 0.0 {
            let blobs: Vec<([f32; 2], f32)> = (0..2u32)
                .map(|k| {
                    let fk = k as f32 * 17.0;
                    let x = (0.5 + gn.fbm(t as f32 * 0.3 + fk, 1.0, 0.0, 2.0, 0.5) * 1.6) * wf;
                    let y = (0.5 + gn.fbm(t as f32 * 0.3 + fk, 5.0, 0.0, 2.0, 0.5) * 1.6) * hf;
                    ([x, y], hf.max(wf) * (0.35 + 0.15 * k as f32))
                })
                .collect();
            par::each(frame.pixels, |i, px| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut l = [0.0f32; 3];
                for (c, r) in &blobs {
                    let d = (((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt() / r).min(1.0);
                    let k = (1.0 - d) * (1.0 - d) * level;
                    // Hot core, orange rim.
                    let col = [1.0, 0.35 + 0.55 * (1.0 - d), 0.1 + 0.5 * (1.0 - d) * (1.0 - d)];
                    for ch in 0..3 {
                        l[ch] += col[ch] * k;
                    }
                }
                for ch in 0..3 {
                    px[ch] += l[ch].min(1.0) * (1.0 - px[ch]).max(0.0);
                }
            });
        }
    }
    // Sprockets: dark film edges with rounded holes, the holes moving with the weave.
    if p.b("sprockets") {
        let edge = wf * 0.06;
        let pitch = hf / 4.0;
        let (hw, hh) = (edge * 0.45, pitch * 0.42);
        par::each(frame.pixels, |i, px| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let xe = if x < edge { x } else if x > wf - edge { wf - x } else { return };
            // The hole: a rounded rectangle centred in the strip.
            let yy = (y - dy).rem_euclid(pitch) - pitch / 2.0;
            let qx = ((xe - edge / 2.0).abs() - hw / 2.0).max(0.0);
            let qy = (yy.abs() - hh / 2.0 + hw * 0.3).max(0.0);
            let inside = ((hw * 0.3 - (qx * qx + qy * qy).sqrt()) + 0.5).clamp(0.0, 1.0);
            let base = [0.06, 0.05, 0.04];
            for c in 0..3 {
                px[c] = base[c] + (0.92 - base[c]) * inside;
            }
            px[3] = 1.0;
        });
    }
    // Leader marks: a punched sync hole in the top-right corner on about 1 frame in 25.
    if p.b("leader") && rnd(fr, 0x1ead, seed) < 0.04 {
        let (cx, cy, r) = (wf * 0.88, hf * 0.12, hf.min(wf) * 0.035);
        par::each(frame.pixels, |i, px| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let k = (r + 0.5 - d).clamp(0.0, 1.0);
            if k > 0.0 {
                paint(px, 1.0, k);
            }
        });
    }
    // Grain, last: fresh every frame, strongest in the mid-tones.
    let grain = pc("grain").min(1.0) * amount;
    if grain > 0.0 {
        par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (x, y) = ((i % w) as u32, (y0 + i / w) as u32);
                let n = majestic_core::noise::white_gauss(x, y, fr ^ seed ^ 0x6a1);
                let a = px[3].max(1e-6);
                let l = ((px[0] + px[1] + px[2]) / (3.0 * a)).clamp(0.0, 1.0);
                let k = n * grain * 0.18 * (0.35 + 2.6 * l * (1.0 - l)) * a;
                for c in 0..3 {
                    px[c] = (px[c] + k).max(0.0);
                }
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
