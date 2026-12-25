//! # M_BlowoutFade
//!
//! A transition out through light or focus: the layer over-exposes into a glowing flash of
//! light, goes out of focus, or both, while it fades away.
//!
//! ## How it works
//!
//! Three curves of the progress `p` (0–1) drive everything, with `S(x)` the smoothstep
//! `3x² − 2x³` on `x` clamped to 0–1:
//!
//! * the flash `g = S(p / Peak At)²`: rises to full strength at *Peak At* and stays there.
//!   Squared, it eases in: exposure is exponential (each stop doubles the light), so a linear
//!   ramp would clip a mid-grey picture to white within the first fifth of the transition;
//! * the focus `f = S(p)`: the blur grows over the whole transition;
//! * the opacity `A = 1 − S((p − Fade Start) / (1 − Fade Start))`: full until *Fade Start*,
//!   then down to 0 at 100 %.
//!
//! All three are 0 (or, for `A`, 1) at `p = 0` and continuous, so the start is seamless; and
//! the effect returns the layer untouched at exactly 0 % and transparent at exactly 100 %.
//!
//! 1. **Defocus** (Defocus, Flash + Defocus): a Gaussian blur of σ = `Blur Radius / 2 · f`
//!    on the premultiplied layer, so edges soften into transparency without dark fringes. A
//!    wide blur is done on a smaller copy of the layer (the resolution pyramid of
//!    [`majestic_core::pyramid`]; an image blurred by σ has no detail finer than σ left to
//!    lose), so its cost hardly depends on the radius.
//! 2. **Flash** (Flash, Flash + Defocus):
//!    * **Exposure**: the colour is multiplied by `2^(Peak Exposure · g)` (photographic stops).
//!    * **Bloom**: the part of each channel that the exposure pushed past white,
//!      `max(c − 1, 0)`, is blurred at four sizes up to *Glow Radius · g* on the resolution
//!      pyramid ([`majestic_core::glow`]) and added back, scaled by *Glow Amount*: light that
//!      overflows a pixel spills onto its neighbours and past the layer's edges, as an
//!      over-exposed lens does.
//!    * **Wash out**: the result is mixed towards *Flash Color* (times the pixel's coverage) by
//!      `Wash Out · g`, so the layer turns into a sheet of light.
//! 3. **Fade**: everything, the spilled light included, is multiplied by `A`.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Blend, blend, light_alpha};
use majestic_core::fast;
use majestic_core::glow::{glow, layer_sigmas, layer_weights, levels};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider,
};
use majestic_core::pyramid::{down2_map, up2_row};
use majestic_core::transition::{PROGRESS, progress};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const STYLES: &[&str] = &["Flash", "Defocus", "Flash + Defocus", "Iris Defocus"];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 0),
    // Stops.
    slider("exposure", "Peak Exposure", 3.0, 0.0, 10.0, 0.0, 6.0, 2),
    // Percent of the transition.
    slider("peak", "Peak At", 70.0, 1.0, 100.0, 1.0, 100.0, 1),
    // Layer pixels.
    slider(
        "glowRadius",
        "Glow Radius",
        120.0,
        0.0,
        2000.0,
        0.0,
        500.0,
        1,
    ),
    // Percent.
    slider(
        "glowAmount",
        "Glow Amount",
        100.0,
        0.0,
        400.0,
        0.0,
        200.0,
        1,
    ),
    slider("washOut", "Wash Out", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    color("flashColor", "Flash Color", [1.0, 0.97, 0.9, 1.0]),
    // Layer pixels.
    slider(
        "blurRadius",
        "Blur Radius",
        40.0,
        0.0,
        1000.0,
        0.0,
        200.0,
        1,
    ),
    // Percent of the transition.
    slider("fadeStart", "Fade Start", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Iris Defocus (1.20.0): the aperture's shape and the highlights' bloom.
    slider("blades", "Iris Blades (0 = round)", 0.0, 0.0, 12.0, 0.0, 9.0, 0),
    angle("irisRotation", "Iris Rotation", 0.0),
    slider("irisBoost", "Highlight Boost %", 200.0, 0.0, 2000.0, 0.0, 500.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.blowoutfade",
    name: "M_BlowoutFade",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Light transition: the layer over-exposes into a glowing flash, goes out of focus, or both, while it fades away.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Smoothstep of `x` clamped to 0–1.
#[inline(always)]
pub fn smooth(x: f32) -> f32 {
    let t = fast::clamp(x, 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The three curves (flash `g`, focus `f`, opacity `A`) at progress `p` (see the crate docs).
pub fn curves(p: f32, peak: f32, fade_start: f32) -> (f32, f32, f32) {
    let g = smooth(p / fast::max(peak, 1e-3));
    let g = g * g;
    let f = smooth(p);
    let a = if fade_start < 1.0 {
        1.0 - smooth((p - fade_start) / (1.0 - fade_start))
    } else {
        1.0
    };
    (g, f, a)
}

/// Below this σ (pixels) the blur is skipped: it would move values by well under a percent.
const MIN_SIGMA: f64 = 0.05;

/// Gaussian blur of the frame by `sigma` (pixels), computed on the resolution pyramid level
/// where it is still about a pixel wide (a one-layer [`glow`] with weight 1) and scaled back
/// up row by row: a 100 px blur costs about as much as a 10 px one.
fn blur_frame(frame: &mut Frame, sigma: f64) {
    let (w, h) = (frame.width, frame.height);
    let lv = levels(&[sigma], w, h);
    let base_level = u32::from(lv.iter().all(|l| *l >= 1));
    let base = if base_level == 1 {
        down2_map(frame.pixels, w, h, |px| px)
    } else {
        Image::from_pixels(w, h, frame.pixels)
    };
    let blurred = glow(base, base_level, &[sigma], &[1.0], &lv);
    if base_level == 1 {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            let mut scratch = Vec::new();
            for (y, row) in band
                .chunks_exact_mut(w)
                .enumerate()
                .map(|(i, r)| (y0 + i, r))
            {
                up2_row(&blurred, y, row, &mut scratch);
            }
        });
    } else if blurred.data.len() == frame.pixels.len() {
        majestic_core::par::copy(frame.pixels, &blurred.data);
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let prog = progress(p.f("progress"));
    if w == 0 || h == 0 || prog <= 0.0 {
        return Ok(());
    }
    if prog >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let style = p.e("style");
    let (flash, defocus) = (style == 0 || style == 2, style != 0);
    let (g, f, fade) = curves(
        prog,
        (p.f("peak") / 100.0) as f32,
        (p.f("fadeStart") / 100.0) as f32,
    );

    // 1. Defocus.
    if defocus {
        let sigma = p.f("blurRadius") * frame.scale * 0.5 * f as f64;
        if style == 3 {
            // Iris: a lens-shaped defocus (radius = Blur Radius at the end), lights blooming.
            let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
            let r = (sigma * 2.0) as f32;
            let blades = fin(p.f("blades"), 0.0).clamp(0.0, 12.0).round() as u32;
            let turn = (fin(p.f("irisRotation"), 0.0) as f32).to_radians();
            let boost = (fin(p.f("irisBoost"), 200.0).clamp(0.0, 2000.0) / 100.0) as f32 * f;
            let o = majestic_core::bokeh::iris(&Image::from_pixels(w, h, frame.pixels), r, blades, turn, boost, 0.75);
            if o.data.len() == frame.pixels.len() {
                majestic_core::par::copy(frame.pixels, &o.data);
            }
        } else if sigma > MIN_SIGMA {
            blur_frame(frame, sigma);
        }
    }

    // 2. Flash.
    if flash && g > 0.0 {
        let gain = fast::max(2f32.powf(p.f("exposure") as f32 * g), 1.0);
        let wash = (p.f("washOut") / 100.0) as f32 * g;
        let fc = p.color("flashColor");
        let wash = wash * fast::clamp(fc[3], 0.0, 1.0);
        // The bloom of the light pushed past white.
        let amount = (p.f("glowAmount") / 100.0) as f32 * 0.4;
        let sigmas = layer_sigmas(p.f("glowRadius") * frame.scale * g as f64, 4);
        let bloom = amount > 0.0 && gain > 1.0 && sigmas.iter().any(|s| *s > MIN_SIGMA);
        let excess = |px: Px| {
            [
                fast::max(px[0] * gain - 1.0, 0.0),
                fast::max(px[1] * gain - 1.0, 0.0),
                fast::max(px[2] * gain - 1.0, 0.0),
                0.0,
            ]
        };
        let (light, base_level) = if bloom {
            let weights = layer_weights(4, 0.7);
            let lv = levels(&sigmas, w, h);
            let base_level = u32::from(lv.iter().all(|l| *l >= 1));
            let base = if base_level == 1 {
                down2_map(frame.pixels, w, h, excess)
            } else {
                Image {
                    width: w,
                    height: h,
                    data: majestic_core::par::map(w * h, |i| excess(frame.pixels[i])),
                }
            };
            (
                Some(glow(base, base_level, &sigmas, &weights, &lv)),
                base_level,
            )
        } else {
            (None, 0)
        };
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            let mut line = vec![[0.0f32; 4]; w];
            let mut scratch = Vec::new();
            for (y, row) in band
                .chunks_exact_mut(w)
                .enumerate()
                .map(|(i, r)| (y0 + i, r))
            {
                match &light {
                    Some(l) if base_level == 1 => up2_row(l, y, &mut line, &mut scratch),
                    Some(l) => {
                        if let Some(src) = l.data.get(y * w..y * w + w) {
                            line.copy_from_slice(src);
                        }
                    }
                    None => {}
                }
                for (o, l) in row.iter_mut().zip(&line) {
                    let mut c = [o[0] * gain, o[1] * gain, o[2] * gain, o[3]];
                    if light.is_some() {
                        let rgb = [l[0] * amount, l[1] * amount, l[2] * amount];
                        c = blend(c, [rgb[0], rgb[1], rgb[2], light_alpha(rgb)], Blend::Add);
                    }
                    if wash > 0.0 {
                        let a = c[3];
                        c = [
                            c[0] + (fc[0] * a - c[0]) * wash,
                            c[1] + (fc[1] * a - c[1]) * wash,
                            c[2] + (fc[2] * a - c[2]) * wash,
                            a,
                        ];
                    }
                    *o = c;
                }
            }
        });
    }

    // 3. Fade.
    if fade < 1.0 {
        majestic_core::par::each(frame.pixels, |_, o| *o = [o[0] * fade, o[1] * fade, o[2] * fade, o[3] * fade]);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
