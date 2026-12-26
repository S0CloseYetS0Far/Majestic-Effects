//! # M_DropShadow
//!
//! A soft shadow cast by the layer's shape. The layer's alpha is moved *Distance* px towards
//! *Direction* (0° up, clockwise; 135° casts down and to the right, light from the top left),
//! blurred by *Softness* (σ = Softness / 2), grown by *Spread* (alpha × (1 + Spread), clamped),
//! and filled with *Color* at *Opacity*. The layer is then laid over its shadow
//! (`out = layer + shadow · (1 − layer alpha)`), or the shadow is shown alone.
//!
//! The shadow is only visible where the layer has transparent areas (text, logos, cut-outs);
//! it can reach past the layer's own edges only as far as its buffer goes.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, par};

pub const PARAMS: &[ParamDef] = &[
    color("color", "Color", [0.0, 0.0, 0.0, 1.0]),
    slider("opacity", "Opacity %", 100.0, 0.0, 1000.0, 0.0, 100.0, 0),
    angle("direction", "Direction", 135.0),
    slider("distance", "Distance", 110.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("softness", "Softness", 60.0, 0.0, 1000.0, 0.0, 100.0, 1),
    slider("spread", "Spread %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    checkbox("only", "Shadow Only", false),
    slider("layerOpacity", "Layer Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.dropshadow",
    name: "M_DropShadow",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "A soft drop shadow from the layer's shape: colour, opacity, direction, distance, softness and spread.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let c = p.color("color");
    let opacity = (fin(p.f("opacity"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32 * c[3];
    let only = p.b("only");
    let layer = (fin(p.f("layerOpacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || (opacity <= 0.0 && !only && layer >= 1.0) {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let a = fin(p.f("direction"), 135.0).to_radians();
    let dist = fin(p.f("distance"), 110.0).max(0.0) * s;
    let (ox, oy) = ((a.sin() * dist) as f32, (-a.cos() * dist) as f32);
    let sigma = fin(p.f("softness"), 60.0).max(0.0) * s / 2.0;
    let grow = 1.0 + (fin(p.f("spread"), 0.0).clamp(0.0, 1000.0) / 100.0) as f32;
    // The alpha, blurred, then read moved by the offset (blurring and moving commute): one
    // channel, so the single-channel blur.
    let px = &*frame.pixels;
    let mut alpha: Vec<f32> = par::map(px.len(), |i| px[i][3]);
    if sigma > 0.05 {
        majestic_core::blur::gaussian1(&mut alpha, w, h, sigma, sigma);
    }
    // Every pixel reads the same way between two others (pixel centres at +0.5): `right` and
    // `down` whole pixels away and `tx`, `ty` of the way to the next. Transparent outside.
    let (right, down) = ((-ox).floor(), (-oy).floor());
    let (tx, ty) = (-ox - right, -oy - down);
    let (right, down) = (right as isize, down as isize);
    let row_at = |y: isize| usize::try_from(y).ok().and_then(|y| alpha.get(y * w..y * w + w));
    let draw = |px: &mut majestic_core::Px, sh: f32| {
        let sa = if opacity <= 1.0 { (sh * grow).clamp(0.0, 1.0) * opacity } else { (sh * grow * opacity).clamp(0.0, 1.0) };
        let shadow_px = [c[0] * sa, c[1] * sa, c[2] * sa, sa];
        if only {
            *px = shadow_px;
        } else {
            // The shadow stays under the layer's full shape as the layer fades.
            let k = 1.0 - px[3];
            for j in 0..4 {
                px[j] = px[j] * layer + shadow_px[j] * (1.0 - (1.0 - k) * layer);
            }
        }
    };
    par::rows(frame.pixels, w, |y0, band| {
        // The two moved rows, mixed.
        let mut line = vec![0.0f32; w + 1];
        for (i, row) in band.chunks_exact_mut(w).enumerate() {
            line.fill(0.0);
            let y = ((y0 + i) as isize).saturating_add(down);
            for (from, k) in [(row_at(y), 1.0 - ty), (row_at(y.saturating_add(1)), ty)] {
                let Some(from) = from else { continue };
                let (skip, start) = (right.unsigned_abs().min(w + 1), right >= 0);
                let (to, from) = if start { (&mut line[..], from.get(skip..).unwrap_or(&[])) } else { (&mut line[skip..], from) };
                for (o, a) in to.iter_mut().zip(from) {
                    *o += a * k;
                }
            }
            for (px, two) in row.iter_mut().zip(line.windows(2)) {
                draw(px, two[0] * (1.0 - tx) + two[1] * tx);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
