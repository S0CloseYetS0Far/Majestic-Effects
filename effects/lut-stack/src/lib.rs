//! # M_LutStack
//!
//! Up to three `.cube` LUTs applied in a row, each at its own *Strength* (0 % skips it, 100 %
//! is the LUT's full look, in between a blend). A path left empty is skipped. The colours are
//! converted from the *Footage* space into the space the LUTs expect (*LUT Input*), through the
//! LUTs, and back. Spaces are transfer curves only (no change of primaries): sRGB, linear,
//! gamma 2.4 (Rec.709 / BT.1886), gamma 2.2, S-Log3, LogC3, the Rec.709 / 2020 camera curve,
//! S-Log1 and S-Log2. *Clamp* keeps the input inside the LUT's
//! range. Native helper only: it reads files. The LUT reader and its cache are M_Looks'.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider, text};
use majestic_core::{Error, Frame, MAX_PIXELS, par};
use majestic_looks::cm::{decode, encode};
use majestic_looks::cube;

const SPACES: &[&str] = &["Display (sRGB)", "Linear", "Rec.709 (Gamma 2.4)", "Gamma 2.2", "S-Log3", "ARRI LogC3", "Rec.709 / 2020 (Camera)", "S-Log1", "S-Log2"];

/// A value of space `i` as linear light, and back (published curves).
fn to_linear(i: usize, v: f32) -> f32 {
    match i {
        0 => decode(v),
        2 => v.abs().powf(2.4).copysign(v),
        3 => v.abs().powf(2.2).copysign(v),
        4 => {
            if v >= 171.210_3 / 1023.0 {
                10f32.powf((v * 1023.0 - 420.0) / 261.5) * 0.19 - 0.01
            } else {
                (v * 1023.0 - 95.0) * 0.011_25 / (171.210_3 - 95.0)
            }
        }
        5 => {
            if v > 5.367_655 * 0.010_591 + 0.092_809 {
                (10f32.powf((v - 0.385_537) / 0.247_19) - 0.052_272) / 5.555_556
            } else {
                (v - 0.092_809) / 5.367_655
            }
        }
        6 => {
            if v.abs() < 0.081 { v / 4.5 } else { ((v.abs() + 0.099) / 1.099).powf(1.0 / 0.45).copysign(v) }
        }
        7 | 8 => {
            // Sony S-Log1 / S-Log2 as published: legal-range code values, reflection over 0.9.
            let y = (v * 1023.0 - 64.0) / 876.0;
            let x = if y >= SLOG_BLACK {
                let x = 10f32.powf((y - 0.616_596 - 0.03) / 0.432_699) - 0.037_584;
                if i == 8 { x * 219.0 / 155.0 } else { x }
            } else {
                (y - SLOG_BLACK) / if i == 8 { 3.538_812_8 } else { 5.0 }
            };
            x * 0.9
        }
        _ => v,
    }
}

/// Where S-Log1 / S-Log2 put zero light.
const SLOG_BLACK: f32 = 0.030_001_223;

fn from_linear(i: usize, l: f32) -> f32 {
    match i {
        0 => encode(l),
        2 => l.abs().powf(1.0 / 2.4).copysign(l),
        3 => l.abs().powf(1.0 / 2.2).copysign(l),
        4 => {
            if l >= 0.011_25 {
                (420.0 + ((l + 0.01) / 0.19).log10() * 261.5) / 1023.0
            } else {
                (l * (171.210_3 - 95.0) / 0.011_25 + 95.0) / 1023.0
            }
        }
        5 => {
            if l > 0.010_591 { 0.247_19 * (5.555_556 * l + 0.052_272).log10() + 0.385_537 } else { 5.367_655 * l + 0.092_809 }
        }
        6 => {
            if l.abs() < 0.018 { l * 4.5 } else { (1.099 * l.abs().powf(0.45) - 0.099).copysign(l) }
        }
        7 | 8 => {
            let x = l / 0.9;
            let y = if x >= 0.0 {
                let x = if i == 8 { x * 155.0 / 219.0 } else { x };
                0.432_699 * (x + 0.037_584).log10() + 0.616_596 + 0.03
            } else {
                x * if i == 8 { 3.538_812_8 } else { 5.0 } + SLOG_BLACK
            };
            (y * 876.0 + 64.0) / 1023.0
        }
        _ => l,
    }
}

pub const PARAMS: &[ParamDef] = &[
    text("lut1", "LUT 1: .cube File", ""),
    slider("strength1", "LUT 1 Strength %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    text("lut2", "LUT 2: .cube File", ""),
    slider("strength2", "LUT 2 Strength %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    text("lut3", "LUT 3: .cube File", ""),
    slider("strength3", "LUT 3 Strength %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    popup("footage", "Footage", SPACES, 0),
    popup("lutSpace", "LUT Input", SPACES, 0),
    checkbox("clamp", "Clamp", true),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lutstack",
    name: "M_LutStack",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Up to three .cube LUTs in a row, each with its own strength, with footage and LUT colour spaces. Native helper only.",
    params: PARAMS,
};

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut luts = vec![];
    for (file, strength) in [("lut1", "strength1"), ("lut2", "strength2"), ("lut3", "strength3")] {
        let k = p.f(strength);
        let k = if k.is_finite() { (k.clamp(0.0, 200.0) / 100.0) as f32 } else { 1.0 };
        if cube::clean_path(p.text(file)).is_empty() || k <= 0.0 {
            continue;
        }
        luts.push((cube::load(p.text(file)).map_err(Error::Message)?, k));
    }
    if w == 0 || h == 0 || luts.is_empty() {
        return Ok(());
    }
    let (footage, lut_space, clamp) = (p.e("footage"), p.e("lutSpace"), p.b("clamp"));
    // Footage → LUT space and back.
    let convert = move |from: usize, to: usize, v: f32| if from == to { v } else { from_linear(to, to_linear(from, v)) };
    let to = move |v| convert(footage, lut_space, v);
    let back = move |v| convert(lut_space, footage, v);
    par::rows(frame.pixels, w, |_, band| {
        for px in band.iter_mut() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let mut c = [to(px[0] / a), to(px[1] / a), to(px[2] / a)];
            for (lut, k) in &luts {
                let i = if clamp { c.map(|v| v.clamp(0.0, 1.0)) } else { c };
                let o = lut.at(i);
                for ch in 0..3 {
                    c[ch] += (o[ch] - c[ch]) * k;
                }
            }
            for ch in 0..3 {
                let v = back(c[ch]) * a;
                px[ch] = if v.is_finite() { v } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::params::{manifest_json, validate, with};

    fn run(texts: &[String], set: &[(&str, &[f64])]) -> Result<Vec<[f32; 4]>, Error> {
        let flat = with(PARAMS, [2.0, 1.0], set);
        let mut px = vec![[0.25, 0.5, 0.75, 1.0], [0.1, 0.1, 0.1, 0.5]];
        let mut frame = Frame { width: 2, height: 1, pixels: &mut px, scale: 1.0 };
        render(&mut frame, &Params::with_texts(PARAMS, &flat, texts), 0.0)?;
        Ok(px)
    }

    /// A 1D LUT file that inverts, in the temp folder.
    fn invert_lut(name: &str) -> String {
        let path = std::env::temp_dir().join(format!("majestic_lutstack_{name}_{}.cube", std::process::id()));
        std::fs::write(&path, "LUT_1D_SIZE 2\n0 0 0\n1 1 1\n".replace("0 0 0\n1 1 1", "1 1 1\n0 0 0")).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_LutStack");
    }

    #[test]
    fn every_space_round_trips_and_changes_what_the_lut_sees() {
        for i in 0..SPACES.len() {
            for l in [0.0, 0.005, 0.18, 1.0] {
                assert!((to_linear(i, from_linear(i, l)) - l).abs() < 1e-4, "{i} {l}");
            }
        }
        // 18 % grey in the published curves (legal-range code values).
        assert!((from_linear(7, 0.18) - 0.385).abs() < 0.01 && (from_linear(8, 0.18) - 0.339).abs() < 0.01, "{} {}", from_linear(7, 0.18), from_linear(8, 0.18));
        let inv = invert_lut("b");
        let texts = [inv, String::new(), String::new()];
        let plain = run(&texts, &[]).unwrap();
        for space in 1..SPACES.len() {
            assert_ne!(run(&texts, &[("lutSpace", &[space as f64])]).unwrap(), plain, "{space}");
        }
    }

    #[test]
    fn luts_chain_with_strengths_and_empty_paths_are_skipped() {
        let none = run(&[String::new(), String::new(), String::new()], &[]).unwrap();
        assert_eq!(none[0], [0.25, 0.5, 0.75, 1.0]);
        let inv = invert_lut("a");
        let one = run(&[inv.clone(), String::new(), String::new()], &[]).unwrap();
        assert!((one[0][0] - 0.75).abs() < 1e-5, "{:?}", one[0]);
        // Premultiplied: half-transparent 0.2 straight → 0.8 straight → 0.4 premultiplied.
        assert!((one[1][0] - 0.4).abs() < 1e-5, "{:?}", one[1]);
        let twice = run(&[inv.clone(), String::new(), inv.clone()], &[]).unwrap();
        assert!((twice[0][0] - 0.25).abs() < 1e-5);
        let half = run(&[inv.clone(), String::new(), String::new()], &[("strength1", &[50.0])]).unwrap();
        assert!((half[0][0] - 0.5).abs() < 1e-5);
        assert!(matches!(run(&["C:/no/such.cube".into(), String::new(), String::new()], &[]), Err(Error::Message(_))));
    }
}
