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
//!   Diffuse can reach further one way than the other (*Horizontal* / *Vertical %*); tiles can be
//!   wider than tall and the grid moved; strips can be turned (*Strip Angle*), of uneven widths,
//!   slid in an *Order* that *Progress* runs through, and streaked along their movement.
//!
//! *Shuffle Speed* gives a new random pattern that many times a second (0 holds one). *Edges*
//! says what lies past the frame: the edge pixels, nothing, the picture tiled or mirrored. *Mix*
//! blends with the original.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, popup, slider};
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS};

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
    slider("amountX", "Diffuse: Horizontal %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("amountY", "Diffuse: Vertical %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("tileAspect", "Tiles: Width %", 100.0, 5.0, 2000.0, 20.0, 500.0, 0),
    slider("gridX", "Tiles: Move Grid Across", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    slider("gridY", "Tiles: Move Grid Down", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    angle("stripAngle", "Strips: Angle", 0.0),
    slider("sizeVary", "Strips: Uneven Widths %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("order", "Strips: Order", &["Alternating", "Random", "First to Last", "Last to First", "Center Out", "Edges In"], 0),
    slider("progress", "Strips: Progress %", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("stripBlur", "Strips: Motion Blur %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    popup("edges", "Edges", &["Repeat Edge Pixels", "Transparent", "Tile", "Mirror"], 0),
    slider("reachX", "Tiles: Swap Distance Across %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("reachY", "Tiles: Swap Distance Down %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("tileDistance", "Tiles: Z Distance", 1.0, 0.05, 100.0, 0.2, 4.0, 2),
    slider("stripShift", "Strips: Shift", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    slider("slowStart", "Strips: Slow Start %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Added in 1.24.
    angle("tileTurn", "Tiles: Rotate Swap Direction", 0.0),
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
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let e = p.e("edges");
    let src = Padded::of(w, h, frame.pixels, if e == 1 { Edge::Transparent } else { Edge::Repeat });
    let wrap = match e {
        2 => Wrap::Tile,
        3 => Wrap::Reflect,
        _ => Wrap::No,
    };
    let (wf, hf) = (w as f32, h as f32);
    let at = |x: f32, y: f32| src.at(wrap.fold(x, wf), wrap.fold(y, hf));
    let shuffle = (fin(p.f("shuffle"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
    let (kx, ky) = (num("amountX", 100.0, 0.0, 1000.0) / 100.0, num("amountY", 100.0, 0.0, 1000.0) / 100.0);
    let wide = (size * num("tileAspect", 100.0, 5.0, 2000.0) / 100.0).max(1.0);
    let (gx, gy) = (num("gridX", 0.0, -5000.0, 5000.0) * s, num("gridY", 0.0, -5000.0, 5000.0) * s);
    let (tx, ty) = ((wf / wide).ceil() as u32, (hf / size).ceil() as u32);

    // Strips: across the frame at an angle; `u` runs across them and `v` along them.
    let angle = num("stripAngle", 0.0, -1e6, 1e6) + if p.b("vertical") { 90.0 } else { 0.0 };
    let turned = if p.b("vertical") { -1.0 } else { 1.0 };
    let (sn, cs) = angle.to_radians().sin_cos();
    // Exact directions for the straight cases.
    let (sn, cs) = (if sn.abs() < 1e-6 { 0.0 } else { sn }, if cs.abs() < 1e-6 { 0.0 } else { cs });
    let span = (wf * sn.abs() + hf * cs.abs()).max(1.0);
    let low = (wf * sn).min(0.0) + (hf * cs).min(0.0);
    let vary = num("sizeVary", 0.0, 0.0, 100.0) / 100.0;
    let order = p.e("order");
    let progress = num("progress", 100.0, 0.0, 100.0) / 100.0;
    let blur = num("stripBlur", 0.0, 0.0, 200.0) / 100.0;
    // How many tiles away a swap may reach (all of them at 100 %).
    let reach = |id: &str, n: u32| {
        let k = num(id, 100.0, 0.0, 100.0) / 100.0;
        (k < 1.0).then(|| (n as f32 * k).ceil() as i64)
    };
    let (rx, ry) = (reach("reachX", tx), reach("reachY", ty));
    let far = num("tileDistance", 1.0, 0.05, 100.0);
    // Where a swapped tile is taken from, turned about the tile's own place.
    let (ts, tc) = num("tileTurn", 0.0, -1e6, 1e6).to_radians().sin_cos();
    let turns = ts != 0.0 || tc != 1.0;
    let shift = num("stripShift", 0.0, -5000.0, 5000.0) * s;
    let slow = num("slowStart", 100.0, 0.0, 100.0) / 100.0;
    // How far strip `n` has slid.
    let slide = |n: i64| -> f32 {
        let across = (((n as f32 + 0.5) * size - low) / span).clamp(0.0, 1.0);
        let other = if n.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
        let random = unit(hash2(n as u32, 0x57, seed));
        let (rank, sign) = match order {
            1 => (random, other * (0.3 + 0.7 * unit(hash2(n as u32, 0x58, seed)))),
            2 => (across, 1.0),
            3 => (1.0 - across, 1.0),
            4 => ((across - 0.5).abs() * 2.0, other),
            5 => (1.0 - (across - 0.5).abs() * 2.0, other),
            _ => (0.0, other),
        };
        // Each strip takes half the progress; ordered ones start one after another.
        let local = if order == 0 { progress } else { ((progress - rank * 0.5) / 0.5).clamp(0.0, 1.0) };
        let eased = local * local * (3.0 - 2.0 * local);
        amount * sign * (local + (eased - local) * slow)
    };
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (xi, yi) = (i % w, y0 + i / w);
            let (x, y) = (xi as f32 + 0.5, yi as f32 + 0.5);
            let q = match mode {
                1 => {
                    let (cx, cy) = (((x - gx) / wide).floor(), ((y - gy) / size).floor());
                    let hcell = hash2(cx as i32 as u32, cy as i32 as u32, seed);
                    if unit(hcell) < shuffle {
                        let other = hash32(hcell ^ 0xa5);
                        let pick = |v: u32, n: u32, here: f32, reach: Option<i64>| match reach {
                            None => (v % n.max(1)) as f32,
                            Some(r) => here + ((i64::from(v) % (2 * r + 1)) - r) as f32,
                        };
                        let ox = pick(other, tx, cx, rx);
                        let oy = match ry {
                            None => ((other / tx.max(1)) % ty.max(1)) as f32,
                            Some(_) => pick(other >> 16, ty, cy, ry),
                        };
                        let (mut fx, mut fy) = (x - cx * wide, y - cy * size);
                        if far != 1.0 {
                            // Farther away, the tile shows more of the picture, smaller.
                            (fx, fy) = ((fx - wide / 2.0) * far + wide / 2.0, (fy - size / 2.0) * far + size / 2.0);
                        }
                        let (mut dx, mut dy) = ((ox - cx) * wide, (oy - cy) * size);
                        if turns {
                            (dx, dy) = (dx * tc - dy * ts, dx * ts + dy * tc);
                        }
                        at(fx + cx * wide + dx, fy + cy * size + dy)
                    } else {
                        at(x, y)
                    }
                }
                2 => {
                    let u = x * sn + y * cs - shift;
                    let mut n = (u / size).floor() as i64;
                    if vary > 0.0 {
                        // Each boundary moves by up to 0.45 of a strip.
                        let edge = |m: i64| (m as f32 + (unit(hash2(m as u32, 0x5d, seed)) - 0.5) * 0.9 * vary) * size;
                        if u < edge(n) {
                            n -= 1;
                        } else if u >= edge(n + 1) {
                            n += 1;
                        }
                    }
                    let d = slide(n);
                    let read = |d: f32| at(x - d * turned * cs, y + d * turned * sn);
                    let streak = d * blur * 0.5;
                    let taps = ((streak.abs() / 3.0).ceil() as usize).min(12);
                    if taps == 0 {
                        read(d)
                    } else {
                        let mut acc = [0.0f32; 4];
                        for k in 0..=taps {
                            let v = read(d - streak * k as f32 / taps as f32);
                            for c in 0..4 {
                                acc[c] += v[c];
                            }
                        }
                        acc.map(|v| v / (taps + 1) as f32)
                    }
                }
                _ => {
                    let hp = hash2(xi as u32, yi as u32, seed);
                    let r = unit(hash32(hp)).sqrt() * amount;
                    let (sn, cs) = majestic_core::fast::sin_cos_turns(unit(hp));
                    at(x + r * cs * kx, y + r * sn * ky)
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
