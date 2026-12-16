//! # M_Scramble
//!
//! * **Diffuse**: every pixel shows a random pixel within *Amount* px of it (a seeded hash per
//!   pixel): the picture dissolves into grain at its edges, like frosted glass or a sand
//!   painting.
//! * **Tile Scramble**: the picture cut into *Size* px tiles and *Shuffle %* of them swapped
//!   with random other tiles.
//! * **Strip Slide**: strips *Size* px wide across the frame, every other one slid one way and
//!   the rest the other way by *Amount* px (horizontal strips sliding sideways, or vertical
//!   strips sliding up and down with *Vertical*).
//!
//! *Shuffle Speed* gives a new random pattern that many times a second (0 holds one). Past the
//! frame edge the edge pixels repeat. *Mix* blends with the original.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Diffuse", "Tile Scramble", "Strip Slide"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Scramble", MODES, 0),
    slider("amount", "Amount", 8.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("size", "Size", 60.0, 2.0, 5000.0, 4.0, 400.0, 1),
    slider("shuffle", "Shuffle %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("vertical", "Vertical (Strip Slide)", false),
    slider("speed", "Shuffle Speed", 0.0, 0.0, 60.0, 0.0, 30.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.scramble",
    name: "M_Scramble",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Diffuse (random nearby pixels), tile scramble (shuffled tiles) and strip slide (alternating strips offset).",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let amount = fin(p.f("amount"), 8.0).max(0.0) as f32 * s;
    let size = (fin(p.f("size"), 60.0).max(2.0) as f32 * s).max(1.0);
    let speed = fin(p.f("speed"), 0.0).clamp(0.0, 60.0);
    let slot = if speed > 0.0 { (fin(time, 0.0) * speed).floor() as i64 as u32 } else { 0 };
    let seed = hash2(slot, 0x5c, fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let mode = p.e("mode").min(2);
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), Edge::Repeat);
    let shuffle = (fin(p.f("shuffle"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
    let vertical = p.b("vertical");
    let (tx, ty) = ((w as f32 / size).ceil() as u32, (h as f32 / size).ceil() as u32);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (xi, yi) = (i % w, y0 + i / w);
            let (x, y) = (xi as f32 + 0.5, yi as f32 + 0.5);
            let q = match mode {
                1 => {
                    let (cx, cy) = ((x / size).floor(), (y / size).floor());
                    let hcell = hash2(cx as u32, cy as u32, seed);
                    if unit(hcell) < shuffle {
                        let other = hash32(hcell ^ 0xa5);
                        let (ox, oy) = ((other % tx.max(1)) as f32, ((other / tx.max(1)) % ty.max(1)) as f32);
                        src.at(x - cx * size + ox * size, y - cy * size + oy * size)
                    } else {
                        src.at(x, y)
                    }
                }
                2 => {
                    let strip = if vertical { (x / size).floor() } else { (y / size).floor() };
                    let d = if (strip as i64).rem_euclid(2) == 0 { amount } else { -amount };
                    if vertical { src.at(x, y - d) } else { src.at(x - d, y) }
                }
                _ => {
                    let hp = hash2(xi as u32, yi as u32, seed);
                    let (a, r) = (unit(hp) * std::f32::consts::TAU, unit(hash32(hp)).sqrt() * amount);
                    src.at(x + r * a.cos(), y + r * a.sin())
                }
            };
            let o = *px;
            for c in 0..4 {
                px[c] = o[c] + (q[c] - o[c]) * mix;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
