//! # M_VideoDamage
//!
//! Damaged video, new on every frame (all randomness is hashed from the frame time and *Seed*):
//!
//! * **VHS**: the colour smears to the right of the picture (the colour difference `RGB − Y` is
//!   box-blurred along the row by *Colour Bleed* and shifted by half of it, as tape's narrow
//!   colour bandwidth does), every row jitters sideways a little, a few **tracking** bands tear
//!   sideways with noise in them, plus luma noise and faint scan lines.
//! * **TV**: an analogue set: static, a faint ghost (the picture again a few pixels to the
//!   right), a bright bar rolling down the screen (*Roll Speed*) and scan lines.
//! * **Scan Lines**: dark lines every *Line Spacing* px (a smooth cosine profile), optionally in
//!   black and white (*Mono*).
//! * **JPEG**: real block compression. The picture is turned into Y, Cb, Cr; each 8 × 8 block
//!   (or 16 / 32 with *Block Size*, by working on an averaged copy) is transformed with the
//!   discrete cosine transform, divided by the standard JPEG quantisation tables scaled for
//!   *Quality* and rounded, then transformed back: blocks, ringing and colour smears, exactly
//!   the artefacts of a heavily compressed image.
//!
//! *Amount* fades the damage in and out.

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
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["VHS", "TV", "Scan Lines", "JPEG", "Digital Damage"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Damage", MODES, 0),
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("bleed", "Colour Bleed", 8.0, 0.0, 200.0, 0.0, 40.0, 1),
    slider("tracking", "Tracking %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("noise", "Noise %", 15.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("spacing", "Line Spacing", 3.0, 1.0, 100.0, 1.0, 16.0, 1),
    slider("lines", "Line Strength %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("mono", "Mono", false),
    slider("roll", "Roll Speed", 0.3, -20.0, 20.0, -2.0, 2.0, 2),
    slider("quality", "JPEG Quality", 15.0, 1.0, 100.0, 1.0, 100.0, 0),
    popup("block", "Block Size", &["8", "16", "32"], 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    // Digital Damage (1.20.0)
    slider("damageSize", "Damage Size", 24.0, 2.0, 1000.0, 4.0, 120.0, 1),
    slider("damageRate", "Damage Changes / s", 12.0, 0.0, 120.0, 0.0, 30.0, 1),
    checkbox("dShift", "Block Shift", true),
    checkbox("dPixelate", "Pixelate", true),
    checkbox("dNoise", "Block Noise", true),
    checkbox("dInvert", "Invert", true),
    checkbox("dFlow", "Flow", true),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.videodamage",
    name: "M_VideoDamage",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "VHS colour bleed and tracking, analogue TV static and rolling bar, scan lines, and real JPEG block compression.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(p: &Px) -> f32 {
    LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]
}

fn rnd(a: u32, b: u32, seed: u32) -> f32 {
    unit(hash2(a, b, seed))
}

/// How much scan lines darken row `y` (0–1): a cosine dip once every `spacing` rows.
pub fn line_dip(y: usize, spacing: f32) -> f32 {
    let ph = ((y as f32 + 0.5) / spacing).fract();
    0.5 + 0.5 * (ph * std::f32::consts::TAU).cos()
}

/// `row` sampled at `x − shift` (linear, ends repeated).
fn shifted(row: &[Px], x: usize, shift: f32) -> Px {
    let n = row.len();
    let fx = (x as f32 - shift).clamp(0.0, (n - 1) as f32);
    let i = (fx as usize).min(n.saturating_sub(2));
    let f = fx - i as f32;
    let (a, b) = (row[i], row[(i + 1).min(n - 1)]);
    [0, 1, 2, 3].map(|c| a[c] + (b[c] - a[c]) * f)
}

/// Standard JPEG quantisation tables (ITU T.81 Annex K), luminance and chrominance.
const QY: [f32; 64] = [
    16., 11., 10., 16., 24., 40., 51., 61., 12., 12., 14., 19., 26., 58., 60., 55., 14., 13., 16., 24., 40., 57., 69., 56., 14., 17.,
    22., 29., 51., 87., 80., 62., 18., 22., 37., 56., 68., 109., 103., 77., 24., 35., 55., 64., 81., 104., 113., 92., 49., 64., 78.,
    87., 103., 121., 120., 101., 72., 92., 95., 98., 112., 100., 103., 99.,
];
const QC: [f32; 64] = [
    17., 18., 24., 47., 99., 99., 99., 99., 18., 21., 26., 66., 99., 99., 99., 99., 24., 26., 56., 99., 99., 99., 99., 99., 47., 66.,
    99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99.,
    99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99., 99.,
];

/// The IJG quality scaling of a quantisation table.
pub fn scaled_table(t: &[f32; 64], quality: f32) -> [f32; 64] {
    let q = quality.clamp(1.0, 100.0);
    let s = if q < 50.0 { 5000.0 / q } else { 200.0 - 2.0 * q };
    t.map(|v| ((v * s + 50.0) / 100.0).floor().clamp(1.0, 255.0))
}

/// One 8 × 8 block (values 0–255 − 128) through DCT, quantisation and back, in place.
pub fn jpeg_block(b: &mut [f32; 64], q: &[f32; 64], cos: &[[f32; 8]; 8]) {
    let c = |k: usize| if k == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
    // Forward DCT, separable: rows then columns.
    let mut tmp = [0.0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for x in 0..8 {
                s += b[y * 8 + x] * cos[x][u];
            }
            tmp[y * 8 + u] = s * c(u) * 0.5;
        }
    }
    let mut coef = [0.0f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                s += tmp[y * 8 + u] * cos[y][v];
            }
            coef[v * 8 + u] = (s * c(v) * 0.5 / q[v * 8 + u]).round() * q[v * 8 + u];
        }
    }
    // Inverse.
    for v in 0..8 {
        for x in 0..8 {
            let mut s = 0.0;
            for u in 0..8 {
                s += c(u) * coef[v * 8 + u] * cos[x][u];
            }
            tmp[v * 8 + x] = s * 0.5;
        }
    }
    for x in 0..8 {
        for y in 0..8 {
            let mut s = 0.0;
            for v in 0..8 {
                s += c(v) * tmp[v * 8 + x] * cos[y][v];
            }
            b[y * 8 + x] = s * 0.5;
        }
    }
}

fn jpeg(img: &Image, quality: f32, factor: usize) -> Image {
    let (w, h) = (img.width, img.height);
    // Work on a copy averaged over factor × factor (bigger blocks).
    let (sw, sh) = (w.div_ceil(factor), h.div_ceil(factor));
    let (bw, bh) = (sw.div_ceil(8) * 8, sh.div_ceil(8) * 8);
    // Y, Cb, Cr together.
    let mut planes = vec![[0.0f32; 3]; bw * bh];
    par::each(&mut planes, |i, o| {
            let (x, y) = (i % bw, i / bw);
            let (mut acc, mut n) = ([0.0f32; 3], 0.0f32);
            for dy in 0..factor {
                for dx in 0..factor {
                    let xx = (x * factor + dx).min(w - 1);
                    let yy = (y * factor + dy).min(h - 1);
                    if let Some(p) = img.data.get(yy * w + xx) {
                        // Y Cb Cr (BT.601, as JPEG uses), straight colour on 0–255.
                        let a = p[3].max(1e-6);
                        let (r, g, b) = ((p[0] / a).clamp(0.0, 1.0) * 255.0, (p[1] / a).clamp(0.0, 1.0) * 255.0, (p[2] / a).clamp(0.0, 1.0) * 255.0);
                        acc[0] += 0.299 * r + 0.587 * g + 0.114 * b;
                        acc[1] += -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0;
                        acc[2] += 0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0;
                        n += 1.0;
                    }
                }
            }
            *o = acc.map(|v| v / n.max(1.0) - 128.0);
    });
    let mut cos = [[0.0f32; 8]; 8];
    for (x, row) in cos.iter_mut().enumerate() {
        for (u, v) in row.iter_mut().enumerate() {
            *v = ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    let (qy, qc) = (scaled_table(&QY, quality), scaled_table(&QC, quality));
    // One row of blocks per row of the split.
    par::rows(&mut planes, bw * 8, |_, band| {
        for strip in band.chunks_exact_mut(bw * 8) {
            for c in 0..3 {
                let q = if c == 0 { &qy } else { &qc };
                for bx in (0..bw).step_by(8) {
                    let mut b = [0.0f32; 64];
                    for k in 0..64 {
                        b[k] = strip[k / 8 * bw + bx + k % 8][c];
                    }
                    jpeg_block(&mut b, q, &cos);
                    for k in 0..64 {
                        strip[k / 8 * bw + bx + k % 8][c] = b[k];
                    }
                }
            }
        }
    });
    let mut out = Image::from_pixels(w, h, &img.data);
    par::each(&mut out.data, |i, o| {
        let p = planes[(i / w / factor) * bw + i % w / factor];
        let (yy, cb, cr) = (p[0] + 128.0, p[1], p[2]);
        let rgb = [yy + 1.402 * cr, yy - 0.344_136 * cb - 0.714_136 * cr, yy + 1.772 * cb];
        let a = o[3];
        for c in 0..3 {
            o[c] = (rgb[c] / 255.0).clamp(0.0, 1.0) * a;
        }
    });
    out
}

/// Digital Damage: a corrupted digital feed. The frame is cut into blocks of *Damage Size*
/// (twice as wide as tall); each change (*Damage Changes / s*) picks, by hashing, which blocks
/// are hit (more with *Amount*) and how: shifted sideways (*Block Shift*), pixelated
/// (*Pixelate*), replaced by coloured codec noise (*Block Noise*), inverted and darkened
/// (*Invert*) or smeared along a direction (*Flow*). Frozen frames need other frames: use
/// M_GlitchJitter's Time operator for those.
fn digital(frame: &mut Frame, p: &Params, amount: f32, s: f32, t: f64, seed: u32) {
    let (w, h) = (frame.width, frame.height);
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let bh = (fin(p.f("damageSize"), 24.0).clamp(2.0, 1000.0) as f32 * s).max(2.0);
    let bw = bh * 2.0;
    let rate = fin(p.f("damageRate"), 12.0).clamp(0.0, 120.0);
    let slot = if rate > 0.0 { (t * rate).floor() as i64 as u32 } else { 0 };
    let kinds: Vec<u32> = [("dShift", 0u32), ("dPixelate", 1), ("dNoise", 2), ("dInvert", 3), ("dFlow", 4)]
        .iter()
        .filter(|(id, _)| p.b(id))
        .map(|(_, k)| *k)
        .collect();
    if kinds.is_empty() {
        return;
    }
    let src = majestic_core::sample::Padded::of(w, h, frame.pixels, majestic_core::sample::Edge::Repeat);
    // Bands of blocks: rows of damage are more common than lone blocks.
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let (bx, by) = ((x / bw).floor() as i32 as u32, (y / bh).floor() as i32 as u32);
            let row_hit = rnd(by, slot, seed ^ 0xd16) < amount * 0.35;
            let hh = hash2(bx, by ^ slot.wrapping_mul(0x9e37), seed ^ 0xda3a);
            if !(row_hit && unit(hh) < 0.25 + 0.5 * amount) {
                continue;
            }
            let kind = kinds[(hash32(hh) % kinds.len() as u32) as usize];
            let (fx, fy) = (x - bx as f32 * bw, y - by as f32 * bh);
            *px = match kind {
                0 => src.at(x + (unit(hash32(hh ^ 1)) - 0.5) * bw * 3.0, y),
                1 => {
                    let cell = (bh / (2.0 + 4.0 * unit(hash32(hh ^ 2)))).max(1.0);
                    src.at(x - fx % cell + cell / 2.0, y - fy % cell + cell / 2.0)
                }
                2 => {
                    let n = hash2((x / 2.0) as u32, (y / 2.0) as u32, hh);
                    let base = src.at(x, y);
                    let c = [unit(n), unit(hash32(n)), unit(hash32(n ^ 9))];
                    let k = 0.7;
                    [base[0] * (1.0 - k) + c[0] * k, base[1] * (1.0 - k) + c[1] * k * 0.6, base[2] * (1.0 - k) + c[2] * k, 1.0]
                }
                3 => {
                    let q = src.at(x, y);
                    [(q[3] - q[0]) * 0.6, (q[3] - q[1]) * 0.6, (q[3] - q[2]) * 0.6, q[3]]
                }
                _ => {
                    // Flow: the block smeared from its left edge along a slight slope.
                    let slope = (unit(hash32(hh ^ 4)) - 0.5) * 0.6;
                    src.at(x - fx * 0.9, y - fx * slope)
                }
            };
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || amount <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let t = fin(time, 0.0);
    let fr = (t * 1000.0).round() as i64 as u32;
    let mode = p.e("mode").min(MODES.len() - 1);
    if mode == 4 {
        digital(frame, p, amount, s, t, seed);
        return Ok(());
    }
    let pct = |id: &str, fb: f64| (fin(p.f(id), fb).clamp(0.0, 100.0) / 100.0) as f32;
    let src = Image::from_pixels(w, h, frame.pixels);
    let mut out = if mode == 3 {
        let factor = [1, 2, 4][p.e("block").min(2)];
        jpeg(&src, fin(p.f("quality"), 15.0) as f32, factor)
    } else {
        Image::from_pixels(w, h, &src.data)
    };
    let spacing = (fin(p.f("spacing"), 3.0).max(1.0) as f32 * s).max(1.0);
    let lines = pct("lines", 30.0);
    let noise = pct("noise", 15.0);
    let mono = p.b("mono");

    if mode == 0 {
        // VHS: per row: jitter + tracking tears, colour bleed, noise.
        let bleed = fin(p.f("bleed"), 8.0).max(0.0) as f32 * s;
        let tracking = pct("tracking", 30.0);
        let n_bands = (tracking * 4.0).round() as u32;
        let bands: Vec<(f32, f32, f32)> = (0..n_bands)
            .map(|i| {
                let y = rnd(i, fr, seed) * h as f32;
                let hgt = (2.0 + rnd(i, fr ^ 0x11, seed) * 18.0) * s;
                let sh = (rnd(i, fr ^ 0x22, seed) - 0.5) * 80.0 * s;
                (y, hgt, sh)
            })
            .collect();
        let r = (bleed / 2.0).round() as isize;
        par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
            let Some(row) = src.data.get(y * w..y * w + w) else { continue };
            let mut shift = (rnd(y as u32, fr, seed ^ 0x77) - 0.5) * 1.5 * s;
            let mut in_band = false;
            for &(by, bh, bs) in &bands {
                if (y as f32) >= by && (y as f32) < by + bh {
                    shift += bs;
                    in_band = true;
                }
            }
            // Colour difference, box-blurred along the row, shifted right by half the bleed.
            // Running sums of the colour difference (edges repeated by clamping the window).
            let mut sum = vec![[0.0f64; 3]; w + 1];
            for (i, p) in row.iter().enumerate() {
                let l = luma(p);
                for c in 0..3 {
                    sum[i + 1][c] = sum[i][c] + f64::from(p[c] - l);
                }
            }
            let d_at = |i: isize, c: usize| -> f64 {
                // Sum of diff[0..i] with i clamped, plus the end pixels repeated past the ends.
                let n = w as isize;
                if i <= 0 {
                    f64::from(i as i32) * (sum[1][c] - sum[0][c])
                } else if i >= n {
                    sum[w][c] + f64::from((i - n) as i32) * (sum[w][c] - sum[w - 1][c])
                } else {
                    sum[i as usize][c]
                }
            };
            for x in 0..w {
                let base = shifted(row, x, shift);
                // Window [x − 2r, x] (centred r to the left: the smear trails to the right).
                let (a0, a1) = (x as isize - 2 * r, x as isize + 1);
                let n = (a1 - a0) as f64;
                let acc = [0, 1, 2].map(|c| ((d_at(a1, c) - d_at(a0, c)) / n) as f32);
                let l = luma(&base);
                let mut v = [l + acc[0], l + acc[1], l + acc[2]];
                let mut nz = (rnd(x as u32, (y as u32) ^ fr.rotate_left(16), seed) - 0.5) * noise * 0.4 * base[3];
                if in_band {
                    nz += (rnd(x as u32 / 2, y as u32 ^ fr, seed ^ 0x99) - 0.3) * 0.8 * base[3];
                }
                let dip = 1.0 - lines * 0.35 * line_dip(y, spacing);
                for c in v.iter_mut() {
                    *c = ((*c + nz) * dip).max(0.0);
                }
                if let Some(o) = line.get_mut(x) {
                    *o = [v[0], v[1], v[2], base[3]];
                }
            }
        });
    } else if mode == 1 {
        // TV: ghost, static, rolling bar, scan lines.
        let roll = fin(p.f("roll"), 0.3) as f32;
        let bar_y = ((t as f32 * roll).rem_euclid(1.0)) * h as f32;
        let bar_h = h as f32 / 6.0;
        let ghost = (4.0 * s).round() as usize;
        par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
            let d = ((y as f32 - bar_y).abs()).min(h as f32 - (y as f32 - bar_y).abs());
            let bar = 0.18 * (-(d / bar_h).powi(2)).exp();
            for x in 0..w {
                let Some(&o) = src.data.get(y * w + x) else { continue };
                let g = src.data.get(y * w + x.saturating_sub(ghost)).copied().unwrap_or(o);
                let nz = (rnd(x as u32, (y as u32) ^ fr.rotate_left(16), seed) - 0.5) * noise * o[3];
                let dip = 1.0 - lines * 0.4 * line_dip(y, spacing);
                let mut v = [0.0f32; 3];
                for c in 0..3 {
                    v[c] = ((o[c] * 0.85 + g[c] * 0.15 + nz + bar * o[3]) * dip).max(0.0);
                }
                if let Some(px) = line.get_mut(x) {
                    *px = [v[0], v[1], v[2], o[3]];
                }
            }
        });
    } else if mode == 2 {
        par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
            let dip = 1.0 - lines * line_dip(y, spacing);
            for o in line {
                if mono {
                    let l = luma(o);
                    *o = [l, l, l, o[3]];
                }
                for c in o.iter_mut().take(3) {
                    *c *= dip;
                }
            }
        });
    }
    if mono && mode != 2 {
        par::each(&mut out.data, |_, o| {
            let l = luma(o);
            *o = [l, l, l, o[3]];
        });
    }
    par::rows(frame.pixels, w, |y0, band| {
        for (px, q) in band.iter_mut().zip(&out.data[y0 * w..]) {
            for c in 0..4 {
                let v = px[c] + (q[c] - px[c]) * amount;
                px[c] = if v.is_finite() { v } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
