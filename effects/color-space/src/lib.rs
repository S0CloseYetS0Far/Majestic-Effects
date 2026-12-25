//! # M_ColorSpace
//!
//! Converts the picture from one colour space to another, the job an OCIO colour transform
//! does: camera log footage to a working space, a linear working space to a display, and so on.
//!
//! Each space is its RGB primaries and white point (CIE xy) and its transfer curve. A
//! conversion decodes the *From* curve to linear light, goes to CIE XYZ with the *From*
//! primaries (the standard primaries-to-XYZ construction), adapts the white point with the
//! Bradford transform when the whites differ (ACES uses about D60, the rest D65), goes to the
//! *To* primaries, and encodes the *To* curve. The three matrices are multiplied into one per
//! render.
//!
//! The spaces (published primaries and curves): sRGB; Linear sRGB / Rec.709; Rec.709 (BT.1886,
//! gamma 2.4); Rec.2020 (gamma 2.4); Rec.2020 Linear; Display P3 (sRGB curve); P3-D65 Linear;
//! ACEScg (AP1, linear); ACES2065-1 (AP0, linear); ARRI LogC3 (EI 800) / ARRI Wide Gamut 3;
//! Sony S-Log3 / S-Gamut3.Cine; Panasonic V-Log / V-Gamut; RED Log3G10 / REDWideGamutRGB;
//! Cineon log (printing density, Rec.709 primaries).
//!
//! *Switch From And To* runs the conversion the other way round.
//! *Exposure* (stops) is applied in linear light between the two. *Clamp* keeps the result in
//! 0–1 (for 8-bit display); off, values outside it pass through (32-bit projects). *Mix*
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

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const SPACES: &[&str] = &[
    "sRGB",
    "Linear sRGB / Rec.709",
    "Rec.709 (Gamma 2.4)",
    "Rec.2020 (Gamma 2.4)",
    "Rec.2020 Linear",
    "Display P3",
    "P3-D65 Linear",
    "ACEScg",
    "ACES2065-1",
    "ARRI LogC3 / AWG3",
    "Sony S-Log3 / S-Gamut3.Cine",
    "Panasonic V-Log / V-Gamut",
    "RED Log3G10 / RWG",
    "Cineon Log (Rec.709)",
];

pub const PARAMS: &[ParamDef] = &[
    popup("from", "From", SPACES, 0),
    popup("to", "To", SPACES, 1),
    slider("exposure", "Exposure (stops)", 0.0, -20.0, 20.0, -5.0, 5.0, 2),
    checkbox("clamp", "Clamp", false),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    checkbox("swap", "Switch From And To", false),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.colorspace",
    name: "M_ColorSpace",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Colour space conversion (like an OCIO transform): sRGB, Rec.709, Rec.2020, P3, ACEScg, ACES2065-1, LogC3, S-Log3, V-Log, Log3G10, Cineon.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

type Xy = [f64; 2];
const D65: Xy = [0.3127, 0.3290];
const ACES_W: Xy = [0.32168, 0.33767];
const REC709: [Xy; 3] = [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]];
const REC2020: [Xy; 3] = [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]];
const P3: [Xy; 3] = [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060]];
const AP1: [Xy; 3] = [[0.713, 0.293], [0.165, 0.830], [0.128, 0.044]];
const AP0: [Xy; 3] = [[0.7347, 0.2653], [0.0, 1.0], [0.0001, -0.0770]];
const AWG3: [Xy; 3] = [[0.6840, 0.3130], [0.2210, 0.8480], [0.0861, -0.1020]];
const SGAMUT3_CINE: [Xy; 3] = [[0.766, 0.275], [0.225, 0.800], [0.089, -0.087]];
const VGAMUT: [Xy; 3] = [[0.730, 0.280], [0.165, 0.840], [0.100, -0.030]];
const RWG: [Xy; 3] = [[0.780_308, 0.304_253], [0.121_595, 1.493_994], [0.095_612, -0.084_589]];

/// A transfer curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Srgb,
    Gamma24,
    LogC3,
    SLog3,
    VLog,
    Log3G10,
    Cineon,
}

/// Space `i`: primaries, white, curve.
pub fn space(i: usize) -> ([Xy; 3], Xy, Curve) {
    match i {
        1 => (REC709, D65, Curve::Linear),
        2 => (REC709, D65, Curve::Gamma24),
        3 => (REC2020, D65, Curve::Gamma24),
        4 => (REC2020, D65, Curve::Linear),
        5 => (P3, D65, Curve::Srgb),
        6 => (P3, D65, Curve::Linear),
        7 => (AP1, ACES_W, Curve::Linear),
        8 => (AP0, ACES_W, Curve::Linear),
        9 => (AWG3, D65, Curve::LogC3),
        10 => (SGAMUT3_CINE, D65, Curve::SLog3),
        11 => (VGAMUT, D65, Curve::VLog),
        12 => (RWG, D65, Curve::Log3G10),
        13 => (REC709, D65, Curve::Cineon),
        _ => (REC709, D65, Curve::Srgb),
    }
}

// LogC3 at EI 800.
const LC_CUT: f64 = 0.010_591;
const LC: [f64; 6] = [5.555_556, 0.052_272, 0.247_190, 0.385_537, 5.367_655, 0.092_809];
// Cineon: 95 black, 685 white, 0.002 density per code value, 0.6 gamma.
fn cineon_black() -> f64 {
    10f64.powf((95.0 - 685.0) * 0.002 / 0.6)
}

impl Curve {
    /// Encoded value → linear light.
    pub fn decode(self, v: f64) -> f64 {
        match self {
            Curve::Linear => v,
            Curve::Srgb => {
                let a = v.abs();
                let l = if a <= 0.040_45 { a / 12.92 } else { ((a + 0.055) / 1.055).powf(2.4) };
                l.copysign(v)
            }
            Curve::Gamma24 => v.abs().powf(2.4).copysign(v),
            Curve::LogC3 => {
                let [a, b, c, d, e, f] = LC;
                if v > e * LC_CUT + f { (10f64.powf((v - d) / c) - b) / a } else { (v - f) / e }
            }
            Curve::SLog3 => {
                if v >= 171.210_294_692_9 / 1023.0 {
                    10f64.powf((v * 1023.0 - 420.0) / 261.5) * (0.18 + 0.01) - 0.01
                } else {
                    (v * 1023.0 - 95.0) * 0.011_25 / (171.210_294_692_9 - 95.0)
                }
            }
            Curve::VLog => {
                if v < 0.181 { (v - 0.125) / 5.6 } else { 10f64.powf((v - 0.598_206) / 0.241_514) - 0.008_73 }
            }
            Curve::Log3G10 => {
                if v < 0.0 { v / 15.1927 - 0.01 } else { (10f64.powf(v / 0.224_282) - 1.0) / 155.975_327 - 0.01 }
            }
            Curve::Cineon => {
                let b = cineon_black();
                (10f64.powf((v * 1023.0 - 685.0) * 0.002 / 0.6) - b) / (1.0 - b)
            }
        }
    }

    /// Linear light → encoded value.
    pub fn encode(self, l: f64) -> f64 {
        match self {
            Curve::Linear => l,
            Curve::Srgb => {
                let a = l.abs();
                let v = if a <= 0.003_130_8 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
                v.copysign(l)
            }
            Curve::Gamma24 => l.abs().powf(1.0 / 2.4).copysign(l),
            Curve::LogC3 => {
                let [a, b, c, d, e, f] = LC;
                if l > LC_CUT { c * (a * l + b).log10() + d } else { e * l + f }
            }
            Curve::SLog3 => {
                if l >= 0.011_25 {
                    (420.0 + ((l + 0.01) / (0.18 + 0.01)).log10() * 261.5) / 1023.0
                } else {
                    (l * (171.210_294_692_9 - 95.0) / 0.011_25 + 95.0) / 1023.0
                }
            }
            Curve::VLog => {
                if l < 0.01 { 5.6 * l + 0.125 } else { 0.241_514 * (l + 0.008_73).log10() + 0.598_206 }
            }
            Curve::Log3G10 => {
                let x = l + 0.01;
                if x < 0.0 { x * 15.1927 } else { 0.224_282 * (x * 155.975_327 + 1.0).log10() }
            }
            Curve::Cineon => {
                let b = cineon_black();
                let x = (l * (1.0 - b) + b).max(1e-10);
                (685.0 + x.log10() * 0.6 / 0.002) / 1023.0
            }
        }
    }
}

/// A curve sampled once per render (the curves are `powf` / `log10`: slow per pixel). Values
/// past 0–1 are computed exactly.
struct Table {
    curve: Curve,
    encode: bool,
    t: Vec<f32>,
}

impl Table {
    const N: usize = 4096;

    /// The table of `curve` one way or the other; empty (always exact) when `size` pixels are
    /// too few to pay for it.
    fn new(curve: Curve, encode: bool, size: usize) -> Table {
        let n = if size > Self::N && curve != Curve::Linear { Self::N + 1 } else { 0 };
        // Encoding is steep near black, so its table is spaced by the square root.
        let t = (0..n)
            .map(|i| {
                let x = i as f64 / Self::N as f64;
                (if encode { curve.encode(x * x) } else { curve.decode(x) }) as f32
            })
            .collect();
        Table { curve, encode, t }
    }

    #[inline]
    fn at(&self, v: f32) -> f32 {
        if (0.0..=1.0).contains(&v) && !self.t.is_empty() {
            let x = if self.encode { v.sqrt() } else { v } * Self::N as f32;
            let i = (x as usize).min(Self::N - 1);
            let (a, b) = (self.t[i], self.t[i + 1]);
            return a + (b - a) * (x - i as f32);
        }
        if self.curve == Curve::Linear {
            v
        } else if self.encode {
            self.curve.encode(f64::from(v)) as f32
        } else {
            self.curve.decode(f64::from(v)) as f32
        }
    }
}

type M3 = [[f64; 3]; 3];

fn mul(a: &M3, b: &M3) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

fn apply(m: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// The inverse of `m` (adjugate over determinant).
pub fn invert(m: &M3) -> M3 {
    let c = |r: usize, k: usize| {
        let (r1, r2, k1, k2) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[r1][k1] * m[r2][k2] - m[r1][k2] * m[r2][k1]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    let d = if det.abs() > 1e-15 { 1.0 / det } else { 0.0 };
    [[c(0, 0) * d, c(1, 0) * d, c(2, 0) * d], [c(0, 1) * d, c(1, 1) * d, c(2, 1) * d], [c(0, 2) * d, c(1, 2) * d, c(2, 2) * d]]
}

fn xyz(c: Xy) -> [f64; 3] {
    [c[0] / c[1], 1.0, (1.0 - c[0] - c[1]) / c[1]]
}

/// RGB → XYZ for primaries `p` and white `w` (Y of white = 1).
pub fn rgb_to_xyz(p: &[Xy; 3], w: Xy) -> M3 {
    let (r, g, b) = (xyz(p[0]), xyz(p[1]), xyz(p[2]));
    let m: M3 = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
    let s = apply(&invert(&m), xyz(w));
    [[m[0][0] * s[0], m[0][1] * s[1], m[0][2] * s[2]], [m[1][0] * s[0], m[1][1] * s[1], m[1][2] * s[2]], [m[2][0] * s[0], m[2][1] * s[1], m[2][2] * s[2]]]
}

/// Bradford chromatic adaptation from white `a` to white `b` (XYZ → XYZ).
pub fn bradford(a: Xy, b: Xy) -> M3 {
    const BR: M3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
    let (sa, sb) = (apply(&BR, xyz(a)), apply(&BR, xyz(b)));
    let d: M3 = [[sb[0] / sa[0], 0.0, 0.0], [0.0, sb[1] / sa[1], 0.0], [0.0, 0.0, sb[2] / sa[2]]];
    mul(&invert(&BR), &mul(&d, &BR))
}

/// The linear-RGB matrix from space `from` to space `to`.
pub fn conversion(from: usize, to: usize) -> M3 {
    let (pa, wa, _) = space(from);
    let (pb, wb, _) = space(to);
    let mut m = rgb_to_xyz(&pa, wa);
    if wa != wb {
        m = mul(&bradford(wa, wb), &m);
    }
    mul(&invert(&rgb_to_xyz(&pb, wb)), &m)
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    if frame.width.saturating_mul(frame.height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let mix = (fin(p.f("mix"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let (mut from, mut to) = (p.e("from").min(SPACES.len() - 1), p.e("to").min(SPACES.len() - 1));
    if p.b("swap") {
        std::mem::swap(&mut from, &mut to);
    }
    let gain = fin(p.f("exposure"), 0.0).clamp(-20.0, 20.0).exp2();
    let clamp = p.b("clamp");
    if mix <= 0.0 || (from == to && gain == 1.0 && !clamp) {
        return Ok(());
    }
    let m = conversion(from, to).map(|r| r.map(|v| v as f32));
    let size = frame.pixels.len();
    let (ca, cb) = (Table::new(space(from).2, false, size), Table::new(space(to).2, true, size));
    let gain = gain as f32;
    majestic_core::par::rows(frame.pixels, frame.width, |_, band| {
        for px in band.iter_mut() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let c = [px[0] / a, px[1] / a, px[2] / a];
            let d = c.map(|v| ca.at(v) * gain);
            for k in 0..3 {
                let mut v = cb.at(m[k][0] * d[0] + m[k][1] * d[1] + m[k][2] * d[2]);
                if clamp {
                    v = v.clamp(0.0, 1.0);
                }
                let o = c[k] + (v - c[k]) * mix;
                px[k] = if o.is_finite() { o * a } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::params::{flat_len, manifest_json, validate, with};

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_ColorSpace");
        assert_eq!(flat_len(PARAMS), 6);
    }

    #[test]
    fn curves_round_trip_and_hit_published_values() {
        for c in [Curve::Srgb, Curve::Gamma24, Curve::LogC3, Curve::SLog3, Curve::VLog, Curve::Log3G10, Curve::Cineon] {
            for l in [0.0, 0.005, 0.18, 1.0, 4.0] {
                let back = c.decode(c.encode(l));
                assert!((back - l).abs() < 1e-6 * (1.0 + l), "{c:?} {l} -> {back}");
            }
        }
        // 18 % grey in the published curves.
        assert!((Curve::LogC3.encode(0.18) - 0.391).abs() < 0.002, "LogC3 {}", Curve::LogC3.encode(0.18));
        assert!((Curve::SLog3.encode(0.18) * 1023.0 - 420.0).abs() < 0.5);
        assert!((Curve::VLog.encode(0.18) - 0.423).abs() < 0.002, "V-Log {}", Curve::VLog.encode(0.18));
        assert!((Curve::Log3G10.encode(0.18) - 0.3333).abs() < 0.002, "Log3G10 {}", Curve::Log3G10.encode(0.18));
        assert!((Curve::Cineon.encode(1.0) * 1023.0 - 685.0).abs() < 1e-6);
    }

    #[test]
    fn matrices_match_the_published_ones() {
        // sRGB → XYZ (IEC 61966-2-1), first row 0.4124 0.3576 0.1805.
        let m = rgb_to_xyz(&REC709, D65);
        assert!((m[0][0] - 0.4124).abs() < 1e-3 && (m[0][1] - 0.3576).abs() < 1e-3 && (m[0][2] - 0.1805).abs() < 1e-3);
        // Linear sRGB → ACEScg (with Bradford), first row about 0.6131 0.3395 0.0474.
        let c = conversion(1, 7);
        assert!((c[0][0] - 0.6131).abs() < 0.003 && (c[0][1] - 0.3395).abs() < 0.003 && (c[0][2] - 0.0474).abs() < 0.003, "{c:?}");
        // White stays white.
        let wv = apply(&c, [1.0, 1.0, 1.0]);
        assert!(wv.iter().all(|v| (v - 1.0).abs() < 1e-3), "{wv:?}");
    }

    #[test]
    fn swap_runs_the_conversion_backwards() {
        let run = |set: &[(&str, &[f64])]| {
            let flat = with(PARAMS, [1.0, 1.0], set);
            let mut v = vec![[0.6, 0.3, 0.2, 1.0]];
            render(&mut Frame { width: 1, height: 1, pixels: &mut v, scale: 1.0 }, &Params::new(PARAMS, &flat), 0.0).unwrap();
            v[0]
        };
        assert_eq!(run(&[("from", &[0.0]), ("to", &[9.0]), ("swap", &[1.0])]), run(&[("from", &[9.0]), ("to", &[0.0])]));
    }

    #[test]
    fn the_tables_match_the_exact_curves() {
        for c in [Curve::Srgb, Curve::Gamma24, Curve::LogC3, Curve::SLog3, Curve::VLog, Curve::Log3G10, Curve::Cineon] {
            let (dec, enc) = (Table::new(c, false, 1 << 20), Table::new(c, true, 1 << 20));
            for i in 0..=997 {
                let v = i as f32 / 997.0;
                let exact = c.decode(f64::from(v)) as f32;
                assert!((dec.at(v) - exact).abs() < 2e-5 * (1.0 + exact.abs()), "{c:?} decode {v}");
                let l = v * v * 0.999;
                assert!((enc.at(l) - c.encode(f64::from(l)) as f32).abs() < 2e-4, "{c:?} encode {l}");
            }
        }
    }

    #[test]
    fn renders_and_round_trips_a_pixel() {
        let run = |from: f64, to: f64, px: [f32; 4]| {
            let flat = with(PARAMS, [1.0, 1.0], &[("from", &[from]), ("to", &[to])]);
            let mut v = vec![px];
            let mut frame = Frame { width: 1, height: 1, pixels: &mut v, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
            v[0]
        };
        let src = [0.6, 0.3, 0.2, 1.0];
        let log = run(0.0, 9.0, src);
        let back = run(9.0, 0.0, log);
        for k in 0..3 {
            assert!((back[k] - src[k]).abs() < 1e-4, "{back:?}");
        }
    }
}
