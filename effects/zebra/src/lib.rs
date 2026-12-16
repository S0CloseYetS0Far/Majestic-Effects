//! # M_Zebra
//!
//! Exposure and colour checks, as on a camera monitor, plus a safety clamp:
//!
//! * **Zebra**: diagonal stripes over everything brighter than *Level* (Rec. 709 luma, the
//!   camera "zebra" that warns of clipping); **Zebra Color** paints them in *Color* instead of
//!   black and white.
//! * **Hotspots**: the areas above *Level* painted solid *Color*, the rest left as it is.
//! * **Bad Colors**: pixels outside the legal broadcast range painted *Color*: any channel
//!   above 100 % or below 0, or a saturation (chroma: max − min of R, G, B) above *Max Chroma*.
//! * **Clamp Chroma**: the colour pulled towards its own grey just enough that its chroma is at
//!   most *Max Chroma*, and channels kept in 0–1: a legaliser for over-saturated colour.
//!
//! *Stripe Width* and *Angle* shape the zebra stripes; they move with time at *Speed* so they
//! read as a warning rather than as part of the picture.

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
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const MODES: &[&str] = &["Zebra", "Zebra Color", "Hotspots", "Bad Colors", "Clamp Chroma"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Check", MODES, 0),
    slider("level", "Level %", 95.0, 0.0, 200.0, 0.0, 110.0, 1),
    slider("maxChroma", "Max Chroma %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    color("color", "Color", [1.0, 0.0, 0.8, 1.0]),
    slider("stripe", "Stripe Width", 6.0, 1.0, 200.0, 1.0, 30.0, 1),
    angle("angle", "Angle", 45.0),
    slider("speed", "Speed", 1.0, -20.0, 20.0, -5.0, 5.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.zebra",
    name: "M_Zebra",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Camera checks and legalising: zebra stripes over bright areas, hotspots, out-of-range colours, chroma clamp.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(c: [f32; 3]) -> f32 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

/// `c` with its chroma (max − min) brought down to `max` by moving it towards its luma, then
/// clamped to 0–1.
pub fn clamp_chroma(c: [f32; 3], max: f32) -> [f32; 3] {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let chroma = hi - lo;
    let mut o = c;
    if chroma > max && chroma > 1e-6 {
        let l = luma(c);
        let k = max / chroma;
        o = c.map(|v| l + (v - l) * k);
    }
    o.map(|v| v.clamp(0.0, 1.0))
}

/// Whether a colour is outside the legal range.
pub fn is_bad(c: [f32; 3], max_chroma: f32) -> bool {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    hi > 1.0 + 1e-4 || lo < -1e-4 || hi - lo > max_chroma + 1e-4
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let mode = p.e("mode").min(MODES.len() - 1);
    let level = (fin(p.f("level"), 95.0) / 100.0) as f32;
    let max_c = (fin(p.f("maxChroma"), 80.0).clamp(0.0, 100.0) / 100.0) as f32;
    let col = p.color("color");
    let stripe = (fin(p.f("stripe"), 6.0).max(1.0) as f32 * s).max(1.0);
    let turn = (fin(p.f("angle"), 45.0) / 360.0) as f32;
    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
    let phase = (fin(time, 0.0) * fin(p.f("speed"), 1.0)) as f32;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let c = [px[0] / a, px[1] / a, px[2] / a];
            let out = match mode {
                0 | 1 => {
                    if luma(c) <= level {
                        continue;
                    }
                    let (x, y) = ((i % w) as f32, (y0 + i / w) as f32);
                    let u = (x * cs + y * sn) / (stripe * 2.0) + phase;
                    let on = u.rem_euclid(1.0) < 0.5;
                    match (mode, on) {
                        (0, true) => [1.0; 3],
                        (0, false) => [0.0; 3],
                        (_, true) => [col[0], col[1], col[2]],
                        _ => continue,
                    }
                }
                2 => {
                    if luma(c) <= level {
                        continue;
                    }
                    [col[0], col[1], col[2]]
                }
                3 => {
                    if !is_bad(c, max_c) {
                        continue;
                    }
                    [col[0], col[1], col[2]]
                }
                _ => clamp_chroma(c, max_c),
            };
            for j in 0..3 {
                px[j] = out[j] * a;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
