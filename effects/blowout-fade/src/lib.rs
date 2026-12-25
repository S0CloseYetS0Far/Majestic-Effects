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
//!
//! The bloom can start below white (*Bloom Threshold*), be tinted and shaped per colour and
//! direction; *Fade In* runs the whole transition backwards.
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

use majestic_core::bokeh::kernel;
use majestic_core::color::{Blend, blend, light_alpha, luma};
use majestic_core::sample::{Edge, Padded};
use majestic_core::fast;
use majestic_core::glow::{Plan, glow, layer_sigmas, layer_weights, levels};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider,
};
use majestic_core::pyramid::{down_levels, down2_map, up2, up2_row};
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
    popup("direction", "Transition Direction", &["Fade Out", "Fade In"], 0),
    slider("glowThreshold", "Bloom Threshold %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    color("glowColor", "Bloom Color", [1.0, 1.0, 1.0, 1.0]),
    slider("widthX", "Bloom Width X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthY", "Bloom Width Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthRed", "Bloom Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthGreen", "Bloom Width Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthBlue", "Bloom Width Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("blurHeight", "Blur Height %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("irisThreshold", "Highlight Threshold %", 75.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("defocusBright", "Defocus Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    // Uneven lens dirt on the out-of-focus picture.
    slider("lensNoise", "Lens Noise %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseFreq", "Noise Frequency", 40.0, 0.1, 500.0, 1.0, 100.0, 1),
    // Added in 1.24.
    slider("roundness", "Iris Roundness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("rim", "Iris Rim Brightness %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("noiseSeed", "Noise Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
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
fn blur_frame(frame: &mut Frame, sigma: f64, height: f64) {
    let (w, h) = (frame.width, frame.height);
    let lv = levels(&[sigma], w, h);
    let tall = (height != 1.0).then(|| Plan::new(&[sigma], &[1.0], [1.0; 3], [1.0, height], w, h));
    let base_level = tall.as_ref().map_or_else(|| u32::from(lv.iter().all(|l| *l >= 1)), Plan::base_level);
    let base = if base_level == 1 {
        down2_map(frame.pixels, w, h, |px| px)
    } else {
        Image::from_pixels(w, h, frame.pixels)
    };
    let blurred = match &tall {
        Some(plan) => plan.glow(base, base_level),
        None => glow(base, base_level, &[sigma], &[1.0], &lv),
    };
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

/// [`majestic_core::bokeh::iris`] with a polygon's sides bent towards a circle (`round`, 0–1)
/// and the disc's rim brighter (`rim` > 0) or dimmer than its middle.
#[allow(clippy::too_many_arguments)]
fn shaped_iris(img: &Image, radius: f32, blades: u32, turn: f32, boost: f32, thr: f32, round: f32, rim: f32) -> Image {
    let (w, h) = (img.width, img.height);
    if radius < 0.5 || w == 0 || h == 0 {
        return img.clone();
    }
    let mut lit = img.clone();
    if boost > 0.0 {
        majestic_core::par::each(&mut lit.data, |_, px| {
            if px[3] <= 1e-6 {
                return;
            }
            let l = luma([px[0], px[1], px[2]]) / px[3];
            let k = 1.0 + boost * smooth((l - thr) / fast::max(1.0 - thr, 0.05));
            *px = [px[0] * k, px[1] * k, px[2] * k, px[3]];
        });
    }
    let mut level = 0u32;
    while level < 4 && radius / (1u32 << level) as f32 > 6.0 && (w >> (level + 1)) >= 8 && (h >> (level + 1)) >= 8 {
        level += 1;
    }
    let small = down_levels(&lit, level);
    let r = radius / (1u32 << level) as f32;
    let n = ((r * r * 0.8) as usize).clamp(16, 48);
    let disc = kernel(n, 0, turn);
    let mut ker = kernel(n, blades, turn);
    for (k, c) in ker.iter_mut().zip(&disc) {
        *k = [k[0] + (c[0] - k[0]) * round, k[1] + (c[1] - k[1]) * round];
    }
    // Weight by the sample's distance from the middle, as on the round disc.
    let wts: Vec<f32> = disc.iter().map(|c| fast::max(1.0 + rim * (2.0 * (c[0] * c[0] + c[1] * c[1]) - 1.0), 0.0)).collect();
    let total = fast::max(wts.iter().sum(), 1e-6);
    let (sw, sh) = (small.width, small.height);
    let src = Padded::new(&small, Edge::Repeat);
    let mut out = Image::new(sw, sh);
    majestic_core::par::rows(&mut out.data, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % sw) as f32 + 0.5, (y0 + i / sw) as f32 + 0.5);
            let mut acc = [0.0f32; 4];
            for (k, wt) in ker.iter().zip(&wts) {
                let q = src.at(x + k[0] * r, y + k[1] * r);
                for c in 0..4 {
                    acc[c] += q[c] * wt;
                }
            }
            *o = acc.map(|v| v / total);
        }
    });
    let mut big = out;
    for l in (0..level).rev() {
        big = up2(&big, w.div_ceil(1 << l), h.div_ceil(1 << l));
    }
    big
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut prog = progress(p.f("progress"));
    if p.e("direction") == 1 {
        prog = 1.0 - prog;
    }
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
            let thr = (p.f("irisThreshold") / 100.0) as f32;
            let pct = |id: &str| (fin(p.f(id), 0.0).clamp(-100.0, 100.0) / 100.0) as f32;
            let (round, rim) = (if blades >= 3 { pct("roundness").max(0.0) } else { 0.0 }, pct("rim"));
            let img = Image::from_pixels(w, h, frame.pixels);
            let o = if round == 0.0 && rim == 0.0 {
                majestic_core::bokeh::iris(&img, r, blades, turn, boost, thr)
            } else {
                shaped_iris(&img, r, blades, turn, boost, thr, round, rim)
            };
            if o.data.len() == frame.pixels.len() {
                majestic_core::par::copy(frame.pixels, &o.data);
            }
        } else if sigma > MIN_SIGMA {
            blur_frame(frame, sigma, p.f("blurHeight") / 100.0);
        }
        let grain = (p.f("lensNoise") / 100.0) as f32 * f;
        if grain > 0.0 {
            let freq = p.f("noiseFreq") as f32 / w as f32;
            let noise = majestic_core::noise::Gradient::new(0xb10 ^ (p.f("noiseSeed") as u32).wrapping_mul(0x9e37_79b9));
            let step = majestic_core::fill::grid_step(1.0 / freq.max(1e-9));
            let dirt = majestic_core::fill::coarse_field(w, h, step, |x, y| [fast::max(1.0 + grain * noise.at(x * freq, y * freq, 0.5), 0.0); 4]);
            majestic_core::par::each(frame.pixels, |i, o| {
                let k = dirt[i][0];
                *o = [o[0] * k, o[1] * k, o[2] * k, o[3]];
            });
        }
        let lift = 1.0 + ((p.f("defocusBright") / 100.0) as f32 - 1.0) * f;
        if lift != 1.0 {
            majestic_core::par::each(frame.pixels, |_, o| *o = [o[0] * lift, o[1] * lift, o[2] * lift, o[3]]);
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
        let over = (p.f("glowThreshold") / 100.0) as f32;
        let tint = p.color("glowColor");
        let bloom = amount > 0.0 && gain > over && sigmas.iter().any(|s| *s > MIN_SIGMA);
        let excess = |px: Px| {
            [
                fast::max(px[0] * gain - over, 0.0) * tint[0],
                fast::max(px[1] * gain - over, 0.0) * tint[1],
                fast::max(px[2] * gain - over, 0.0) * tint[2],
                0.0,
            ]
        };
        let (light, base_level) = if bloom {
            let weights = layer_weights(4, 0.7);
            let lv = levels(&sigmas, w, h);
            let wide = ["widthRed", "widthGreen", "widthBlue", "widthX", "widthY"].map(|id| p.f(id) / 100.0);
            let shaped = (wide != [1.0; 5]).then(|| Plan::new(&sigmas, &weights, [wide[0], wide[1], wide[2]], [wide[3], wide[4]], w, h));
            let base_level = shaped.as_ref().map_or_else(|| u32::from(lv.iter().all(|l| *l >= 1)), Plan::base_level);
            let base = if base_level == 1 {
                down2_map(frame.pixels, w, h, excess)
            } else {
                Image {
                    width: w,
                    height: h,
                    data: majestic_core::par::map(w * h, |i| excess(frame.pixels[i])),
                }
            };
            let spread = match &shaped {
                Some(plan) => plan.glow(base, base_level),
                None => glow(base, base_level, &sigmas, &weights, &lv),
            };
            (Some(spread), base_level)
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
