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
//! Extra controls, neutral by default: VHS line jitter, red/blue separation, softening,
//! sharpening, dropout streaks, sparkles and fast-forward noise bands; TV ghosts (strength,
//! spacing, number), sideways and vertical hold, bar brightness, colour interference stripes
//! and switching off; scan-line angle, roll, edge sharpness and colour fringing; JPEG high
//! frequencies and broken blocks; digital block shape and how often it breaks.
//!
//! Further neutral controls: per kind shares of the Digital damage, shift and flow amounts,
//! noise colour, invert darkening and noise on bright areas; noise size, tint and vignette;
//! black streaks and streak opacity; negative ghosts; scan-line colours, noise, brightness and
//! gamma; how much JPEG hits brightness and colour and how long broken blocks stay.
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

use majestic_core::fast::Fraction as _;
use majestic_core::finish::FILTER;
use majestic_core::color::LUMA_709;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, join, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["VHS", "TV", "Scan Lines", "JPEG", "Digital Damage"];

const OWN: &[ParamDef] = &[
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
    // VHS
    slider("jitter", "VHS: Line Jitter", 1.5, 0.0, 200.0, 0.0, 20.0, 1),
    slider("colorShift", "VHS: Red/Blue Shift", 0.0, -200.0, 200.0, -20.0, 20.0, 1),
    slider("soften", "VHS: Soften", 0.0, 0.0, 100.0, 0.0, 10.0, 1),
    slider("sharpen", "VHS: Sharpen %", 0.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("streaks", "VHS: Dropout Streaks %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("streakLength", "VHS: Streak Length", 80.0, 1.0, 2000.0, 4.0, 400.0, 0),
    slider("sparkles", "VHS: Sparkles %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("fastForward", "VHS: Fast Forward %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    // TV
    slider("ghost", "TV: Ghost %", 15.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("ghostSpacing", "TV: Ghost Spacing", 4.0, -1000.0, 1000.0, -60.0, 60.0, 1),
    slider("ghostCount", "TV: Ghosts", 1.0, 1.0, 10.0, 1.0, 10.0, 0),
    slider("hHold", "TV: Sideways Hold", 0.0, 0.0, 1000.0, 0.0, 60.0, 1),
    slider("vHold", "TV: Vertical Roll (screens/s)", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    slider("barBright", "TV: Bar Brightness %", 18.0, -100.0, 100.0, -60.0, 60.0, 0),
    slider("stripes", "TV: Color Stripes %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("turnOff", "TV: Switch Off %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Scan Lines
    slider("lineAngle", "Scan Lines: Angle", 0.0, -3600.0, 3600.0, -90.0, 90.0, 1),
    slider("lineRoll", "Scan Lines: Roll (lines/s)", 0.0, -200.0, 200.0, -10.0, 10.0, 2),
    slider("lineSharp", "Scan Lines: Sharpness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lineFringe", "Scan Lines: Color Fringe %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    // JPEG
    slider("jpegHigh", "JPEG: High Frequencies %", 100.0, 0.0, 800.0, 0.0, 300.0, 0),
    slider("jpegErrors", "JPEG: Broken Blocks %", 0.0, 0.0, 100.0, 0.0, 30.0, 1),
    // Digital Damage
    slider("damageWide", "Damage Block Width", 2.0, 0.1, 100.0, 0.5, 10.0, 2),
    slider("damageOften", "Damage How Often %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dShiftAmount", "Block Shift Amount %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("dShiftShare", "Block Shift Share %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dPixelateShare", "Pixelate Share %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dNoiseShare", "Block Noise Share %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dInvertShare", "Invert Share %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dFlowShare", "Flow Share %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("dChroma", "Block Noise Color %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dDarken", "Invert Darken %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("dBrights", "Bright Noise", false),
    slider("dBrightsFrom", "Bright Noise Threshold %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dFlowAmount", "Flow Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseSize", "Noise Size", 1.0, 1.0, 100.0, 1.0, 12.0, 0),
    slider("tint", "Tint (green - / magenta +) %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("vignette", "Vignette %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("blackStreaks", "VHS: Black Streaks %", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("streakOpacity", "VHS: Streak Opacity %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("ghostNegative", "TV: Negative Ghosts %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("lineColor", "Scan Lines: Line Color", [0.0, 0.0, 0.0, 1.0]),
    color("gapColor", "Scan Lines: Gap Color", [1.0, 1.0, 1.0, 1.0]),
    slider("lineNoise", "Scan Lines: Noise %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lineBright", "Scan Lines: Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("lineGamma", "Scan Lines: Gamma", 1.0, 0.1, 10.0, 0.3, 3.0, 2),
    slider("jpegLuma", "JPEG: Damage Brightness %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("jpegChroma", "JPEG: Damage Color %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("jpegHold", "JPEG: Errors Stay (seconds)", 0.0, 0.0, 10.0, 0.0, 1.0, 2),
    // Added in 1.24.
    slider("fishEye", "TV: Fish Eye %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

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

/// One N × N block (values 0–255 − 128) through DCT, quantisation and back, in place. A real
/// block is 8 × 8. The 4 × 4 or 2 × 2 pixels one has in a preview go through the coarse part of
/// the same table (as a JPEG decoded at half or quarter size does). `cos` is [`cosines`]`::<N>()`.
pub fn jpeg_block<const N: usize>(b: &mut [[f32; N]; N], q: &[f32; 64], cos: &[[f32; N]; N]) {
    let c = |k: usize| if k == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let norm = (2.0 / N as f32).sqrt();
    // A smaller block's coefficients are smaller by as much.
    let gain = 8.0 / N as f32;
    // Forward DCT, separable: rows then columns.
    let mut tmp = [[0.0f32; N]; N];
    for y in 0..N {
        for u in 0..N {
            let mut s = 0.0;
            for x in 0..N {
                s += b[y][x] * cos[x][u];
            }
            tmp[y][u] = s * c(u) * norm;
        }
    }
    let mut coef = [[0.0f32; N]; N];
    for u in 0..N {
        for v in 0..N {
            let mut s = 0.0;
            for y in 0..N {
                s += tmp[y][u] * cos[y][v];
            }
            let step = q[v * 8 + u] / gain;
            coef[v][u] = (s * c(v) * norm / step).round() * step;
        }
    }
    // Inverse.
    for v in 0..N {
        for x in 0..N {
            let mut s = 0.0;
            for u in 0..N {
                s += c(u) * coef[v][u] * cos[x][u];
            }
            tmp[v][x] = s * norm;
        }
    }
    for x in 0..N {
        for y in 0..N {
            let mut s = 0.0;
            for v in 0..N {
                s += c(v) * tmp[v][x] * cos[y][v];
            }
            b[y][x] = s * norm;
        }
    }
}

/// The DCT's waves: `cos[x][u]`.
pub fn cosines<const N: usize>() -> [[f32; N]; N] {
    std::array::from_fn(|x| std::array::from_fn(|u| ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / (2 * N) as f32).cos()))
}

/// *High Frequencies* and *Broken Blocks* of the JPEG look.
#[derive(Clone, Copy)]
struct Broken {
    /// How much of the damage the brightness and the colour planes take (1: all of it).
    affect: [f32; 2],
    high: f32,
    errors: f32,
    seed: u32,
}

/// The JPEG look with blocks of N × N, each pixel of them `factor` wide.
fn jpeg<const N: usize>(img: &Image, quality: f32, factor: usize, broken: Broken) -> Image {
    let (w, h) = (img.width, img.height);
    // Work on a copy averaged over factor × factor (bigger blocks).
    let (sw, sh) = (w.div_ceil(factor), h.div_ceil(factor));
    let (bw, bh) = (sw.next_multiple_of(N), sh.next_multiple_of(N));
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
    let cos = cosines::<N>();
    let (qy, qc) = (scaled_table(&QY, quality), scaled_table(&QC, quality));
    // One row of blocks per row of the split.
    // Scaling the fine detail up or down: the table divides and multiplies, so a coefficient's
    // result scales when only the multiplying side does.
    par::rows(&mut planes, bw * N, |row0, band| {
        for (n, strip) in band.chunks_exact_mut(bw * N).enumerate() {
            for c in 0..3 {
                let q = if c == 0 { &qy } else { &qc };
                for bx in (0..bw).step_by(N) {
                    let mut b: [[f32; N]; N] = std::array::from_fn(|y| std::array::from_fn(|x| strip[y * bw + bx + x][c]));
                    let before = b;
                    jpeg_block(&mut b, q, &cos);
                    // (In a preview's smaller blocks a pixel is such an average already.)
                    if broken.high != 1.0 && N == 8 {
                        // Sharpen or remove what the block holds above its 2 × 2 averages.
                        for (y, x) in (0..N * N / 4).map(|i| (i / (N / 2) * 2, i % (N / 2) * 2)) {
                            let m = (b[y][x] + b[y][x + 1] + b[y + 1][x] + b[y + 1][x + 1]) / 4.0;
                            for v in [(y, x), (y, x + 1), (y + 1, x), (y + 1, x + 1)] {
                                b[v.0][v.1] = m + (b[v.0][v.1] - m) * broken.high;
                            }
                        }
                    }
                    if broken.errors > 0.0 {
                        // A broken block: its data slips and its level (or colour) jumps.
                        let by = (row0 + n) as u32;
                        let h = hash2((bx / N) as u32, by, broken.seed);
                        if unit(h) < broken.errors {
                            // (Of the 64 numbers of a full block.)
                            let slip = (hash32(h) % 64) as usize * N / 8 * N / 8;
                            let jump = (unit(hash32(h ^ (c as u32 + 1))) - 0.5) * 200.0;
                            let old = b;
                            for k in 0..N * N {
                                let from = (k + slip) % (N * N);
                                b[k / N][k % N] = old[from / N][from % N] + jump;
                            }
                        }
                    }
                    let part = broken.affect[usize::from(c > 0)];
                    for (y, row) in b.iter().enumerate() {
                        for (x, v) in row.iter().enumerate() {
                            strip[y * bw + bx + x][c] = if part == 1.0 { *v } else { before[y][x] + (v - before[y][x]) * part };
                        }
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
    let bw = (bh * fin(p.f("damageWide"), 2.0).clamp(0.1, 100.0) as f32).max(1.0);
    let rate = fin(p.f("damageRate"), 12.0).clamp(0.0, 120.0);
    let slot = if rate > 0.0 { (t * rate).floor() as i64 as u32 } else { 0 };
    let num = |id: &str, fb: f64, hi: f64| (fin(p.f(id), fb).clamp(0.0, hi) / 100.0) as f32;
    // Each kind that is on, with the share of the hit blocks it takes (as a running total).
    let mut total = 0.0;
    let kinds: Vec<(u32, f32)> = [("dShift", "dShiftShare", 0u32), ("dPixelate", "dPixelateShare", 1), ("dNoise", "dNoiseShare", 2), ("dInvert", "dInvertShare", 3), ("dFlow", "dFlowShare", 4)]
        .iter()
        .filter(|(on, ..)| p.b(on))
        .map(|(_, share, k)| {
            total += num(share, 100.0, 400.0);
            (*k, total)
        })
        .collect();
    let even = kinds.iter().enumerate().all(|(i, k)| k.1 == (i + 1) as f32);
    let (shift, chroma, darken, flow) = (num("dShiftAmount", 100.0, 1000.0), num("dChroma", 100.0, 100.0), num("dDarken", 40.0, 100.0), num("dFlowAmount", 100.0, 400.0));
    let brights = p.b("dBrights").then(|| num("dBrightsFrom", 60.0, 100.0));
    let often = (fin(p.f("damageOften"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if ((kinds.is_empty() || total <= 0.0) && brights.is_none()) || (often < 1.0 && rnd(slot, 0x0f7e, seed) >= often) {
        return;
    }
    let src = majestic_core::sample::Padded::of(w, h, frame.pixels, majestic_core::sample::Edge::Repeat);
    // Bands of blocks: rows of damage are more common than lone blocks.
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let (bx, by) = ((x / bw).floor() as i32 as u32, (y / bh).floor() as i32 as u32);
            if let Some(from) = brights {
                // Sparkling noise where the picture is bright.
                if px[3] > 0.0 && luma(px) > from * px[3] {
                    let n = hash2((x / 2.0) as u32, (y / 2.0) as u32, slot ^ seed ^ 0xb216);
                    if unit(n) < amount * 0.3 {
                        *px = [unit(hash32(n)) * px[3], unit(hash32(n ^ 3)) * px[3], unit(hash32(n ^ 9)) * px[3], px[3]];
                    }
                }
            }
            let row_hit = rnd(by, slot, seed ^ 0xd16) < amount * 0.35;
            let hh = hash2(bx, by ^ slot.wrapping_mul(0x9e37), seed ^ 0xda3a);
            if !(row_hit && unit(hh) < 0.25 + 0.5 * amount) || kinds.is_empty() || total <= 0.0 {
                continue;
            }
            let kind = if even {
                kinds[(hash32(hh) % kinds.len() as u32) as usize].0
            } else {
                let pick = unit(hash32(hh)) * total;
                kinds.iter().find(|k| pick < k.1).unwrap_or(&kinds[kinds.len() - 1]).0
            };
            let (fx, fy) = (x - bx as f32 * bw, y - by as f32 * bh);
            *px = match kind {
                0 => src.at(x + (unit(hash32(hh ^ 1)) - 0.5) * bw * 3.0 * shift, y),
                1 => {
                    let cell = (bh / (2.0 + 4.0 * unit(hash32(hh ^ 2)))).max(1.0);
                    src.at(x - fx % cell + cell / 2.0, y - fy % cell + cell / 2.0)
                }
                2 => {
                    let n = hash2((x / 2.0) as u32, (y / 2.0) as u32, hh);
                    let base = src.at(x, y);
                    let c = [unit(n), unit(hash32(n)), unit(hash32(n ^ 9))];
                    let c = if chroma < 1.0 { c.map(|v| c[0] + (v - c[0]) * chroma) } else { c };
                    let k = 0.7;
                    [base[0] * (1.0 - k) + c[0] * k, base[1] * (1.0 - k) + c[1] * k * 0.6, base[2] * (1.0 - k) + c[2] * k, 1.0]
                }
                3 => {
                    let q = src.at(x, y);
                    let k = 1.0 - darken;
                    [(q[3] - q[0]) * k, (q[3] - q[1]) * k, (q[3] - q[2]) * k, q[3]]
                }
                _ => {
                    // Flow: the block smeared from its left edge along a slight slope.
                    let slope = (unit(hash32(hh ^ 4)) - 0.5) * 0.6;
                    src.at(x - fx * 0.9 * flow, y - fx * slope * flow)
                }
            };
        }
    });
}

/// What the VHS rows are drawn from.
struct Vhs<'a> {
    src: &'a Image,
    r: isize,
    jitter: f32,
    fringe: f32,
    soft: usize,
    sharp: f32,
    streaks: f32,
    streak_len: f32,
    sparkles: f32,
    forward: f32,
    black: f32,
    opacity: f32,
    grain: u32,
    tracking_bands: &'a [(f32, f32, f32)],
    noise: f32,
    lines: f32,
    spacing: f32,
    s: f32,
    t: f64,
    fr: u32,
    seed: u32,
}

/// The VHS picture into `out`, row by row. `EXTRA` is off when none of the added controls is
/// set, so that the plain look pays nothing for them.
fn vhs_rows<const EXTRA: bool>(v: &Vhs, out: &mut Image) {
    let &Vhs { src, r, jitter, fringe, soft, sharp, streaks, streak_len, sparkles, forward, black, opacity, grain, tracking_bands: bands, noise, lines, spacing, s, t, fr, seed } = v;
    let (w, h) = (out.width, out.height);
    par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
        let Some(row) = src.data.get(y * w..y * w + w) else { continue };
        // Softening: a box average along the row.
        let softened;
        let row: &[Px] = if EXTRA && soft > 0 {
            softened = box_row(row, soft);
            &softened
        } else {
            row
        };
        let mut shift = (rnd(y as u32, fr, seed ^ 0x77) - 0.5) * jitter;
        let mut in_band = false;
        for &(by, bh, bs) in bands {
            if (y as f32) >= by && (y as f32) < by + bh {
                shift += bs;
                in_band = true;
            }
        }
        // Fast forward: three wide noisy bands climbing the picture, their lines torn.
        let mut searching = 0.0;
        if EXTRA && forward > 0.0 {
            let u = (y as f32 / h as f32 * 3.0 + t as f32 * 2.3).fraction();
            searching = forward * (1.0 - (u - 0.5).abs() * 5.0).clamp(0.0, 1.0);
            shift += searching * (rnd(y as u32 / 3, fr, seed ^ 0xff) - 0.5) * 60.0 * s;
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
            let mut l = luma(&base);
            if EXTRA && sharp > 0.0 {
                let side = (luma(&shifted(row, x, shift + 2.0 * s)) + luma(&shifted(row, x, shift - 2.0 * s))) / 2.0;
                l += (l - side) * sharp;
            }
            let mut v = [l + acc[0], l + acc[1], l + acc[2]];
            if EXTRA && fringe != 0.0 {
                let (red, blue) = (shifted(row, x, shift + fringe), shifted(row, x, shift - fringe));
                v[0] += red[0] - base[0];
                v[2] += blue[2] - base[2];
            }
            let (nx, ny) = if EXTRA && grain > 1 { (x as u32 / grain, y as u32 / grain) } else { (x as u32, y as u32) };
            let mut nz = (rnd(nx, ny ^ fr.rotate_left(16), seed) - 0.5) * noise * 0.4 * base[3];
            if in_band {
                nz += (rnd(x as u32 / 2, y as u32 ^ fr, seed ^ 0x99) - 0.3) * 0.8 * base[3];
            }
            if EXTRA && searching > 0.0 {
                nz += (rnd(x as u32 / 4, y as u32 ^ fr, seed ^ 0xfe) - 0.5) * searching * 1.2 * base[3];
            }
            let dip = 1.0 - lines * 0.35 * line_dip(y, spacing);
            for c in v.iter_mut() {
                *c = ((*c + nz) * dip).max(0.0);
            }
            if let Some(o) = line.get_mut(x) {
                *o = [v[0], v[1], v[2], base[3]];
            }
        }
        // Dashes where the tape lost signal: long streaks here and there, and many tiny
        // sparkles, each fading out to the right.
        let ry = (y as f32 / (2.0 * s).max(1.0)) as u32;
        let mut dash = |salt: u32, chance: f32, length: f32, black: f32| {
            let hh = hash2(ry, fr, seed ^ salt);
            if unit(hh) >= chance {
                return;
            }
            let start = (unit(hash32(hh)) * w as f32) as usize;
            let len = (length * (0.3 + 0.7 * unit(hash32(hh ^ 1)))).max(1.0);
            let level = if unit(hash32(hh ^ 2)) < black { 0.0 } else { 1.0 };
            for (i, o) in line.iter_mut().skip(start).take(len as usize).enumerate() {
                let k = (0.9 * opacity * (1.0 - i as f32 / len)).min(1.0);
                for c in 0..3 {
                    o[c] += (level * o[3] - o[c]) * k;
                }
            }
        };
        if EXTRA && streaks > 0.0 {
            dash(0x57e, streaks * 0.12, streak_len, black);
        }
        if EXTRA && sparkles > 0.0 {
            for k in 0..3 {
                dash(0x5ba0 + k, sparkles * 0.25, 6.0 * s, 0.0);
            }
        }
    });
}

/// `row` with each pixel the average of those within `r` of it.
fn box_row(row: &[Px], r: usize) -> Vec<Px> {
    let n = row.len();
    let mut sum = vec![[0.0f64; 4]; n + 1];
    for (i, p) in row.iter().enumerate() {
        for c in 0..4 {
            sum[i + 1][c] = sum[i][c] + f64::from(p[c]);
        }
    }
    (0..n)
        .map(|x| {
            let (a, b) = (x.saturating_sub(r), x.saturating_add(r + 1).min(n));
            [0, 1, 2, 3].map(|c| ((sum[b][c] - sum[a][c]) / (b - a).max(1) as f64) as f32)
        })
        .collect()
}

/// A curved tube: the middle bulges (`k` > 0) or pinches (`k` < 0); the corners stay put.
fn fish_eye(img: &mut Image, k: f32) {
    let (w, h) = (img.width, img.height);
    let k = if k > 0.0 { k } else { k * 0.5 };
    let src = majestic_core::sample::Padded::of(w, h, &img.data, majestic_core::sample::Edge::Repeat);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    par::tiles(&mut img.data, w, |x, y, o| {
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let r2 = ((dx / cx) * (dx / cx) + (dy / cy) * (dy / cy)) / 2.0;
        let f = (1.0 + k * r2) / (1.0 + k);
        *o = src.at(cx + dx * f, cy + dy * f);
    });
}

/// A tube switching off, `k` of the way (0–1): the picture squeezes to a bright line, then to a
/// dot, then goes dark.
fn switch_off(img: &mut Image, k: f32) {
    let (w, h) = (img.width, img.height);
    let tall = (1.0 - k / 0.7).max(0.004);
    let wide = (1.0 - (k - 0.7).max(0.0) / 0.3).max(0.0);
    let glow = if k >= 1.0 { 0.0 } else { 1.0 + 3.0 * k };
    let src = img.data.clone();
    par::each(&mut img.data, |i, o| {
        let (x, y) = ((i % w) as f32 + 0.5 - w as f32 / 2.0, (i / w) as f32 + 0.5 - h as f32 / 2.0);
        let (sx, sy) = (x / wide.max(1e-4) + w as f32 / 2.0, y / tall + h as f32 / 2.0);
        let inside = sx >= 0.0 && sy >= 0.0 && sx < w as f32 && sy < h as f32;
        let p = if inside { src.get(sy as usize * w + sx as usize).copied() } else { None };
        // A line thinner than a pixel still shows on the middle row.
        let p = p.or_else(|| (y.abs() < 1.0 && x.abs() <= wide * w as f32 / 2.0).then(|| src[(h / 2) * w + i % w]));
        *o = match p {
            Some(p) => [p[0] * glow, p[1] * glow, p[2] * glow, o[3]],
            None => [0.0, 0.0, 0.0, o[3]],
        };
    });
}

/// Scan Lines' own line and gap colours, noise, brightness and gamma (nothing at defaults).
fn scan_colors(img: &mut Image, p: &Params, fr: u32, seed: u32) {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let rgb = |id: &str, fb: f32| {
        let c = p.color(id);
        [c[0], c[1], c[2]].map(|v| if v.is_finite() { v.clamp(0.0, 4.0) } else { fb })
    };
    let (dark, light) = (rgb("lineColor", 0.0), rgb("gapColor", 1.0));
    let noise = (fin(p.f("lineNoise"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let bright = (fin(p.f("lineBright"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let power = 1.0 / fin(p.f("lineGamma"), 1.0).clamp(0.1, 10.0) as f32;
    if dark == [0.0; 3] && light == [1.0; 3] && noise == 0.0 && bright == 1.0 && power == 1.0 {
        return;
    }
    let w = img.width;
    par::each(&mut img.data, |i, o| {
        let n = if noise > 0.0 { (rnd((i % w) as u32, (i / w) as u32 ^ fr.rotate_left(16), seed ^ 0x5ca) - 0.5) * noise } else { 0.0 };
        let a = o[3];
        if a <= 1e-6 {
            return;
        }
        for c in 0..3 {
            let mut v = (o[c] / a).max(0.0);
            if power != 1.0 {
                v = v.powf(power);
            }
            // Black is taken to the line colour, white to the gap colour.
            o[c] = ((dark[c] + (light[c] - dark[c]) * v) * bright + n).max(0.0) * a;
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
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
        let held = fin(p.f("jpegHold"), 0.0).clamp(0.0, 10.0);
        let clock = if held > 0.0 { (t / held).floor() as i64 as u32 } else { fr };
        let broken = Broken {
            affect: ["jpegLuma", "jpegChroma"].map(|id| (fin(p.f(id), 100.0).clamp(0.0, 300.0) / 100.0) as f32),
            high: (fin(p.f("jpegHigh"), 100.0).clamp(0.0, 800.0) / 100.0) as f32,
            errors: pct("jpegErrors", 0.0),
            seed: seed ^ clock ^ 0x1be6,
        };
        // Blocks of 8 full-size pixels, also in a half or quarter size preview.
        let small = if s <= 0.3 { 4 } else if s <= 0.7 { 2 } else { 1 };
        let quality = fin(p.f("quality"), 15.0) as f32;
        if factor % small == 0 {
            jpeg::<8>(&src, quality, factor / small, broken)
        } else if factor * 2 % small == 0 {
            jpeg::<4>(&src, quality, factor * 2 / small, broken)
        } else {
            jpeg::<2>(&src, quality, factor, broken)
        }
    } else {
        Image::from_pixels(w, h, &src.data)
    };
    let spacing = (fin(p.f("spacing"), 3.0).max(1.0) as f32 * s).max(1.0);
    let lines = pct("lines", 30.0);
    let noise = pct("noise", 15.0);
    let mono = p.b("mono");
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;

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
        let jitter = num("jitter", 1.5, 0.0, 200.0) * s;
        let fringe = num("colorShift", 0.0, -200.0, 200.0) * s;
        let soft = (num("soften", 0.0, 0.0, 100.0) * s).round() as usize;
        let sharp = num("sharpen", 0.0, 0.0, 500.0) / 100.0;
        let streaks = pct("streaks", 0.0);
        let streak_len = num("streakLength", 80.0, 1.0, 2000.0) * s;
        let sparkles = pct("sparkles", 0.0);
        let forward = pct("fastForward", 0.0);
        let black = pct("blackStreaks", 25.0);
        let opacity = num("streakOpacity", 100.0, 0.0, 400.0) / 100.0;
        let grain = (num("noiseSize", 1.0, 1.0, 100.0) * s).round().max(1.0) as u32;
        let vhs = Vhs { src: &src, r, jitter, fringe, soft, sharp, streaks, streak_len, sparkles, forward, black, opacity, grain, tracking_bands: &bands, noise, lines, spacing, s, t, fr, seed };
        if fringe != 0.0 || soft > 0 || sharp > 0.0 || streaks > 0.0 || sparkles > 0.0 || forward > 0.0 || grain > 1 {
            vhs_rows::<true>(&vhs, &mut out);
        } else {
            vhs_rows::<false>(&vhs, &mut out);
        }
    } else if mode == 1 {
        // TV: ghost, static, rolling bar, scan lines.
        let roll = fin(p.f("roll"), 0.3) as f32;
        let bar_y = ((t as f32 * roll).fraction()) * h as f32;
        let bar_h = h as f32 / 6.0;
        let ghost = (num("ghostSpacing", 4.0, -1000.0, 1000.0) * s).round() as isize;
        let ghost_k = pct("ghost", 15.0);
        // Each further ghost is half as strong.
        let n_ghost = num("ghostCount", 1.0, 1.0, 10.0).round() as isize;
        let weights: Vec<f32> = (0..n_ghost).map(|k| ghost_k * 0.5f32.powi(k as i32)).collect();
        let own = (1.0 - weights.iter().sum::<f32>()).max(0.0);
        let h_hold = num("hHold", 0.0, 0.0, 1000.0) * s;
        let v_hold = fin(p.f("vHold"), 0.0).clamp(-20.0, 20.0);
        let bright = num("barBright", 18.0, -100.0, 100.0) / 100.0;
        let stripes = pct("stripes", 0.0);
        let negative = pct("ghostNegative", 0.0);
        let grain = (num("noiseSize", 1.0, 1.0, 100.0) * s).round().max(1.0) as u32;
        // Vertical hold: the picture and a black blanking gap roll past.
        let gap = if v_hold != 0.0 { (h / 10).max(1) } else { 0 };
        let rolled = ((t * v_hold).fraction() * (h + gap) as f64) as usize;
        par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
            let d = ((y as f32 - bar_y).abs()).min(h as f32 - (y as f32 - bar_y).abs());
            let bar = bright * (-(d / bar_h).powi(2)).exp();
            let dip = 1.0 - lines * 0.4 * line_dip(y, spacing);
            if n_ghost == 1 && h_hold == 0.0 && gap == 0 && stripes == 0.0 && negative == 0.0 && grain == 1 {
                // The plain set: one ghost and nothing moving the lines.
                let Some(row) = src.data.get(y * w..y * w + w) else { continue };
                for (x, (px, &o)) in line.iter_mut().zip(row).enumerate() {
                    let g = row.get((x as isize - ghost).max(0) as usize).copied().unwrap_or(o);
                    let nz = (rnd(x as u32, (y as u32) ^ fr.rotate_left(16), seed) - 0.5) * noise * o[3];
                    let mut v = [0.0f32; 3];
                    for c in 0..3 {
                        v[c] = ((o[c] * own + g[c] * ghost_k + nz + bar * o[3]) * dip).max(0.0);
                    }
                    *px = [v[0], v[1], v[2], o[3]];
                }
                continue;
            }
            let sy = if gap > 0 { (y + rolled) % (h + gap) } else { y };
            let wob = if h_hold > 0.0 {
                let wave = (y as f32 / h as f32 * 9.0 + t as f32 * 7.0).sin();
                (h_hold * (wave * wave * wave + (rnd(y as u32 / 3, fr, seed ^ 0x401d) - 0.5) * 0.5)).round() as isize
            } else {
                0
            };
            for x in 0..w {
                let at = |dx: isize| (x as isize - wob - dx).clamp(0, w as isize - 1) as usize;
                let o = if sy < h {
                    src.data.get(sy * w + at(0)).copied()
                } else {
                    src.data.get(y * w + x).map(|p| [0.0, 0.0, 0.0, p[3]])
                };
                let Some(o) = o else { continue };
                let mut g = [0.0f32; 3];
                if sy < h {
                    for (k, weight) in weights.iter().enumerate() {
                        if let Some(q) = src.data.get(sy * w + at(ghost * (k as isize + 1))) {
                            for c in 0..3 {
                                g[c] += q[c] * weight * (1.0 - 2.0 * negative);
                            }
                        }
                    }
                }
                let nz = (rnd(x as u32 / grain, (y as u32 / grain) ^ fr.rotate_left(16), seed) - 0.5) * noise * o[3];
                let mut v = [0.0f32; 3];
                for c in 0..3 {
                    let mut extra = bar;
                    if stripes > 0.0 {
                        let ph = (x as f32 * 0.35 + y as f32 * 0.9) / (4.0 * s) + t as f32 * 23.0;
                        extra += stripes * 0.3 * (ph + c as f32 * std::f32::consts::TAU / 3.0).sin();
                    }
                    v[c] = ((o[c] * own + g[c] + nz + extra * o[3]) * dip).max(0.0);
                }
                if let Some(px) = line.get_mut(x) {
                    *px = [v[0], v[1], v[2], o[3]];
                }
            }
        });
        let bend = num("fishEye", 0.0, -100.0, 100.0) / 100.0;
        if bend != 0.0 {
            fish_eye(&mut out, bend);
        }
        let off = pct("turnOff", 0.0);
        if off > 0.0 {
            switch_off(&mut out, off);
        }
    } else if mode == 2 {
        let (sn, cs) = num("lineAngle", 0.0, -3600.0, 3600.0).to_radians().sin_cos();
        let roll = (t * fin(p.f("lineRoll"), 0.0).clamp(-200.0, 200.0)).fraction() as f32;
        let sharp = 1.0 + 9.0 * pct("lineSharp", 0.0);
        let fringe = pct("lineFringe", 0.0) / 3.0;
        let dip_at = |u: f32| {
            let d = 0.5 + 0.5 * ((u / spacing - roll).fraction() * std::f32::consts::TAU).cos();
            1.0 - lines * ((d - 0.5) * sharp + 0.5).clamp(0.0, 1.0)
        };
        par::rows(&mut out.data, w, |y0, band| for (y, line) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
            // Level lines cost one value per row.
            let flat = (sn == 0.0 && fringe == 0.0).then(|| dip_at((y as f32 + 0.5) * cs));
            for (x, o) in line.iter_mut().enumerate() {
                if mono {
                    let l = luma(o);
                    *o = [l, l, l, o[3]];
                }
                match flat {
                    Some(d) => {
                        for c in o.iter_mut().take(3) {
                            *c *= d;
                        }
                    }
                    None => {
                        let u = (y as f32 + 0.5) * cs + (x as f32 + 0.5) * sn;
                        for (c, v) in o.iter_mut().take(3).enumerate() {
                            *v *= dip_at(u + (c as f32 - 1.0) * fringe * spacing);
                        }
                    }
                }
            }
        });
    }
    if mode == 2 {
        scan_colors(&mut out, p, fr, seed);
    }
    let tint = num("tint", 0.0, -100.0, 100.0) / 100.0;
    let vignette = pct("vignette", 0.0);
    if tint != 0.0 || vignette > 0.0 {
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let gains = [1.0 + 0.15 * tint, 1.0 - 0.15 * tint, 1.0 + 0.15 * tint];
        par::each(&mut out.data, |i, o| {
            let (dx, dy) = (((i % w) as f32 + 0.5 - cx) / cx, ((i / w) as f32 + 0.5 - cy) / cy);
            let d = (dx * dx + dy * dy) / 2.0;
            let k = 1.0 - vignette * d * d;
            for c in 0..3 {
                o[c] *= gains[c] * k;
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
