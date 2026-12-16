//! # M_HalfTone
//!
//! A printing screen: the picture is redrawn with dots, lines or rings whose size follows its
//! darkness, the way newspapers and comics print tones with one ink.
//!
//! The screen is a grid of *Size* × *Size* cells turned by *Angle*. Each cell reads the
//! picture at its centre (bilinear) and its darkness `k = 1 − brightness`:
//!
//! * **Dots**: a round dot of radius `Size · √(k/π)`, so its area is `k` of the cell (dots
//!   touch at about 79 % and merge beyond).
//! * **Lines**: a band across the cell `k · Size` thick.
//! * **Rings**: circles around *Center*, *Size* apart, each `k · Size` thick (the darkness read
//!   on the ring through the pixel).
//!
//! The edges are anti-aliased over *Softness*. **Ink** modes:
//!
//! * **One Ink**: *Ink* on *Paper*.
//! * **CMY**: three screens (cyan for red's darkness, magenta for green's, yellow for blue's) at
//!   *Angle* + 15°, + 75° and + 0°, the angles printers use to avoid moiré, multiplied
//!   together on *Paper* (subtractive mixing).
//! * **Picture Colors**: dots in the cell's own colour on *Paper*.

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
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const PATTERNS: &[&str] = &["Dots", "Lines", "Rings"];
pub const INKS: &[&str] = &["One Ink", "CMY", "Picture Colors"];

pub const PARAMS: &[ParamDef] = &[
    popup("pattern", "Pattern", PATTERNS, 0),
    popup("ink", "Ink", INKS, 0),
    slider("size", "Size", 12.0, 2.0, 2000.0, 3.0, 80.0, 1),
    angle("angle", "Angle", 45.0),
    point("center", "Center (Rings)", [0.5, 0.5]),
    slider("softness", "Softness", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("inkColor", "Ink Color", [0.02, 0.02, 0.03, 1.0]),
    color("paper", "Paper Color", [1.0, 0.98, 0.93, 1.0]),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.halftone",
    name: "M_HalfTone",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Halftone printing screens: dots, lines or rings, in one ink, CMY or the picture's colours.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// One screen: cell size, turn (in turns) and the pattern.
#[derive(Clone, Copy)]
pub struct Screen {
    pub size: f32,
    pub sin: f32,
    pub cos: f32,
    pub pattern: usize,
    pub center: [f32; 2],
    pub soft: f32,
}

impl Screen {
    pub fn new(size: f32, turns: f32, pattern: usize, center: [f32; 2], softness: f32) -> Screen {
        Screen {
            size,
            sin: sin_turns(turns),
            cos: sin_turns(turns + 0.25),
            pattern,
            center,
            // Anti-aliasing half-width in pixels: at least half a pixel.
            soft: 0.5 + softness * size * 0.15,
        }
    }

    /// Where the cell of point `p` reads the picture, and `p`'s distance measure there: for
    /// dots the distance to the cell centre, for lines and rings the distance across.
    pub fn cell(&self, p: [f32; 2]) -> ([f32; 2], f32) {
        let s = self.size;
        if self.pattern == 2 {
            let d = [p[0] - self.center[0], p[1] - self.center[1]];
            let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
            let ring = (r / s).floor() + 0.5;
            let k = if r > 1e-4 { ring * s / r } else { 0.0 };
            return ([self.center[0] + d[0] * k, self.center[1] + d[1] * k], (r - ring * s).abs());
        }
        // Into screen coordinates (turned by −angle).
        let u = [p[0] * self.cos + p[1] * self.sin, -p[0] * self.sin + p[1] * self.cos];
        let cu = [((u[0] / s).floor() + 0.5) * s, ((u[1] / s).floor() + 0.5) * s];
        let back = [cu[0] * self.cos - cu[1] * self.sin, cu[0] * self.sin + cu[1] * self.cos];
        let dist = if self.pattern == 1 {
            (u[1] - cu[1]).abs()
        } else {
            ((u[0] - cu[0]).powi(2) + (u[1] - cu[1]).powi(2)).sqrt()
        };
        (back, dist)
    }

    /// Ink coverage (0–1) at distance `dist` for darkness `k`.
    pub fn coverage(&self, k: f32, dist: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        let edge = if self.pattern == 0 {
            self.size * (k / std::f32::consts::PI).sqrt()
        } else {
            k * self.size / 2.0
        };
        if k <= 0.0 {
            return 0.0;
        }
        if k >= 1.0 {
            return 1.0;
        }
        let t = ((edge + self.soft - dist) / (2.0 * self.soft)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

fn straight(p: Px) -> [f32; 3] {
    if p[3] <= 1e-6 { [1.0; 3] } else { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let size = (fin(p.f("size"), 12.0).max(2.0) * s).max(1.0) as f32;
    let turns = (fin(p.f("angle"), 45.0) / 360.0) as f32;
    let soft = (fin(p.f("softness"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
    let c = p.point("center", [w as f64, h as f64]);
    let center = [c[0] as f32, c[1] as f32];
    let pattern = p.e("pattern").min(2);
    let ink_mode = p.e("ink");
    let ink = p.color("inkColor");
    let paper = p.color("paper");
    let screens = if ink_mode == 1 {
        [turns + 15.0 / 360.0, turns + 75.0 / 360.0, turns].map(|t| Screen::new(size, t, pattern, center, soft))
    } else {
        [Screen::new(size, turns, pattern, center, soft); 3]
    };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), Edge::Repeat);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let pt = [(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5];
            let orig = *px;
            let a = orig[3];
            let out: [f32; 3] = match ink_mode {
                1 => {
                    let mut o = [paper[0], paper[1], paper[2]];
                    for ch in 0..3 {
                        let (at, dist) = screens[ch].cell(pt);
                        let k = 1.0 - straight(src.at(at[0], at[1]))[ch];
                        o[ch] *= 1.0 - screens[ch].coverage(k, dist);
                    }
                    o
                }
                m => {
                    let (at, dist) = screens[0].cell(pt);
                    let rgb = straight(src.at(at[0], at[1]));
                    let cov = screens[0].coverage(1.0 - luma(rgb).clamp(0.0, 1.0), dist);
                    let inkc = if m == 2 { rgb } else { [ink[0], ink[1], ink[2]] };
                    [0, 1, 2].map(|k| paper[k] + (inkc[k] - paper[k]) * cov)
                }
            };
            let before = straight(orig);
            for k in 0..3 {
                px[k] = (before[k] + (out[k] - before[k]) * mix) * a;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
