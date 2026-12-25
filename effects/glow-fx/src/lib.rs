//! # M_GlowFX
//!
//! Glows with a character, built on the same multi-size pyramid glow as M_BloomGlow
//! (`majestic_core::glow`: blur layers whose σ doubles, the widest reaching *Radius*):
//!
//! * **Rainbow**: the glow coloured by its own strength `l`: hue `1 − l/(l + 0.15·max l)` along a
//!   spectrum, red where it is strong (next to a light) through yellow, green and blue to violet
//!   where it fades out: rainbow halos, as if the light were split by a lens.
//! * **Rings**: the difference of a wide and a slightly tighter blur, a bright ring around each
//!   light at about *Radius* (*Ring Width* sets how far apart the two blurs are).
//! * **Darks**: the darkness spreads instead of the light: the dark parts (darker than
//!   1 − *Threshold*) are blurred and darken their surroundings, a smoky, moody halo.
//! * **Noise**: the glow broken up by drifting fractal noise (*Noise Size*, *Noise Speed*),
//!   for flickering, smoky or magical light.
//! * **Orthicon**: a tight glow inside a dark halo, like the image-orthicon TV tubes of the
//!   1950s (the halo can darken below the picture).
//! * **Distance**: light spills only into the darker side of each bright edge (the blur minus
//!   the light itself), red, green and blue spreading different distances (*Color Fringe*:
//!   green 1.2×, blue 1.4× as far at 100 %), for coloured edge glows on dark backgrounds.
//!
//! * **Aura** (1.20.0): the glow shades from *Tint* near the light to *Aura Color* at its
//!   fringes (by how strong it is), a two-colour halo.
//! * **Ultra** (1.20.0): the glow stretched by *Stretch X* / *Stretch Y* % (0 on one axis gives
//!   a one-way glow), with a wider, fainter *After Glow* and thin horizontal and vertical
//!   *Streaks* through the lights.
//! * **Halation** (1.20.0): film halation: a tight *Halation Color* (red-orange) glow that
//!   spills only past the edges of the highlights, as light scattered back through film.
//!
//! Light: the brightest channel above *Threshold* with a soft knee. Laid over with Screen or
//! Add (Darks multiplies), times *Strength*, tinted by *Tint* (except Rainbow).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Brightness, soft_threshold};
use majestic_core::glow::{glow, layer_sigmas, levels};
use majestic_core::noise::Gradient;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Rainbow", "Rings", "Darks", "Noise", "Orthicon", "Distance", "Aura", "Ultra", "Halation"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Glow", MODES, 0),
    slider("threshold", "Threshold %", 60.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("radius", "Radius", 80.0, 1.0, 5000.0, 5.0, 500.0, 1),
    slider("strength", "Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    color("tint", "Tint", [1.0, 0.85, 0.6, 1.0]),
    slider("ringWidth", "Ring Width %", 30.0, 5.0, 90.0, 5.0, 90.0, 0),
    slider("noiseSize", "Noise Size", 120.0, 2.0, 5000.0, 10.0, 600.0, 1),
    slider("noiseSpeed", "Noise Speed", 0.5, 0.0, 50.0, 0.0, 5.0, 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("blend", "Blend Mode", &["Screen", "Add"], 0),
    popup("output", "Output", &["Composite", "Glow Only"], 0),
    slider("fringe", "Color Fringe %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    // 1.20.0
    color("auraColor", "Aura Color", [0.35, 0.45, 1.0, 1.0]),
    slider("stretchX", "Stretch X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("stretchY", "Stretch Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("afterGlow", "After Glow %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("streaks", "Streaks %", 25.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("halColor", "Halation Color", [1.0, 0.3, 0.1, 1.0]),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.glowfx",
    name: "M_GlowFX",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Character glows: rainbow-split, ring halos, glowing darks and noisy flickering light.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A spectrum colour, red at 0 through yellow, green, cyan and blue to violet at 1.
pub fn spectrum(t: f32) -> [f32; 3] {
    let h = t.clamp(0.0, 1.0) * 0.8 * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    match h as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        _ => [x, 0.0, 1.0],
    }
}

fn blurred(base: &Image, sigmas: &[f64]) -> Image {
    let lv = levels(sigmas, base.width, base.height);
    let copy = Image { width: base.width, height: base.height, data: par::to_vec(&base.data) };
    glow(copy, 0, sigmas, &vec![1.0; sigmas.len()], &lv)
}

/// The strongest glow (mean of red, green, blue) in the frame, at least 1e-6.
fn strongest(img: &Image) -> f32 {
    let top = |band: &[Px]| band.iter().map(|o| (o[0] + o[1] + o[2]) / 3.0).fold(0.0f32, f32::max);
    let chunks: Vec<&[Px]> = img.data.chunks(64 * 1024).collect();
    par::jobs(chunks.len(), |i| top(chunks[i])).into_iter().fold(0.0f32, f32::max).max(1e-6)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let strength = (fin(p.f("strength"), 100.0).max(0.0) / 100.0) as f32;
    let only = p.e("output") == 1;
    if w == 0 || h == 0 || (strength <= 0.0 && !only) {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let mode = p.e("mode").min(MODES.len() - 1);
    let thr = (fin(p.f("threshold"), 60.0).clamp(0.0, 100.0) / 100.0) as f32;
    let radius = fin(p.f("radius"), 80.0).max(1.0) * s;
    let tint = p.color("tint");

    // The light (or, for Darks, the darkness) to spread.
    let mut base = Image::new(w, h);
    par::rows(&mut base.data, w, |y0, band| {
        for (o, px) in band.iter_mut().zip(&frame.pixels[y0 * w..]) {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let rgb = [px[0] / a, px[1] / a, px[2] / a];
            let b = Brightness::MaxChannel.of(rgb);
            if mode == 2 {
                let d = (1.0 - b).max(0.0);
                let k = soft_threshold(d, thr, 0.1) * a;
                *o = [k, k, k, 0.0];
            } else {
                let k = if b > 0.0 { soft_threshold(b, thr, 0.1) / b } else { 0.0 };
                *o = [px[0] * k, px[1] * k, px[2] * k, 0.0];
            }
        }
    });

    let sig = layer_sigmas(radius, 4);
    let g = match mode {
        0 => {
            // The glow coloured by its own strength: strong (near a light) red, fading through
            // the spectrum to violet where it is faint (the edge of the haze).
            let mut sum = blurred(&base, &sig);
            // Relative to the strongest glow in the frame, so the colours don't depend on how
            // bright the lights are.
            let k = 0.15 * strongest(&sum);
            par::each(&mut sum.data, |_, o| {
                let l = (o[0] + o[1] + o[2]) / 3.0;
                let c = spectrum(1.0 - l / (l + k));
                for ch in 0..3 {
                    o[ch] = l * c[ch] * 1.5;
                }
            });
            sum
        }
        1 => {
            let outer = radius / 3.0;
            let width = fin(p.f("ringWidth"), 30.0).clamp(5.0, 90.0) / 100.0;
            let inner = outer * (1.0 - width);
            let a = blurred(&base, &[outer]);
            let b = blurred(&base, &[inner]);
            let mut r = a;
            par::each(&mut r.data, |i, o| {
                let q = &b.data[i];
                for ch in 0..3 {
                    o[ch] = (o[ch] - q[ch]).max(0.0) * 4.0 * tint[ch];
                }
            });
            r
        }
        6 => {
            // Aura: tint near the light, aura colour at the fringe.
            let mut sum = blurred(&base, &sig);
            let k = 0.15 * strongest(&sum);
            let outer = p.color("auraColor");
            par::each(&mut sum.data, |_, o| {
                let l = (o[0] + o[1] + o[2]) / 3.0;
                let t = l / (l + k);
                for ch in 0..3 {
                    o[ch] = l * 1.4 * (outer[ch] + (tint[ch] - outer[ch]) * t);
                }
            });
            sum
        }
        7 => {
            let pc = |id: &str, fb: f64, hi: f64| fin(p.f(id), fb).clamp(0.0, hi) / 100.0;
            let (sx, sy) = (pc("stretchX", 100.0, 1000.0), pc("stretchY", 100.0, 1000.0));
            let (after, streaks) = (pc("afterGlow", 50.0, 400.0) as f32, pc("streaks", 25.0, 400.0) as f32);
            let r = radius / 3.0;
            // Wide blurs on a smaller copy (the level where the narrower σ is still ≥ 2 px),
            // scaled back up.
            let soft_blur = |sxx: f64, syy: f64| -> Image {
                // Down while the narrow side stays ≥ 1 px there, or the wide side ≥ 24 px (thin
                // streaks then get a little softer across, which glow streaks are anyway).
                let (lo, hi) = (sxx.min(syy).max(0.0), sxx.max(syy).max(0.0));
                let mut level = 0u32;
                while level < 3 && (lo / f64::from(2u32 << level) >= 1.0 || hi / f64::from(2u32 << level) >= 24.0) {
                    level += 1;
                }
                let mut small = majestic_core::pyramid::down_levels(&base, level);
                let f = f64::from(1u32 << level);
                majestic_core::blur::gaussian(&mut small, sxx / f, syy / f);
                if level == 0 {
                    return small;
                }
                let pad = majestic_core::sample::Padded::new(&small, majestic_core::sample::Edge::Transparent);
                let inv = 1.0 / f as f32;
                let mut out = Image::new(w, h);
                par::rows(&mut out.data, w, |y0, band| {
                    for (i, o) in band.iter_mut().enumerate() {
                        let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                        *o = pad.at(x * inv, y * inv);
                    }
                });
                out
            };
            let mut g = soft_blur((r * sx).max(0.0), (r * sy).max(0.0));
            let add = |g: &mut Image, sxx: f64, syy: f64, k: f32| {
                if k <= 0.0 {
                    return;
                }
                let b = soft_blur(sxx, syy);
                par::each(&mut g.data, |i, o| {
                    let q = &b.data[i];
                    for ch in 0..3 {
                        o[ch] += q[ch] * k;
                    }
                });
            };
            add(&mut g, r * sx * 2.5, r * sy * 2.5, after);
            add(&mut g, radius * 2.0, 0.6, streaks * 3.0);
            add(&mut g, 0.6, radius * 2.0, streaks * 3.0);
            par::each(&mut g.data, |_, o| {
                for ch in 0..3 {
                    o[ch] *= tint[ch] * 1.3;
                }
            });
            g
        }
        8 => {
            // Halation: a tight glow, only past the highlights' edges.
            let hc = p.color("halColor");
            let b = blurred(&base, &[radius / 6.0]);
            let mut out = Image::new(w, h);
            par::each(&mut out.data, |i, o| {
                let (q, l) = (&b.data[i], &base.data[i]);
                let v = ((q[0] + q[1] + q[2]) - (l[0] + l[1] + l[2])).max(0.0) / 3.0 * 3.0;
                *o = [v * hc[0], v * hc[1], v * hc[2], 0.0];
            });
            out
        }
        5 => {
            // Distance: each channel blurred to its own width, minus the light itself, so it
            // spills only outward (into the darker side of each edge).
            let fringe = (fin(p.f("fringe"), 100.0).clamp(0.0, 400.0) / 100.0) as f32;
            let mut out = Image::new(w, h);
            for ch in 0..3 {
                let wide = radius / 3.0 * f64::from(1.0 + 0.2 * fringe * ch as f32);
                let b = blurred(&base, &[wide]);
                par::each(&mut out.data, |i, o| o[ch] = (b.data[i][ch] - base.data[i][ch]).max(0.0) * 2.5 * tint[ch]);
            }
            out
        }
        4 => {
            // Orthicon: a tight glow inside a dark halo (the old image-orthicon tube look):
            // the wide blur minus the tight one, where it exceeds it, darkens.
            let tight = blurred(&base, &sig[..2]);
            let wide = blurred(&base, &sig[2..]);
            let mut o = tight;
            par::each(&mut o.data, |i, q| {
                let wd = &wide.data[i];
                for ch in 0..3 {
                    q[ch] = q[ch] * 1.3 * tint[ch] - (wd[ch] * 1.6).min(0.6);
                }
            });
            o
        }
        _ => {
            let mut g = blurred(&base, &sig);
            if mode == 3 {
                let size = (fin(p.f("noiseSize"), 120.0).max(2.0) * s) as f32;
                let z = (fin(time, 0.0) * fin(p.f("noiseSpeed"), 0.5)) as f32;
                let noise = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
                par::rows(&mut g.data, w, |y0, band| {
                    for (i, o) in band.iter_mut().enumerate() {
                        let (x, y) = ((i % w) as f32 / size, (y0 + i / w) as f32 / size);
                        let n = (0.5 + noise.fbm(x, y, z, 3.0, 0.5) * 1.4).clamp(0.0, 1.5);
                        for v in o.iter_mut().take(3) {
                            *v *= n;
                        }
                    }
                });
            }
            if mode != 2 {
                par::each(&mut g.data, |_, o| {
                    for ch in 0..3 {
                        o[ch] *= tint[ch];
                    }
                });
            }
            g
        }
    };
    let add = p.e("blend") == 1;
    par::rows(frame.pixels, w, |y0, band| {
        for (px, q) in band.iter_mut().zip(&g.data[y0 * w..]) {
            let q = [q[0] * strength, q[1] * strength, q[2] * strength];
            if mode == 2 {
                let d = q[0].clamp(0.0, 1.0);
                if only {
                    *px = [0.0, 0.0, 0.0, d];
                } else {
                    for v in px.iter_mut().take(3) {
                        *v *= 1.0 - d;
                    }
                }
                continue;
            }
            if only {
                let a = q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0);
                *px = [q[0], q[1], q[2], a];
                continue;
            }
            for c in 0..3 {
                let v = if add { px[c] + q[c] } else { px[c] + q[c] - px[c] * q[c].min(1.0) };
                px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
            }
            px[3] = px[3].max(q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
