//! # M_Defocus
//!
//! A lens defocus: every point spreads into the shape of the aperture (bokeh), unlike a
//! Gaussian blur's soft smudge.
//!
//! * **Aperture**: round, or a polygon of *Blades* sides turned by *Rotation*. Each output
//!   point averages the picture over that shape of radius *Radius*, sampled at up to 48 points
//!   on a Vogel (sunflower) spiral, whose even spread over the disc avoids banding; for a
//!   polygon each sample's distance is scaled to the polygon's edge in its direction,
//!   `cos(π/n) / cos(θ mod (2π/n) − π/n)`.
//! * **Highlights**: brightness above *Threshold* is multiplied by up to 1 + *Highlight Boost*
//!   before the averaging, so lights turn into bright, clearly shaped discs, as on a real lens.
//! * **Prism**: red spread wider and blue narrower than green by *Prism* %: the coloured edges
//!   of cheap or vintage lenses.
//! * **Focus**: everywhere, or **Tilt-Shift**: sharp in a band at *Focus Height* (*Focus
//!   Width* tall), defocusing smoothly above and below (the miniature look).
//!
//! * **Bokeh Style** (1.20.0): Flat discs, **Ring** (the doughnut bokeh of a mirror /
//!   catadioptric lens: the middle 55 % of the disc is dark), **Soap Bubble** (bright rims, as
//!   from over-corrected vintage lenses) or **Onion Rings** (concentric ripples from aspherical
//!   elements). *Rel Height* squeezes the shape (100 % round, 50 % an anamorphic oval) and
//!   *Roundness* bends a polygon's sides towards a circle.
//! * **Free Lens**: the focus band of Tilt-Shift turned by *Focus Angle* (both modes use it),
//!   plus a warm *Light Leak* that rises with the defocus on the side away from the band:
//!   the "lens whacking" look of a lens held loose in front of the camera.
//!
//! * **Aperture detail**: *Rim Weight* brightens the rim of every disc (or its middle when
//!   negative), *Blade Notch* cuts the sides into a star, *Lens Noise* mottles the disc as a
//!   dirty lens does, and *Cat's Eye* clips the discs towards the corners as a lens barrel does.
//! * **Colour**: *Fringe Colors* picks which colours *Prism* spreads; *Chroma Distort* pulls red
//!   and blue apart towards the frame edges. *Light Gamma* above 1 averages in linear light, so
//!   bright things spread more strongly.
//!   *Defocus Tint* colours the defocused picture.
//! * **Soften** adds a Gaussian over the discs; *Edges* picks what lies past the frame.
//!
//! Defocus wider than 6 px is worked out on a half, quarter or eighth size copy (where the
//! radius is about 6 px or less) with up to 48 samples, and scaled back up. Animate *Radius* for a rack focus.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::color::LUMA_709;
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, join, popup, slider};
use majestic_core::pyramid::{down_to, up2};
use majestic_core::blur::gaussian_edges;
use majestic_core::noise::Gradient;
use majestic_core::sample::{Edge, Padded, Wrap, extended};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    slider("radius", "Radius", 40.0, 0.0, 1000.0, 0.0, 100.0, 1),
    slider("blades", "Blades (0 = round)", 0.0, 0.0, 12.0, 0.0, 9.0, 0),
    angle("rotation", "Rotation", 0.0),
    slider("boost", "Highlight Boost %", 150.0, 0.0, 2000.0, 0.0, 500.0, 0),
    slider("threshold", "Threshold %", 75.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("prism", "Prism %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    popup("focus", "Focus", &["Everywhere", "Tilt-Shift", "Free Lens"], 0),
    slider("focusY", "Focus Height %", 55.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("focusW", "Focus Width %", 15.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // 1.20.0
    popup("bokehStyle", "Bokeh Style", &["Flat", "Ring", "Soap Bubble", "Onion Rings"], 0),
    slider("relHeight", "Rel Height %", 100.0, 10.0, 300.0, 25.0, 200.0, 0),
    slider("roundness", "Roundness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("focusAngle", "Focus Angle", 0.0),
    slider("leak", "Light Leak %", 40.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("leakColor", "Leak Color", [1.0, 0.45, 0.15, 1.0]),
    slider("rim", "Rim Weight %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("notch", "Blade Notch %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lensNoise", "Lens Noise %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseFreq", "Noise Frequency", 4.0, 0.1, 100.0, 0.5, 12.0, 1),
    slider("noiseSeed", "Noise Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("fringe", "Fringe Colors", &["Red / Blue", "Green / Magenta"], 0),
    slider("chromaDistort", "Chroma Distort %", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
    slider("gamma", "Light Gamma", 1.0, 0.1, 5.0, 0.5, 3.0, 2),
    slider("soften", "Soften", 0.0, 0.0, 500.0, 0.0, 30.0, 1),
    slider("catsEye", "Cat's Eye %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    popup("edges", "Edges", &["Repeat", "Transparent", "Reflect"], 0),
    popup("output", "Output", &["Colour", "Black And White"], 0),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[color("scaleColor", "Defocus Tint", [1.0, 1.0, 1.0, 1.0])];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.defocus",
    name: "M_Defocus",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Lens defocus with round or bladed bokeh, bright highlight discs, prism colour split and tilt-shift focus.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The weight of a sample at unit radius `r` for bokeh style `style`.
pub fn style_weight(style: usize, r: f32) -> f32 {
    match style {
        1 => if r < 0.55 { 0.0 } else { 1.0 },
        2 => 0.35 + 0.65 * r * r * r,
        3 => 1.0 + 0.35 * (r * 22.0).sin(),
        _ => 1.0,
    }
}

pub use majestic_core::bokeh::kernel;

/// The straight colour of every pixel raised to `power` (premultiplied in and out).
fn regamma(img: &mut Image, power: f32) {
    par::each(&mut img.data, |_, px| {
        let a = px[3];
        if a > 1e-6 {
            for v in px.iter_mut().take(3) {
                let c = (*v / a).max(0.0).powf(power) * a;
                *v = if c.is_finite() { c } else { 0.0 };
            }
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)?;
    if p.e("output") == 1 {
        par::each(frame.pixels, |_, px| {
            let l = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
            *px = [l, l, l, px[3]];
        });
    }
    Ok(())
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let mix = (fin(p.f("mix"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let radius = fin(p.f("radius"), 40.0).max(0.0) as f32 * s;
    // The defocused picture times this.
    let t = p.color("scaleColor");
    let tint = [t[0], t[1], t[2], 1.0].map(|v| v.max(0.0));
    if w == 0 || h == 0 || mix <= 0.0 || (radius < 0.5 && tint == [1.0; 4]) {
        return Ok(());
    }
    let boost = (fin(p.f("boost"), 150.0).clamp(0.0, 2000.0) / 100.0) as f32;
    let thr = (fin(p.f("threshold"), 75.0).clamp(0.0, 100.0) / 100.0) as f32;
    let prism = (fin(p.f("prism"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let blades = fin(p.f("blades"), 0.0).clamp(0.0, 12.0).round() as u32;
    let turn = (fin(p.f("rotation"), 0.0) as f32).to_radians();
    let focus_mode = p.e("focus").min(2);
    let tilt = focus_mode >= 1;
    let fy = (fin(p.f("focusY"), 55.0) / 100.0) as f32 * h as f32;
    // The focus line through (w/2, fy) at Focus Angle: signed distance d(x, y) = n·(p − c).
    let (fa_s, fa_c) = (fin(p.f("focusAngle"), 0.0) as f32).to_radians().sin_cos();
    let (fcx, fcy) = (w as f32 / 2.0, fy);
    let dist = move |x: f32, y: f32| (x - fcx) * -fa_s + (y - fcy) * fa_c;
    let style = p.e("bokehStyle").min(3);
    let rel_h = (fin(p.f("relHeight"), 100.0).clamp(10.0, 300.0) / 100.0) as f32;
    let roundness = (fin(p.f("roundness"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let fw = ((fin(p.f("focusW"), 15.0).clamp(0.0, 100.0) / 100.0) as f32 * h as f32 / 2.0).max(0.5);
    let pct = |id: &str, lo: f64, hi: f64| (fin(p.f(id), 0.0).clamp(lo, hi) / 100.0) as f32;
    let rim = pct("rim", -100.0, 100.0);
    let notch = pct("notch", 0.0, 100.0);
    let dirt = pct("lensNoise", 0.0, 400.0);
    let cats = pct("catsEye", -100.0, 100.0);
    let chroma = pct("chromaDistort", -100.0, 100.0) * 0.05;
    let gamma = fin(p.f("gamma"), 1.0).clamp(0.1, 5.0) as f32;
    let soften = fin(p.f("soften"), 0.0).clamp(0.0, 500.0) as f32 * s;
    let edges = p.e("edges");
    // Highlights boosted (premultiplied colour times 1 + boost · smoothstep).
    let mut lit = Image::from_pixels(w, h, frame.pixels);
    if boost > 0.0 {
        par::each(&mut lit.data, |_, px| {
            if px[3] <= 1e-6 {
                return;
            }
            let l = (LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2]) / px[3];
            let t = ((l - thr) / (1.0 - thr).max(0.05)).clamp(0.0, 1.0);
            let k = 1.0 + boost * t * t * (3.0 - 2.0 * t);
            for v in px.iter_mut().take(3) {
                *v *= k;
            }
        });
    }
    if gamma != 1.0 {
        regamma(&mut lit, gamma);
    }
    // Down to where samples are about 8 px apart.
    let widest = radius * (1.0 + prism);
    let mut level = 0u32;
    while level < 3 && widest / (1u32 << level) as f32 > 6.0 && (w >> (level + 1)) >= 8 && (h >> (level + 1)) >= 8 {
        level += 1;
    }
    let mut small = lit;
    for l in 1..=level {
        small = down_to(&small, l);
    }
    let scale = (1u32 << level) as f32;
    let r_l = radius / scale;
    let n = ((r_l * r_l * 0.8) as usize).clamp(16, 48);
    let mut ker = kernel(n, blades, turn);
    if blades >= 3 && roundness > 0.0 {
        for (k, c) in ker.iter_mut().zip(kernel(n, 0, turn)) {
            k[0] += (c[0] - k[0]) * roundness;
            k[1] += (c[1] - k[1]) * roundness;
        }
    }
    // Each sample's style weight (by its radius on the round disc).
    let wts: Vec<f32> = kernel(n, 0, turn).iter().map(|c| style_weight(style, (c[0] * c[0] + c[1] * c[1]).sqrt())).collect();
    let mut wts = wts;
    if rim != 0.0 || dirt > 0.0 {
        let grain = Gradient::new(0x1e_45 ^ fin(p.f("noiseSeed"), 0.0).max(0.0) as u32);
        let freq = fin(p.f("noiseFreq"), 4.0).clamp(0.1, 100.0) as f32;
        for (w, c) in wts.iter_mut().zip(kernel(n, 0, turn)) {
            *w *= (1.0 + rim * (2.0 * (c[0] * c[0] + c[1] * c[1]) - 1.0)).max(0.0);
            if dirt > 0.0 {
                *w *= (1.0 + dirt * 2.0 * grain.at(c[0] * freq + 0.37, c[1] * freq + 0.61, 0.5)).max(0.0);
            }
        }
    }
    let wsum: f32 = wts.iter().sum::<f32>().max(1e-6);
    if blades >= 3 && notch > 0.0 {
        // Each side bent in towards its middle: a star.
        let seg = std::f32::consts::TAU / blades as f32;
        for k in &mut ker {
            let t = (k[1].atan2(k[0]) - turn).rem_euclid(seg) - seg / 2.0;
            let cut = 1.0 - 0.6 * notch * (1.0 - (t.abs() / (seg / 2.0)).min(1.0));
            *k = k.map(|v| v * cut);
        }
    }
    // Where each sample lies in the round disc, for the barrel clipping it.
    let shape = ker.clone();
    for k in &mut ker {
        k[1] *= rel_h;
    }
    let (sw, sh) = (small.width, small.height);
    // Mirrored edges: the small copy grown as far as the samples reach.
    let margin = if edges == 2 { ((r_l * (1.0 + prism) * rel_h.max(1.0)).ceil() as usize).saturating_add(2).min(1024) } else { 0 };
    let src = match edges {
        2 => Padded::new(&extended(&small.data, sw, sh, margin, margin, Wrap::Reflect), Edge::Repeat),
        1 => Padded::new(&small, Edge::Transparent),
        _ => Padded::new(&small, Edge::Repeat),
    };
    let m = margin as f32;
    let ks = match p.e("fringe") {
        1 => [1.0 - prism / 2.0, 1.0 + prism, 1.0 - prism / 2.0],
        _ => [1.0 + prism, 1.0, 1.0 - prism],
    };
    // Red magnified and blue shrunk about the frame's middle.
    let zoom = [1.0 - chroma, 1.0, 1.0 + chroma];
    let (mx, my) = (sw as f32 / 2.0, sh as f32 / 2.0);
    let corner = (mx * mx + my * my).sqrt().max(1.0);
    let mut out = Image::new(sw, sh);
    par::rows(&mut out.data, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % sw) as f32 + 0.5, (y0 + i / sw) as f32 + 0.5);
            // Tilt-shift: the radius grows with the distance from the focus band.
            let f = if tilt {
                let d = (dist(x * scale, y * scale).abs() - fw).max(0.0) / (h as f32 * 0.35);
                d.min(1.0)
            } else {
                1.0
            };
            let r = r_l * f;
            let mut acc = [0.0f32; 4];
            let mut total = wsum;
            // Cat's Eye: a second disc, pushed towards the middle of the frame, clips this one.
            let shift = if cats != 0.0 { [(mx - x) / corner * cats * 1.6, (my - y) / corner * cats * 1.6] } else { [0.0; 2] };
            let clipped = cats != 0.0;
            if clipped {
                total = 0.0;
            }
            for ((k, wt), at) in ker.iter().zip(&wts).zip(&shape) {
                if clipped {
                    let (dx, dy) = (at[0] - shift[0], at[1] - shift[1]);
                    if dx * dx + dy * dy > 1.0 {
                        continue;
                    }
                    total += wt;
                }
                if prism > 0.0 {
                    for c in 0..3 {
                        let q = src.at(x + m + k[0] * r * ks[c], y + m + k[1] * r * ks[c]);
                        acc[c] += q[c] * wt;
                        if c == 1 {
                            acc[3] += q[3] * wt;
                        }
                    }
                } else {
                    let q = src.at(x + m + k[0] * r, y + m + k[1] * r);
                    for c in 0..4 {
                        acc[c] += q[c] * wt;
                    }
                }
            }
            *o = if total > 1e-6 { acc.map(|v| v / total) } else { src.at(x + m, y + m) };
        }
    });
    // Red magnified and blue shrunk: the defocused copy read again (one read a channel, not one
    // for every sample of the lens).
    if chroma != 0.0 {
        let soft = Padded::new(&out, if edges == 1 { Edge::Transparent } else { Edge::Repeat });
        par::rows(&mut out.data, sw, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (x, y) = ((i % sw) as f32 + 0.5, (y0 + i / sw) as f32 + 0.5);
                for c in [0, 2] {
                    o[c] = soft.at(mx + (x - mx) * zoom[c], my + (y - my) * zoom[c])[c];
                }
            }
        });
    }
    if soften > 0.0 {
        let sg = f64::from(soften / scale / 2.0);
        out = gaussian_edges(&out, sg, sg, if edges == 1 { Edge::Transparent } else { Edge::Repeat });
    }
    let mut big = out;
    for l in (0..level).rev() {
        big = up2(&big, w.div_ceil(1 << l), h.div_ceil(1 << l));
    }
    if gamma != 1.0 {
        regamma(&mut big, 1.0 / gamma);
    }
    let leak = if focus_mode == 2 { (fin(p.f("leak"), 40.0).clamp(0.0, 400.0) / 100.0) as f32 } else { 0.0 };
    let lc = p.color("leakColor");
    par::each(frame.pixels, |i, px| {
        let q = &big.data[i];
        // Tilt-shift: the focus band comes straight from the picture (no resampling there).
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let k = if tilt {
            ((dist(x, y).abs() - fw).max(0.0) / (h as f32 * 0.05)).min(1.0)
        } else {
            1.0
        } * mix;
        for c in 0..4 {
            let v = px[c] + (q[c] * tint[c] - px[c]) * k;
            px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        if leak > 0.0 {
            // Light leaking in on the far side of the band, growing with the defocus.
            let d = dist(x, y);
            let side = if d > 0.0 { 1.0 } else { 0.35 };
            let g = (((d.abs() - fw).max(0.0)) / (h as f32 * 0.5)).min(1.0);
            let l = leak * g * g * side * lc[3] * mix;
            for c in 0..3 {
                px[c] += (lc[c] * l).min(1.0) * (1.0 - px[c]).max(0.0);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
