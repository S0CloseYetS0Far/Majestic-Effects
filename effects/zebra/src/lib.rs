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
//! * **Contour Stripes** / **Color Contour Stripes**: the picture redrawn as bands that follow
//!   its brightness (each channel's own in colour), *Frequency* of them from black to white,
//!   tinted *Color*; *Phase* and *Phase Speed* move them, *Brightness*, *Offset* and *Scale By
//!   Source* shade them.
//!
//! *Source Blur* softens what is measured (stripes, hotspots and bad colours). Bad Colors also
//! checks channel and brightness limits, painting what is too low *Low Color*. Clamp Chroma has
//! *Scale Chroma*, *Scale Luma* and *Max Luma*. *Mix With Source* blends with the original.
//!
//! *Output* = Matte shows only where the check flags or the pattern is lit; *Stripe Saturation*
//! colours the contour stripes more or less.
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

use majestic_core::fast::Fraction as _;
use majestic_core::color::LUMA_709;
use majestic_core::blur::gaussian_edges;
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider};
use majestic_core::sample::Edge;
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Zebra", "Zebra Color", "Hotspots", "Bad Colors", "Clamp Chroma", "Contour Stripes", "Color Contour Stripes"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Check", MODES, 0),
    slider("level", "Level %", 95.0, 0.0, 200.0, 0.0, 110.0, 1),
    slider("maxChroma", "Max Chroma %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    color("color", "Color", [1.0, 0.0, 0.8, 1.0]),
    slider("stripe", "Stripe Width", 6.0, 1.0, 200.0, 1.0, 30.0, 1),
    angle("angle", "Angle", 45.0),
    slider("speed", "Speed", 1.0, -20.0, 20.0, -5.0, 5.0, 2),
    slider("sourceBlur", "Source Blur", 0.0, 0.0, 1000.0, 0.0, 50.0, 1),
    slider("frequency", "Frequency", 4.0, 0.01, 200.0, 0.5, 20.0, 2),
    slider("freqRed", "Red Frequency", 1.0, 0.0, 20.0, 0.0, 3.0, 2),
    slider("freqGreen", "Green Frequency", 1.1, 0.0, 20.0, 0.0, 3.0, 2),
    slider("freqBlue", "Blue Frequency", 1.2, 0.0, 20.0, 0.0, 3.0, 2),
    slider("phase", "Phase", 0.0, -1000.0, 1000.0, 0.0, 1.0, 2),
    slider("phaseSpeed", "Phase Speed", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offset", "Offset %", 0.0, -800.0, 200.0, -100.0, 100.0, 0),
    slider("scaleSource", "Scale By Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("minLevel", "Min Channel %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("maxLevel", "Max Channel %", 100.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("minLuma", "Min Luma %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("maxLuma", "Max Luma %", 100.0, 0.0, 400.0, 0.0, 100.0, 1),
    color("lowColor", "Low Color", [0.0, 0.0, 1.0, 1.0]),
    slider("scaleChroma", "Scale Chroma %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("scaleLuma", "Scale Luma %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("mixSource", "Mix With Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("phaseRed", "Red Phase", 0.0, -1000.0, 1000.0, 0.0, 1.0, 2),
    slider("phaseGreen", "Green Phase", 0.0, -1000.0, 1000.0, 0.0, 1.0, 2),
    slider("phaseBlue", "Blue Phase", 0.0, -1000.0, 1000.0, 0.0, 1.0, 2),
    // Added in 1.24.
    popup("output", "Output", &["Picture", "Matte"], 0),
    slider("saturation", "Stripe Saturation %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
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
    let pct = |id: &str, d: f64| (fin(p.f(id), d) / 100.0) as f32;
    let level = pct("level", 95.0);
    // Matte: white where the check flags (or the pattern is lit), black elsewhere.
    let matte = p.e("output") == 1;
    let col = if matte { [1.0; 4] } else { p.color("color") };
    let low = if matte { [1.0; 4] } else { p.color("lowColor") };
    let sat = pct("saturation", 100.0).clamp(0.0, 10.0);
    let max_c = pct("maxChroma", 80.0).clamp(0.0, 1.0);
    let stripe = (fin(p.f("stripe"), 6.0).max(1.0) as f32 * s).max(1.0);
    let turn = (fin(p.f("angle"), 45.0) / 360.0) as f32;
    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
    let phase = (fin(time, 0.0) * fin(p.f("speed"), 1.0)) as f32;
    let mix = if matte { 0.0 } else { pct("mixSource", 0.0).clamp(0.0, 1.0) };
    let (min_v, max_v) = (pct("minLevel", 0.0), pct("maxLevel", 100.0));
    let (min_l, max_l) = (pct("minLuma", 0.0), pct("maxLuma", 100.0));
    let (chroma_k, luma_k) = (pct("scaleChroma", 100.0), pct("scaleLuma", 100.0));
    let freq = fin(p.f("frequency"), 4.0).clamp(0.01, 200.0) as f32;
    let each = ["freqRed", "freqGreen", "freqBlue"].map(|id| freq * fin(p.f(id), 1.0).clamp(0.0, 20.0) as f32);
    let drift = ((fin(p.f("phase"), 0.0) + fin(time, 0.0) * fin(p.f("phaseSpeed"), 0.0)).fraction()) as f32;
    let phases = ["phaseRed", "phaseGreen", "phaseBlue"].map(|id| fin(p.f(id), 0.0).fraction() as f32);
    let (bright, offset, by_source) = (pct("brightness", 100.0), pct("offset", 0.0), pct("scaleSource", 0.0).clamp(0.0, 1.0));
    // The plain zebra and hotspots.
    if mode <= 2 && fin(p.f("sourceBlur"), 0.0) <= 0.0 && mix == 0.0 && !matte {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let a = px[3];
                if a <= 1e-6 {
                    continue;
                }
                let c = [px[0] / a, px[1] / a, px[2] / a];
                if luma(c) <= level {
                    continue;
                }
                let out = if mode == 2 {
                    [col[0], col[1], col[2]]
                } else {
                    let (x, y) = ((i % w) as f32, (y0 + i / w) as f32);
                    let u = (x * cs + y * sn) / (stripe * 2.0) + phase;
                    match (mode, u.fraction() < 0.5) {
                        (0, true) => [1.0; 3],
                        (0, false) => [0.0; 3],
                        (_, true) => [col[0], col[1], col[2]],
                        _ => continue,
                    }
                };
                for j in 0..3 {
                    px[j] = out[j] * a;
                }
            }
        });
        return Ok(());
    }
    // What is measured, softened when asked.
    let blur = fin(p.f("sourceBlur"), 0.0).clamp(0.0, 1000.0) * f64::from(s) / 2.0;
    let soft = (blur > 0.0).then(|| gaussian_edges(&Image::from_pixels(w, h, frame.pixels), blur, blur, Edge::Repeat));
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let c = [px[0] / a, px[1] / a, px[2] / a];
            let seen = match soft.as_ref().and_then(|b| b.data.get(y0 * w + i)) {
                Some(q) if q[3] > 1e-6 => [q[0] / q[3], q[1] / q[3], q[2] / q[3]],
                _ => c,
            };
            // Nothing: the pixel is not flagged.
            let out: Option<[f32; 3]> = 'check: {
            Some(match mode {
                0 | 1 => {
                    if luma(seen) <= level {
                        break 'check None;
                    }
                    let (x, y) = ((i % w) as f32, (y0 + i / w) as f32);
                    let u = (x * cs + y * sn) / (stripe * 2.0) + phase;
                    let on = u.fraction() < 0.5;
                    match (mode, on) {
                        (0, true) => [1.0; 3],
                        (0, false) => [0.0; 3],
                        (_, true) => [col[0], col[1], col[2]],
                        _ => break 'check None,
                    }
                }
                2 => {
                    if luma(seen) <= level {
                        break 'check None;
                    }
                    [col[0], col[1], col[2]]
                }
                3 => {
                    let (hi, lo) = (seen[0].max(seen[1]).max(seen[2]), seen[0].min(seen[1]).min(seen[2]));
                    let l = luma(seen);
                    if hi > max_v + 1e-4 || l > max_l + 1e-4 || hi - lo > max_c + 1e-4 {
                        [col[0], col[1], col[2]]
                    } else if lo < min_v - 1e-4 || l < min_l - 1e-4 {
                        [low[0], low[1], low[2]]
                    } else {
                        break 'check None;
                    }
                }
                4 => {
                    let mut c = c;
                    if luma_k != 1.0 || chroma_k != 1.0 || max_l != 1.0 {
                        let l = luma(c);
                        let to = (l * luma_k).min(max_l);
                        c = c.map(|v| to + (v - l) * chroma_k);
                    }
                    clamp_chroma(c, max_c)
                }
                m => {
                    let l = luma(seen);
                    let v = [0, 1, 2].map(|k| {
                        let x = if m == 6 { seen[k] * each[k] } else { l * freq };
                        let own = if m == 6 { phases[k] } else { 0.0 };
                        let wave = 0.5 - 0.5 * sin_turns(x + drift + own + 0.25);
                        wave * (1.0 + (if m == 6 { seen[k] } else { l } - 1.0) * by_source)
                    });
                    [0, 1, 2].map(|k| (v[k] * col[k] * bright + offset * (1.0 - v[k])).max(0.0))
                }
            })
            };
            let out = match out {
                Some(v) if matte && mode == 4 => [if (0..3).any(|j| (v[j] - c[j]).abs() > 1e-4) { 1.0 } else { 0.0 }; 3],
                Some(v) if mode >= 5 && sat != 1.0 && !matte => {
                    let l = luma(v);
                    v.map(|x| (l + (x - l) * sat).max(0.0))
                }
                Some(v) if matte => [luma(v); 3],
                Some(v) => v,
                None if matte => [0.0; 3],
                None => continue,
            };
            for j in 0..3 {
                px[j] = (out[j] + (c[j] - out[j]) * mix) * a;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
