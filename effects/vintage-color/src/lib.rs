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
//!
//! *Soft Focus* and *Sharpen* work on the finished look. Two-Strip has its two camera filters
//! and print dyes, Dog Vision how much of each colour goes in and a blur per colour.
//! Three-Strip has a black *Key Layer*, Dog Vision a choice of
//! which channel pair survives and a turn of its hues; every look takes a *Tint* and *Grain*.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::blur::{self, Past};
use majestic_core::finish::FILTER;
use majestic_core::color::LUMA_709;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, join, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Two-Strip", "Three-Strip", "Bleach Bypass", "Cross Process", "Dog Vision", "Sepia"];

const OWN: &[ParamDef] = &[
    popup("mode", "Look", MODES, 0),
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("redDye", "Two-Strip: Red Dye", [1.0, 0.0, 0.0, 1.0]),
    color("cyanDye", "Two-Strip: Cyan Dye", [0.0, 0.98, 0.95, 1.0]),
    slider("keyDensity", "Three-Strip: Key Layer %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("dogPair", "Dog Vision: Colors", &["Blue and Yellow", "Red and Cyan", "Green and Magenta"], 0),
    angle("dogTurn", "Dog Vision: Turn Hues", 0.0),
    color("tint", "Tint", [1.0, 1.0, 1.0, 1.0]),
    slider("grain", "Grain %", 0.0, 0.0, 100.0, 0.0, 60.0, 0),
    color("redFilter", "Two-Strip: Red Camera Filter", [1.0, 0.0, 0.0, 1.0]),
    color("cyanFilter", "Two-Strip: Blue-Green Camera Filter", [0.0, 0.5, 0.5, 1.0]),
    slider("dogR", "Dog Vision: Red In %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dogG", "Dog Vision: Green In %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dogB", "Dog Vision: Blue In %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dogBlur1", "Dog Vision: Blur First Color", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("dogBlur2", "Dog Vision: Blur Second Color", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("softFocus", "Soft Focus", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("sharpen", "Sharpen %", 0.0, -100.0, 500.0, 0.0, 200.0, 0),
    slider("grainSize", "Grain Size", 1.0, 1.0, 40.0, 1.0, 8.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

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

/// The settings beyond the look itself.
struct Extra {
    red: [f32; 3],
    cyan: [f32; 3],
    key: f32,
    pair: usize,
    turn: Option<[[f32; 3]; 3]>,
    tint: [f32; 3],
    /// What the two records of Two-Strip see (the second is scaled so greys match the first).
    red_in: [f32; 3],
    cyan_in: [f32; 3],
    dog_in: [f32; 3],
}

impl Extra {
    fn apply(&self, mode: usize, c: [f32; 3]) -> [f32; 3] {
        let c = c.map(|v| v.max(0.0));
        let o = match mode {
            0 => {
                let see = |f: [f32; 3]| (c[0] * f[0] + c[1] * f[1] + c[2] * f[2]) / (f[0] + f[1] + f[2]).max(1e-6);
                let (r, gb) = (see(self.red_in), see(self.cyan_in));
                [0, 1, 2].map(|i| r * 1.03 * self.red[i] + gb * self.cyan[i])
            }
            1 if self.key > 0.0 => {
                let k = 1.0 - self.key * (1.0 - luma(c).clamp(0.0, 1.0));
                look(1, c).map(|v| v * k)
            }
            4 => {
                let c = [0, 1, 2].map(|i| c[i] * self.dog_in[i]);
                let mut o = match self.pair {
                    1 => {
                        let gb = (c[1] + c[2]) / 2.0;
                        [c[0], gb, gb]
                    }
                    2 => {
                        let rb = (c[0] + c[2]) / 2.0;
                        [rb, c[1], rb]
                    }
                    _ => look(4, c),
                };
                if let Some(m) = self.turn {
                    o = mat(m, o);
                }
                o
            }
            _ => look(mode, c),
        };
        [0, 1, 2].map(|i| (o[i] * self.tint[i]).max(0.0))
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if frame.width.saturating_mul(frame.height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("amount") / 100.0).clamp(0.0, 1.0) as f32;
    if amount.is_nan() || amount <= 0.0 {
        return Ok(());
    }
    let mode = p.e("mode").min(MODES.len() - 1);
    let rgb = |id: &str| {
        let c = p.color(id);
        [c[0], c[1], c[2]].map(|v| if v.is_finite() { v.clamp(0.0, 4.0) } else { 0.0 })
    };
    let fin = |v: f64| if v.is_finite() { v } else { 0.0 };
    let turn = fin(p.f("dogTurn"));
    let extra = Extra {
        red: rgb("redDye"),
        cyan: rgb("cyanDye"),
        key: (fin(p.f("keyDensity")).clamp(0.0, 100.0) / 100.0) as f32,
        pair: p.e("dogPair"),
        turn: (turn % 360.0 != 0.0).then(|| majestic_core::finish::hue_sat(turn, 1.0)),
        tint: rgb("tint"),
        red_in: rgb("redFilter"),
        cyan_in: rgb("cyanFilter"),
        dog_in: ["dogR", "dogG", "dogB"].map(|id| (fin(p.f(id)).clamp(0.0, 400.0) / 100.0) as f32),
    };
    let grain = (fin(p.f("grain")).clamp(0.0, 100.0) / 100.0) as f32 * 0.15;
    let fr = (fin(time) * 1000.0).round() as i64 as u32;
    let w = frame.width.max(1);
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let grain_size = (fin(p.f("grainSize")).clamp(1.0, 40.0) as f32 * s).max(1.0);
    // With the added controls at their defaults the fixed recipes run on their own.
    let plain = grain == 0.0
        && extra.tint == [1.0; 3]
        && match mode {
            0 => extra.red == [1.0, 0.0, 0.0] && extra.cyan == [0.0, 0.98, 0.95] && extra.red_in == [1.0, 0.0, 0.0] && extra.cyan_in == [0.0, 0.5, 0.5],
            1 => extra.key == 0.0,
            4 => extra.pair == 0 && extra.turn.is_none() && extra.dog_in == [1.0; 3],
            _ => true,
        };
    majestic_core::par::rows(frame.pixels, frame.width, |y0, band| {
        if plain {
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
            return;
        }
        for (i, px) in band.iter_mut().enumerate() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let c = [px[0] / a, px[1] / a, px[2] / a];
            let o = extra.apply(mode, c);
            let (x, y) = ((i % w) as f32, (y0 + i / w) as f32);
            let n = if grain > 0.0 { majestic_core::noise::white_gauss((x / grain_size) as u32, (y / grain_size) as u32, fr ^ 0x9a17) * grain } else { 0.0 };
            for j in 0..3 {
                let v = (c[j] + (o[j] - c[j]) * amount + n).max(0.0);
                px[j] = if v.is_finite() { v * a } else { 0.0 };
            }
        }
    });
    focus(frame, p, mode, s);
    Ok(())
}

/// The blurs and sharpening laid over the finished look (nothing at 0).
fn focus(frame: &mut Frame, p: &Params, mode: usize, s: f32) {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return;
    }
    let num = |id: &str, lo: f64, hi: f64| {
        let v = p.f(id);
        (if v.is_finite() { v.clamp(lo, hi) } else { 0.0 }) as f32
    };
    let blurred = |px: &[Px], sigma: f32| {
        let mut b = Image::from_pixels(w, h, px);
        blur::boxes(&mut b, f64::from(sigma), f64::from(sigma), Past::Edge, 3);
        b
    };
    if mode == 4 {
        // Which channels make up the two colours of the pair.
        let first = [[true, true, false], [true, false, false], [false, true, false]][p.e("dogPair").min(2)];
        for (id, mine) in [("dogBlur1", true), ("dogBlur2", false)] {
            let sigma = num(id, 0.0, 500.0) * s;
            if sigma > 0.05 {
                let b = blurred(frame.pixels, sigma);
                par::each(frame.pixels, |i, px| {
                    for c in 0..3 {
                        if first[c] == mine {
                            px[c] = b.data[i][c].min(px[3].max(px[c]));
                        }
                    }
                });
            }
        }
    }
    let sharpen = num("sharpen", -100.0, 500.0) / 100.0;
    if sharpen != 0.0 {
        let b = blurred(frame.pixels, (1.5 * s).max(0.7));
        par::each(frame.pixels, |i, px| {
            for c in 0..3 {
                px[c] = (px[c] + (px[c] - b.data[i][c]) * sharpen).max(0.0);
            }
        });
    }
    let soft = num("softFocus", 0.0, 500.0) * s;
    if soft > 0.05 {
        let b = blurred(frame.pixels, soft);
        par::each(frame.pixels, |i, px| {
            for c in 0..3 {
                px[c] = (px[c] + b.data[i][c]) / 2.0;
            }
        });
    }
}

#[cfg(test)]
mod tests;
