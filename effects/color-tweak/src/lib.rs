//! # M_ColorTweak
//!
//! The everyday colour adjustments in one effect, applied in this order to the straight
//! (un-premultiplied) colour of each pixel:
//!
//! 1. **Channels**: reorder R, G, B (or copy one into all three).
//! 2. **Hue**: turn the colour around the grey axis (Rodrigues' rotation about `(1,1,1)/√3`:
//!    greys stay grey and brightness is kept), **Saturation**: move away from or towards the
//!    pixel's own grey (Rec. 709 luma), **Brightness**: multiply.
//! 3. **Gamma**: `c^(1/γ)` (above 1 lifts the mid-tones), read from a table.
//! 4. **Posterize**: round each channel to *Levels* steps (0 = off).
//! 5. **Solarize**: above a threshold `t = 1 − Solarize %` the tone turns round and falls back
//!    to black, `t · (1 − c)/(1 − t)` (continuous at `t`), the darkroom Sabattier look.
//! 6. **Threshold**: black or white by brightness, with a soft edge.
//! 7. **Invert**: `1 − c`.
//!
//! *Mix* blends with the original. Alpha is never changed.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const CHANNELS: &[&str] = &["R G B", "R B G", "G R B", "G B R", "B R G", "B G R", "Red Only", "Green Only", "Blue Only"];

pub const PARAMS: &[ParamDef] = &[
    popup("channels", "Channels", CHANNELS, 0),
    angle("hue", "Hue", 0.0),
    slider("saturation", "Saturation %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("brightness", "Brightness %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("gamma", "Gamma", 1.0, 0.1, 10.0, 0.2, 5.0, 2),
    slider("levels", "Posterize Levels (0 = off)", 0.0, 0.0, 256.0, 0.0, 32.0, 0),
    slider("solarize", "Solarize %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("threshold", "Threshold", false),
    slider("thresholdLevel", "Threshold Level %", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("thresholdSoft", "Threshold Softness %", 5.0, 0.0, 100.0, 0.0, 50.0, 1),
    checkbox("invert", "Invert", false),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Flicker (1.20.0)
    slider("flicker", "Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("colorFlicker", "Color Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerRate", "Flicker Rate (per s)", 12.0, 0.1, 120.0, 0.5, 30.0, 1),
    slider("flickerSmooth", "Flicker Smoothness %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.colortweak",
    name: "M_ColorTweak",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Hue, saturation, brightness, gamma, channel swap, posterize, solarize, threshold and invert in one effect.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Rodrigues' rotation of a colour about the grey axis by `theta` radians, as a matrix.
pub fn hue_matrix(theta: f32) -> [[f32; 3]; 3] {
    let (s, c) = theta.sin_cos();
    let k = (1.0 - c) / 3.0;
    let q = s / 3f32.sqrt();
    [[c + k, k - q, k + q], [k + q, c + k, k - q], [k - q, k + q, c + k]]
}

/// Which source channel each output channel takes.
pub fn channel_order(i: usize) -> [usize; 3] {
    match i {
        1 => [0, 2, 1],
        2 => [1, 0, 2],
        3 => [1, 2, 0],
        4 => [2, 0, 1],
        5 => [2, 1, 0],
        6 => [0, 0, 0],
        7 => [1, 1, 1],
        8 => [2, 2, 2],
        _ => [0, 1, 2],
    }
}

/// `c^(1/γ)` on 0–1 from a 1024-entry table (powf is slow in WebAssembly); values above 1
/// are computed exactly.
struct Gamma {
    inv: f32,
    table: Vec<f32>,
}

impl Gamma {
    const N: usize = 1024;
    fn new(gamma: f32) -> Gamma {
        let inv = 1.0 / gamma;
        Gamma { inv, table: (0..=Self::N).map(|i| (i as f32 / Self::N as f32).powf(inv)).collect() }
    }
    fn at(&self, c: f32) -> f32 {
        if c <= 0.0 || c.is_nan() {
            return 0.0;
        }
        if c >= 1.0 {
            return c.powf(self.inv);
        }
        let x = c * Self::N as f32;
        let i = (x as usize).min(Self::N - 1);
        let f = x - i as f32;
        let (a, b) = (self.table[i], self.table[i + 1]);
        a + (b - a) * f
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if e1 <= e0 {
        return if x >= e0 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The settings, read once per frame.
pub struct Tweak {
    order: [usize; 3],
    hue: Option<[[f32; 3]; 3]>,
    sat: f32,
    bright: f32,
    gamma: Option<Gamma>,
    levels: f32,
    solar: Option<f32>,
    threshold: Option<(f32, f32)>,
    invert: bool,
}

impl Tweak {
    pub fn new(p: &Params) -> Tweak {
        let f = |id: &str, fb: f64, lo: f64, hi: f64| {
            let v = p.f(id);
            (if v.is_finite() { v } else { fb }).clamp(lo, hi) as f32
        };
        let hue = f("hue", 0.0, -1e6, 1e6);
        let gamma = f("gamma", 1.0, 0.1, 10.0);
        let solar = f("solarize", 0.0, 0.0, 100.0) / 100.0;
        let soft = f("thresholdSoft", 5.0, 0.0, 100.0) / 200.0;
        let level = f("thresholdLevel", 50.0, 0.0, 100.0) / 100.0;
        Tweak {
            order: channel_order(p.e("channels")),
            hue: (hue.rem_euclid(360.0) != 0.0).then(|| hue_matrix(hue.to_radians())),
            sat: f("saturation", 100.0, 0.0, 400.0) / 100.0,
            bright: f("brightness", 100.0, 0.0, 400.0) / 100.0,
            gamma: (gamma != 1.0).then(|| Gamma::new(gamma)),
            levels: f("levels", 0.0, 0.0, 256.0).round(),
            solar: (solar > 0.0).then(|| (1.0 - solar).max(0.02)),
            threshold: p.b("threshold").then_some((level - soft, level + soft)),
            invert: p.b("invert"),
        }
    }

    /// True when every setting is neutral (nothing would change).
    pub fn is_identity(&self) -> bool {
        self.order == [0, 1, 2]
            && self.hue.is_none()
            && self.sat == 1.0
            && self.bright == 1.0
            && self.gamma.is_none()
            && self.levels < 2.0
            && self.solar.is_none()
            && self.threshold.is_none()
            && !self.invert
    }

    /// The adjusted straight colour.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut c = [rgb[self.order[0]], rgb[self.order[1]], rgb[self.order[2]]];
        if let Some(m) = &self.hue {
            c = [0, 1, 2].map(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]);
        }
        if self.sat != 1.0 {
            let l = luma(c);
            c = c.map(|v| l + (v - l) * self.sat);
        }
        c = c.map(|v| (v * self.bright).max(0.0));
        if let Some(g) = &self.gamma {
            c = c.map(|v| g.at(v));
        }
        if self.levels >= 2.0 {
            let n = self.levels - 1.0;
            c = c.map(|v| (v.clamp(0.0, 1.0) * n).round() / n);
        }
        if let Some(t) = self.solar {
            c = c.map(|v| {
                let v = v.clamp(0.0, 1.0);
                if v <= t { v } else { t * (1.0 - v) / (1.0 - t) }
            });
        }
        if let Some((lo, hi)) = self.threshold {
            let v = smoothstep(lo, hi, luma(c));
            c = [v; 3];
        }
        if self.invert {
            c = c.map(|v| 1.0 - v.clamp(0.0, 1.0));
        }
        c
    }
}

/// The flicker gains (R, G, B) at layer time `t`: random values at *Flicker Rate* per second,
/// blended between neighbours over *Flicker Smoothness* of each step (0: hard jumps).
pub fn flicker_gain(p: &Params, t: f64) -> [f32; 3] {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amp = (fin(p.f("flicker"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let camp = (fin(p.f("colorFlicker"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    if amp <= 0.0 && camp <= 0.0 {
        return [1.0; 3];
    }
    let rate = fin(p.f("flickerRate"), 12.0).clamp(0.1, 120.0);
    let smooth = (fin(p.f("flickerSmooth"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let x = fin(t, 0.0) * rate;
    let (i, f) = (x.floor(), (x - x.floor()) as f32);
    // Smoothstep over the last `smooth` part of the step.
    let k = if smooth <= 0.0 { 0.0 } else { ((f - (1.0 - smooth)) / smooth).clamp(0.0, 1.0) };
    let k = k * k * (3.0 - 2.0 * k);
    let at = |n: f64, ch: u32| majestic_core::noise::unit(majestic_core::noise::hash2(n as i64 as u32, ch, seed)) * 2.0 - 1.0;
    let v = |ch: u32| at(i, ch) + (at(i + 1.0, ch) - at(i, ch)) * k;
    let base = v(0) * amp * 0.6;
    [1.0 + base + v(1) * camp * 0.4, 1.0 + base + v(2) * camp * 0.4, 1.0 + base + v(3) * camp * 0.4].map(|g| g.max(0.0))
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if frame.width.saturating_mul(frame.height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let t = Tweak::new(p);
    let fg = flicker_gain(p, time);
    if t.is_identity() && fg == [1.0; 3] {
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, frame.width, |_, band| {
        for px in band.iter_mut() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let rgb = [px[0] / a, px[1] / a, px[2] / a];
            let mut c = t.apply(rgb);
            for i in 0..3 {
                c[i] *= fg[i];
            }
            for i in 0..3 {
                let v = rgb[i] + (c[i] - rgb[i]) * mix;
                px[i] = if v.is_finite() { v * a } else { 0.0 };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
