//! # M_LutStack
//!
//! Up to three `.cube` LUTs applied in a row, each at its own *Strength* (0 % skips it, 100 %
//! is the LUT's full look, in between a blend). A path left empty is skipped. The colours are
//! converted from the *Footage* space into the space the LUTs expect (*LUT Input*), through the
//! LUTs, and back (sRGB transfer curve both ways). *Clamp* keeps the input inside the LUT's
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

const SPACES: &[&str] = &["Display (sRGB)", "Linear"];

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
    let (linear, lut_linear, clamp) = (p.e("footage") == 1, p.e("lutSpace") == 1, p.b("clamp"));
    // Footage → LUT space and back.
    let to: fn(f32) -> f32 = match (linear, lut_linear) {
        (true, false) => encode,
        (false, true) => decode,
        _ => |v| v,
    };
    let back: fn(f32) -> f32 = match (linear, lut_linear) {
        (true, false) => decode,
        (false, true) => encode,
        _ => |v| v,
    };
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
