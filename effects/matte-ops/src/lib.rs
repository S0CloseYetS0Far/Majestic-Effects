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
use majestic_core::blur::{self, Past};
use majestic_core::matte::{Refine, colour, phi_cdf, refine};
use majestic_core::noise::Gradient;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, fast, fill, par};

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
    popup("output", "Output", &["Layer", "Matte", "Matte as Alpha", "Layer, Color Unmultiplied"], 0),
    slider("noiseOctaves", "Noise Octaves", 3.0, 1.0, 10.0, 1.0, 10.0, 0),
    slider("noiseWide", "Noise Width Across %", 100.0, 1.0, 10_000.0, 10.0, 1000.0, 0),
    slider("noiseShiftX", "Noise Shift Across", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    slider("noiseShiftY", "Noise Shift Down", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    slider("noiseHold", "Noise Stays (seconds, 0 = drifts)", 0.0, 0.0, 100.0, 0.0, 1.0, 2),
    popup("blurShape", "Post Blur Shape", &["Gaussian", "Triangle", "Box"], 0),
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

/// The noise's own shape: octaves, width across and shift.
struct Shape {
    octaves: f32,
    wide: f32,
    shift: [f32; 2],
}

/// `majestic_core::matte::refine` with a noise of another shape (the shared one fixes it).
fn refine_shaped(src: &Image, r: &Refine, shape: &Shape) -> (Vec<f32>, Option<Image>) {
    let (w, h) = (src.width, src.height);
    let sigma = (r.grow.abs() * 0.5).max(r.softness * 0.5).max(r.noise * 0.5).max(0.7);
    let mut b = src.clone();
    blur::gaussian(&mut b, f64::from(sigma), f64::from(sigma));
    let thr = phi_cdf(f64::from(-r.grow / sigma)) as f32;
    let g = f64::from(r.grow / sigma);
    let slope = (((-0.5 * g * g).exp() / (2.0 * std::f64::consts::PI).sqrt()) as f32 / sigma).max(1e-7);
    let inv = 1.0 / (slope * r.softness.max(0.5));
    let size = r.noise_size.max(2.0);
    let grad = Gradient::new(r.seed);
    let field = fill::coarse_field(w, h, fill::grid_step(size * shape.wide.min(1.0)), |x, y| {
        let (u, v) = ((x + shape.shift[0]) / (size * shape.wide), (y + shape.shift[1]) / size);
        [(grad.fbm(u, v, r.noise_z, shape.octaves, 0.5) * 1.6).clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
    });
    let m = par::map(w * h, |i| {
        let n = field.get(i).map_or(0.0, |f| f[0] * r.noise * slope);
        fast::clamp(0.5 + (b.data[i][3] - thr + n) * inv, 0.0, 1.0)
    });
    (m, Some(b))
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
    // Added in 1.24: the colour at full strength under the new matte.
    let unmultiplied = p.e("output") == 3;
    let unchanged = r.grow.abs() < 0.01 && r.softness <= 0.01 && r.noise <= 0.01 && r.post_blur <= 0.05;
    if unchanged && !lum && !invert && !matte_only && !unmultiplied {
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
    let num = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        (if v.is_finite() { v.clamp(lo, hi) } else { fb }) as f32
    };
    let hold = p.f("noiseHold");
    let mut r = r;
    if hold.is_finite() && hold > 0.0 && time.is_finite() {
        r.noise_z = ((time / hold.min(100.0)).floor() * hold.min(100.0) * p.f("noiseSpeed")) as f32;
    }
    let shape = Shape {
        octaves: num("noiseOctaves", 3.0, 1.0, 10.0),
        wide: num("noiseWide", 100.0, 1.0, 10_000.0) / 100.0,
        shift: ["noiseShiftX", "noiseShiftY"].map(|id| num(id, 0.0, -1e5, 1e5) * s),
    };
    let own = r.noise > 0.01 && (shape.octaves != 3.0 || shape.wide != 1.0 || shape.shift != [0.0; 2]);
    // Box and Triangle blurs are run here; the shared code blurs Gaussian.
    let passes = [3, 2, 1][p.e("blurShape").min(2)];
    let post = r.post_blur;
    if passes != 3 {
        r.post_blur = 0.0;
    }
    let (mut m, blurred) = if own { refine_shaped(&src, &r, &shape) } else { refine(&src, &r) };
    if own && passes == 3 && post > 0.05 {
        blur::gaussian1(&mut m, w, h, f64::from(post), f64::from(post));
    }
    if passes != 3 && post > 0.05 {
        let mut plane = Image { width: w, height: h, data: m.iter().map(|&v| [0.0, 0.0, 0.0, v]).collect() };
        blur::boxes(&mut plane, f64::from(post), f64::from(post), Past::Nothing, passes);
        for (v, q) in m.iter_mut().zip(&plane.data) {
            *v = q[3].clamp(0.0, 1.0);
        }
    }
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
        let k = if unmultiplied { 1.0 } else { *m };
        *px = [c[0] * k, c[1] * k, c[2] * k, *m];
    });
    Ok(())
}

#[cfg(test)]
mod tests;
