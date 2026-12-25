//! # M_MatteOps
//!
//! Refines a layer's matte, for example to trim spill from a key or roughen a clean edge:
//!
//! * *Matte From*: the layer's alpha, or its luminance (× alpha). *Invert Matte* flips it.
//! * *Shrink / Grow* moves the edge in (negative) or out by that many pixels, *Edge Softness*
//!   sets the width of the new edge, *Edge Noise* moves it in and out by up to that many pixels
//!   with drifting fractal noise (*Noise Size*, *Noise Speed*), and *Post Blur* blurs the
//!   result (`majestic_core::matte`).
//! * *Output* (*Matte as Alpha*: white with the matte as its transparency, a track matte):
//!   the layer with the new matte (a grown edge takes the colours spread out from
//!   the nearest solid pixels, so it doesn't fringe black), or the matte alone (white on black).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::luma;
use majestic_core::matte::{Refine, colour, refine};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    popup("matte", "Matte From", &["Alpha", "Luminance"], 0),
    checkbox("invert", "Invert Matte", false),
    slider("grow", "Shrink / Grow", 0.0, -500.0, 500.0, -50.0, 50.0, 1),
    slider("softness", "Edge Softness", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("noise", "Edge Noise", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("noiseSize", "Noise Size", 40.0, 2.0, 5000.0, 5.0, 300.0, 1),
    slider("noiseSpeed", "Noise Speed", 1.0, 0.0, 50.0, 0.0, 5.0, 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("postBlur", "Post Blur", 0.0, 0.0, 1000.0, 0.0, 50.0, 1),
    popup("output", "Output", &["Layer", "Matte", "Matte as Alpha"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.matteops",
    name: "M_MatteOps",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Shrinks or grows a matte (alpha or luminance), softens and roughens its edge, blurs it; outputs the layer or the matte.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The refine settings from the parameters, in buffer pixels (`s` = frame scale).
pub fn settings(p: &Params, s: f32, time: f64) -> Refine {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    Refine {
        grow: fin(p.f("grow"), 0.0).clamp(-500.0, 500.0) as f32 * s,
        softness: fin(p.f("softness"), 0.0).clamp(0.0, 500.0) as f32 * s,
        post_blur: fin(p.f("postBlur"), 0.0).clamp(0.0, 1000.0) as f32 * s,
        noise: fin(p.f("noise"), 0.0).clamp(0.0, 500.0) as f32 * s,
        noise_size: fin(p.f("noiseSize"), 40.0).max(2.0) as f32 * s,
        noise_z: (fin(time, 0.0) * fin(p.f("noiseSpeed"), 1.0)) as f32,
        seed: fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32,
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let lum = p.e("matte") == 1;
    let invert = p.b("invert");
    let r = settings(p, s, time);
    let as_alpha = p.e("output") == 2;
    let matte_only = p.e("output") == 1 || as_alpha;
    let unchanged = r.grow.abs() < 0.01 && r.softness <= 0.01 && r.noise <= 0.01 && r.post_blur <= 0.05;
    if unchanged && !lum && !invert && !matte_only {
        return Ok(());
    }
    // The matte goes in alpha, with the colour premultiplied by it (so a grown edge can take
    // the colour spread out from the solid pixels).
    let mut src = Image::from_pixels(w, h, frame.pixels);
    par::each(&mut src.data, |_, px| {
        let a = px[3];
        let rgb = if a > 1e-6 { [px[0] / a, px[1] / a, px[2] / a] } else { [0.0; 3] };
        let mut m = if lum { luma(rgb).clamp(0.0, 1.0) * a } else { a };
        if invert {
            m = 1.0 - m;
        }
        *px = [rgb[0] * m, rgb[1] * m, rgb[2] * m, m];
    });
    let (m, blurred) = refine(&src, &r);
    par::each(frame.pixels, |i, px| {
        let Some(m) = m.get(i) else { return };
        if matte_only {
            *px = [*m, *m, *m, if as_alpha { *m } else { 1.0 }];
            return;
        }
        let c = if lum || invert {
            // The colour of the layer itself (its own alpha, not the matte's).
            let a = px[3];
            if a > 1e-6 { [px[0] / a, px[1] / a, px[2] / a] } else { colour(&src.data, blurred.as_ref(), i) }
        } else {
            colour(&src.data, blurred.as_ref(), i)
        };
        *px = [c[0] * m, c[1] * m, c[2] * m, *m];
    });
    Ok(())
}

#[cfg(test)]
mod tests;
