//! # M_BloomGlow
//!
//! A camera-style bloom: bright parts of the picture bleed soft light into their surroundings,
//! the way a lens and sensor spread very bright light.
//!
//! ## How it works
//!
//! 1. **Bright pass.** Each pixel's brightness (its brightest channel, or its luminance) goes
//!    through a soft-knee threshold ([`majestic_core::color::soft_threshold`]): pixels below
//!    the threshold contribute nothing, pixels above contribute their excess, and a smooth
//!    curve joins the two so nothing pops when it crosses the threshold.
//! 2. **Several blur sizes.** One Gaussian blur gives a halo of one size; real blooms have a
//!    bright tight core *and* a wide faint haze. So the bright pass is blurred at several sizes
//!    (each layer's σ doubles: radius/8, radius/4, radius/2, radius for four layers) and the
//!    results are added with weights. *Wide Halo Strength* sets how much each wider layer
//!    weighs relative to the previous one, so it shapes the bloom's falloff.
//!
//!    Wide blurs are computed on a **pyramid** (the picture at half, quarter, eighth…
//!    resolution, see [`majestic_core::pyramid`]): a blur of σ pixels at full resolution looks
//!    the same as one of σ/2^l pixels on an image 2^l times smaller, which has 4^l times fewer
//!    pixels to process. Each layer is blurred on the smallest level where it is still about a
//!    pixel wide, and the layers are summed on the way back up. That makes a 300 px glow cost
//!    about the same as a 30 px one.
//! 3. **Colour.** The summed glow is multiplied by *Tint* and *Intensity*, and *Glow
//!    Saturation* pushes its colour away from (or towards) grey: `g' = L + (g − L) · s`, with
//!    `L` the glow's luminance.
//! 4. **Composite.** The glow is laid over the original with Screen or Add
//!    ([`majestic_core::color::blend`]), or output alone (*Glow Only*; *Bright Areas Only* shows
//!    just what glows), with the coverage
//!    [`majestic_core::color::light_alpha`] so it can also spill onto transparent pixels.
//!
//! *Edges* set to Reflect mirrors the picture past the frame, so the glow doesn't thin out
//! at the borders.
//!
//! ## Bounds
//!
//! EffectCraft 0.24 lets only native (Rust-linked) plug-ins grow the layer's buffer; a
//! WebAssembly plug-in renders inside the buffer it is given. On text and shape layers that
//! buffer is already composition-sized, so the glow has room. On footage and solids the glow
//! stops at the layer's edge: apply M_BloomGlow to an **adjustment layer** above them instead
//! (it then works on the whole composition below).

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

use majestic_core::color::{
    Blend, Brightness, blend, light_alpha, luma, soft_threshold, unpremultiply,
};
pub use majestic_core::glow::{
    MIN_LEVEL_VARIANCE, Plan, WIDTHS, glow, layer_sigmas, layer_weights, level_for, levels,
};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, join, popup, slider,
};
use majestic_core::finish::{LIGHT, SCREEN_FIRST};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    // Percent of full brightness; up to 400 % so a 32 bpc project can bloom only its over-range
    // highlights.
    slider("threshold", "Threshold", 50.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("softKnee", "Soft Knee", 30.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup(
        "brightness",
        "Brightness From",
        &["Brightest Channel", "Luminance"],
        0,
    ),
    // Layer pixels; the widest blur layer reaches this far (3σ).
    slider("radius", "Radius", 200.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider("layers", "Blur Layers", 4.0, 1.0, 6.0, 1.0, 6.0, 0),
    slider(
        "haloStrength",
        "Wide Halo Strength",
        100.0,
        0.0,
        200.0,
        0.0,
        150.0,
        1,
    ),
    slider("intensity", "Intensity", 2.0, 0.0, 20.0, 0.0, 4.0, 2),
    color("tint", "Tint", [1.0, 1.0, 1.0, 1.0]),
    slider(
        "saturation",
        "Glow Saturation",
        100.0,
        0.0,
        300.0,
        0.0,
        200.0,
        0,
    ),
    popup("blend", "Blend Mode", SCREEN_FIRST, 0),
    popup("output", "Output", &["Composite", "Glow Only", "Bright Areas Only"], 0),
    popup("edgeMode", "Edges", &["Fade Out", "Reflect"], 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + WIDTHS.len() + LIGHT.len() }>(&[OWN, WIDTHS, LIGHT]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.bloomglow",
    name: "M_BloomGlow",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Camera-style bloom: a soft-knee threshold, several blur sizes summed into a core and a haze, tint and Screen/Add compositing.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The bright pass of one pixel: what of it is above the threshold, premultiplied.
#[inline(always)]
pub fn bright_px(p: [f32; 4], thr: f32, knee: f32, from: Brightness) -> [f32; 4] {
    let a = p[3];
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = unpremultiply(p);
    let k = soft_threshold(from.of(c), thr, knee);
    // Straight colour × kept fraction × alpha = premultiplied light.
    [c[0] * k * a, c[1] * k * a, c[2] * k * a, a * k.min(1.0)]
}

/// The bright pass of a whole frame (see [`bright_px`]).
pub fn bright_pass(
    src: &[[f32; 4]],
    width: usize,
    height: usize,
    thr: f32,
    knee: f32,
    from: Brightness,
) -> Image {
    let mut out = Image::new(width, height);
    majestic_core::par::rows(&mut out.data, width.max(1), |y0, band| {
        for (o, p) in band.iter_mut().zip(&src[y0 * width..]) {
            *o = bright_px(*p, thr, knee, from);
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("output") == 2 {
        return draw(frame, p, time); // a view of what glows, not light to combine
    }
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

/// `img` with a margin of `mx` / `my` pixels all round, the picture mirrored into it.
pub fn mirrored(img: &Image, mx: usize, my: usize) -> Image {
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(w + 2 * mx, h + 2 * my);
    if w == 0 || h == 0 {
        return out;
    }
    let fold = |i: usize, m: usize, n: usize| {
        let u = (i as isize - m as isize).rem_euclid(2 * n as isize) as usize;
        if u >= n { 2 * n - 1 - u } else { u }
    };
    let ow = out.width;
    majestic_core::par::rows(&mut out.data, ow, |y0, band| {
        for (j, o) in band.iter_mut().enumerate() {
            *o = img.data[fold(y0 + j / ow, my, h) * w + fold(j % ow, mx, w)];
        }
    });
    out
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let intensity = p.f("intensity") as f32;
    let view = p.e("output") == 2;
    if intensity <= 0.0 && p.e("output") == 0 {
        return Ok(()); // nothing to add
    }
    let thr = (p.f("threshold") / 100.0) as f32;
    let knee = thr.max(0.05) * (p.f("softKnee") / 100.0) as f32;
    let from = if p.e("brightness") == 1 {
        Brightness::Luma
    } else {
        Brightness::MaxChannel
    };
    let layers = p.f("layers").round() as usize;
    let sigmas = layer_sigmas(p.f("radius") * frame.scale, layers);
    let weights = layer_weights(layers, p.f("haloStrength") / 100.0);

    if view {
        let bright = bright_pass(frame.pixels, w, h, thr, knee, from);
        majestic_core::par::copy(frame.pixels, &bright.data);
        return Ok(());
    }

    // 1. Bright pass. When every blur layer sits on the half-resolution level or deeper, it
    //    is computed inside the 2 × 2 averaging that makes that level: one pass over the
    //    full-resolution pixels, and no full-resolution image of it.
    //    With reflected edges, the bright pass gets a mirrored margin as wide as the glow reaches
    //    (at most half the frame).
    let widest = sigmas.iter().copied().fold(0.0, f64::max) * 3.0;
    let margin = |axis: &str, len: usize| {
        if p.e("edgeMode") == 1 {
            let reach = (widest * p.f(axis) / 100.0 * p.f("widthGreen").max(p.f("widthBlue")) / 100.0).clamp(0.0, 1e6);
            // (Even, so that it is whole pixels at half size too.)
            (reach.ceil() as usize).min(len / 2).next_multiple_of(2)
        } else {
            0
        }
    };
    let (mx, my) = (margin("widthX", w), margin("widthY", h));
    let padded = mx > 0 || my > 0;
    let plan = Plan::with_widths(&sigmas, &weights, p, w + 2 * mx, h + 2 * my);
    let base_level = plan.base_level();
    let base = if base_level == 1 {
        majestic_core::pyramid::down2_map(frame.pixels, w, h, |px| bright_px(px, thr, knee, from))
    } else {
        bright_pass(frame.pixels, w, h, thr, knee, from)
    };
    let (mx, my) = (mx >> base_level, my >> base_level);
    let (cw, ch) = (base.width, base.height);
    let base = if padded { mirrored(&base, mx, my) } else { base };

    // 2. Every blur layer, summed with its weight (see `glow`).
    let mut glow = plan.glow(base, base_level);
    if padded {
        let mut cut = Image::new(cw, ch);
        majestic_core::par::rows(&mut cut.data, cw.max(1), |y0, band| {
            for (j, o) in band.iter_mut().enumerate() {
                *o = glow.data[(my + y0 + j / cw) * glow.width + mx + j % cw];
            }
        });
        glow = cut;
    }

    // 3. Tint, intensity, saturation; 4. composite. Row by row, upsampling the glow on the way
    //    when it was made at half resolution.
    let tint = p.color("tint");
    let k = [
        tint[0] * intensity,
        tint[1] * intensity,
        tint[2] * intensity,
    ];
    let sat = (p.f("saturation") / 100.0) as f32;
    let mode = if p.e("blend") == 1 {
        Blend::Add
    } else {
        Blend::Screen
    };
    let glow_only = p.e("output") == 1;
    majestic_core::par::rows(frame.pixels, w.max(1), |y0, band| {
        let mut line = vec![[0.0f32; 4]; w];
        let mut scratch = Vec::with_capacity(glow.width);
        for (y, row) in band
            .chunks_exact_mut(w.max(1))
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            if base_level == 1 {
                majestic_core::pyramid::up2_row(&glow, y, &mut line, &mut scratch);
            } else if let Some(src) = glow.data.get(y * w..y * w + w) {
                line.copy_from_slice(src);
            }
            for (o, g) in row.iter_mut().zip(&line) {
                let mut rgb = [g[0] * k[0], g[1] * k[1], g[2] * k[2]];
                if (sat - 1.0).abs() > 1e-6 {
                    let l = luma(rgb);
                    rgb = rgb.map(|v| (l + (v - l) * sat).max(0.0));
                }
                let light = [rgb[0], rgb[1], rgb[2], light_alpha(rgb)];
                *o = if glow_only {
                    light
                } else {
                    blend(*o, light, mode)
                };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
