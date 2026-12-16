//! # M_VintageColor
//!
//! Historic film colour processes and other colour looks, each a fixed recipe on the straight
//! colour, blended in by *Amount*:
//!
//! * **Two-Strip**: early two-colour film recorded only a red and a green-blue record, so it
//!   cannot tell green from blue: out = (R, ½(G+B), ½(G+B)), warmed slightly. Skin and
//!   oranges survive, skies and foliage turn teal-grey.
//! * **Three-Strip**: dye-transfer printing's rich, separated colour: a matrix that boosts each
//!   primary against the other two (rows sum to 1, so greys stay grey).
//! * **Bleach Bypass**: skipping the bleach leaves silver in the print: the brightness laid
//!   over the colour with Overlay, then half desaturated: harsh contrast, muted colour.
//! * **Cross Process**: slide film developed as negative: contrasty red, lifted green
//!   mid-tones, blue shadows pushed up and highlights pulled down (yellow-green highlights,
//!   cyan shadows).
//! * **Dog Vision**: red-green colour blindness (dichromat simulation with the widely used
//!   simplified deuteranope matrix): the world in blues and yellows.
//! * **Sepia**: brightness toned brown, like an old print.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::LUMA_709;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const MODES: &[&str] = &["Two-Strip", "Three-Strip", "Bleach Bypass", "Cross Process", "Dog Vision", "Sepia"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Look", MODES, 0),
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.vintagecolor",
    name: "M_VintageColor",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Film colour processes: two-strip, three-strip, bleach bypass, cross process, plus dog vision and sepia.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(c: [f32; 3]) -> f32 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

fn mat(m: [[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2])
}

fn overlay(a: f32, b: f32) -> f32 {
    if a < 0.5 { 2.0 * a * b } else { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) }
}

/// The look applied to a straight colour.
pub fn look(mode: usize, c: [f32; 3]) -> [f32; 3] {
    let c = c.map(|v| v.max(0.0));
    let out = match mode {
        1 => mat([[1.3, -0.2, -0.1], [-0.15, 1.25, -0.1], [-0.1, -0.2, 1.3]], c),
        2 => {
            let l = luma(c).clamp(0.0, 1.0);
            let o = c.map(|v| overlay(v.clamp(0.0, 1.0), l));
            let lo = luma(o);
            o.map(|v| lo + (v - lo) * 0.5)
        }
        3 => {
            let s = |x: f32, k: f32| {
                let x = x.clamp(0.0, 1.0);
                let sm = x * x * (3.0 - 2.0 * x);
                x + (sm - x) * k
            };
            [s(c[0], 1.0), (s(c[1], 0.5) * 1.08).min(1.0), 0.18 + c[2].clamp(0.0, 1.0) * 0.62]
        }
        4 => mat([[0.625, 0.375, 0.0], [0.7, 0.3, 0.0], [0.0, 0.3, 0.7]], c),
        5 => {
            let l = luma(c);
            [l * 1.07, l * 0.86, l * 0.62]
        }
        _ => {
            let gb = (c[1] + c[2]) / 2.0;
            [c[0] * 1.03, gb * 0.98, gb * 0.95]
        }
    };
    out.map(|v| v.max(0.0))
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    if frame.width.saturating_mul(frame.height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("amount") / 100.0).clamp(0.0, 1.0) as f32;
    if amount.is_nan() || amount <= 0.0 {
        return Ok(());
    }
    let mode = p.e("mode").min(MODES.len() - 1);
    majestic_core::par::rows(frame.pixels, frame.width, |_, band| {
        for px in band.iter_mut() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let c = [px[0] / a, px[1] / a, px[2] / a];
            let o = look(mode, c);
            for j in 0..3 {
                let v = c[j] + (o[j] - c[j]) * amount;
                px[j] = if v.is_finite() { v * a } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
