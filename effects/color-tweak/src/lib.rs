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
//! Extra controls, neutral by default: each output channel can be taken from any source
//! (*Red From*: red, green, blue, alpha, brightness, white, black); red, green and blue have
//! their own scale, offset (lifts the darks, white stays) and gamma; *Keep Luma* holds the
//! brightness through the hue and saturation changes; Invert can turn over only the brightness
//! or only the colour; posterize steps can be shifted, softened and keep the colour; solarize
//! has its own brightness; flicker has a steady wave.
//!
//! Alpha can be taken from another source, scaled, offset and inverted; *From Gamma* undoes a
//! gamma first; threshold, posterize steps and flicker can differ per colour.
//!
//! *Mix* blends with the original. Alpha only changes through the Alpha controls.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::color::luma;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, join, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const CHANNELS: &[&str] = &["R G B", "R B G", "G R B", "G B R", "B R G", "B G R", "Red Only", "Green Only", "Blue Only"];

pub const SOURCES: &[&str] = &["Same", "Red", "Green", "Blue", "Alpha", "Brightness", "White", "Black"];

const OWN: &[ParamDef] = &[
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
    popup("redFrom", "Red From", SOURCES, 0),
    popup("greenFrom", "Green From", SOURCES, 0),
    popup("blueFrom", "Blue From", SOURCES, 0),
    slider("scaleR", "Red Scale %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("scaleG", "Green Scale %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("scaleB", "Blue Scale %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offsetR", "Red Offset %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("offsetG", "Green Offset %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("offsetB", "Blue Offset %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("gammaR", "Red Gamma", 1.0, 0.1, 10.0, 0.2, 5.0, 2),
    slider("gammaG", "Green Gamma", 1.0, 0.1, 10.0, 0.2, 5.0, 2),
    slider("gammaB", "Blue Gamma", 1.0, 0.1, 10.0, 0.2, 5.0, 2),
    checkbox("keepLuma", "Keep Luma (Hue and Saturation)", false),
    popup("invertWhat", "Invert What", &["All", "Brightness Only", "Color Only"], 0),
    slider("posterShift", "Posterize Shift %", 0.0, -100.0, 100.0, -50.0, 50.0, 0),
    slider("posterSoft", "Posterize Smoothness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("posterKeep", "Posterize Keeps Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("solarBright", "Solarize Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("flickerWave", "Flicker Wave %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerWaveFreq", "Flicker Wave Frequency (Hz)", 5.0, 0.0, 120.0, 0.0, 30.0, 2),
    popup("alphaFrom", "Alpha From", SOURCES, 0),
    slider("scaleA", "Alpha Scale %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offsetA", "Alpha Offset %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    checkbox("invertAlpha", "Invert Alpha", false),
    slider("fromGamma", "From Gamma", 1.0, 0.1, 10.0, 0.2, 5.0, 2),
    color("thresholdAdd", "Threshold Add Color", [0.0, 0.0, 0.0, 1.0]),
    slider("softR", "Threshold Red Softness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("softG", "Threshold Green Softness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("softB", "Threshold Blue Softness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("posterShiftR", "Posterize Red Shift %", 0.0, -100.0, 100.0, -50.0, 50.0, 0),
    slider("posterShiftG", "Posterize Green Shift %", 0.0, -100.0, 100.0, -50.0, 50.0, 0),
    slider("posterShiftB", "Posterize Blue Shift %", 0.0, -100.0, 100.0, -50.0, 50.0, 0),
    slider("flickerR", "Flicker Red %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("flickerG", "Flicker Green %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("flickerB", "Flicker Blue %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    angle("wavePhaseR", "Flicker Wave Red Phase", 0.0),
    angle("wavePhaseG", "Flicker Wave Green Phase", 0.0),
    angle("wavePhaseB", "Flicker Wave Blue Phase", 0.0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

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
    from: [usize; 3],
    scale: [f32; 3],
    offset: [f32; 3],
    keep_luma: bool,
    invert_what: usize,
    poster_shift: [f32; 3],
    from_gamma: Option<Gamma>,
    alpha_from: usize,
    scale_a: f32,
    offset_a: f32,
    invert_a: bool,
    thresh_add: [f32; 3],
    thresh_soft: [(f32, f32); 3],
    poster_soft: f32,
    poster_keep: f32,
    solar_bright: f32,
    hue: Option<[[f32; 3]; 3]>,
    sat: f32,
    bright: f32,
    gamma: [Option<Gamma>; 3],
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
        let each = |ids: [&str; 3], fb: f64, lo: f64, hi: f64| ids.map(|id| f(id, fb, lo, hi));
        let gammas = each(["gammaR", "gammaG", "gammaB"], 1.0, 0.1, 10.0).map(|g| (g * gamma).clamp(0.1, 10.0));
        Tweak {
            order: channel_order(p.e("channels")),
            from: [p.e("redFrom"), p.e("greenFrom"), p.e("blueFrom")],
            scale: each(["scaleR", "scaleG", "scaleB"], 100.0, 0.0, 1000.0).map(|v| v / 100.0),
            offset: each(["offsetR", "offsetG", "offsetB"], 0.0, -800.0, 200.0).map(|v| v / 100.0),
            keep_luma: p.b("keepLuma"),
            invert_what: p.e("invertWhat"),
            poster_shift: each(["posterShiftR", "posterShiftG", "posterShiftB"], 0.0, -100.0, 100.0).map(|v| (v + f("posterShift", 0.0, -100.0, 100.0)) / 100.0),
            from_gamma: Some(f("fromGamma", 1.0, 0.1, 10.0)).filter(|g| *g != 1.0).map(|g| Gamma::new(1.0 / g)),
            alpha_from: p.e("alphaFrom"),
            scale_a: f("scaleA", 100.0, 0.0, 1000.0) / 100.0,
            offset_a: f("offsetA", 0.0, -800.0, 200.0) / 100.0,
            invert_a: p.b("invertAlpha"),
            thresh_add: {
                let c = p.color("thresholdAdd");
                [c[0], c[1], c[2]].map(|v| if v.is_finite() { v.clamp(0.0, 4.0) } else { 0.0 })
            },
            thresh_soft: each(["softR", "softG", "softB"], 100.0, 0.0, 1000.0).map(|k| (level - soft * k / 100.0, level + soft * k / 100.0)),
            poster_soft: f("posterSoft", 0.0, 0.0, 100.0) / 100.0,
            poster_keep: f("posterKeep", 0.0, 0.0, 100.0) / 100.0,
            solar_bright: f("solarBright", 100.0, 0.0, 1000.0) / 100.0,
            hue: (hue.rem_euclid(360.0) != 0.0).then(|| hue_matrix(hue.to_radians())),
            sat: f("saturation", 100.0, 0.0, 400.0) / 100.0,
            bright: f("brightness", 100.0, 0.0, 400.0) / 100.0,
            gamma: gammas.map(|g| (g != 1.0).then(|| Gamma::new(g))),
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
            && self.gamma.iter().all(Option::is_none)
            && self.from == [0; 3]
            && self.scale == [1.0; 3]
            && self.offset == [0.0; 3]
            && self.levels < 2.0
            && self.solar.is_none()
            && self.threshold.is_none()
            && !self.invert
            && self.from_gamma.is_none()
            && !self.changes_alpha()
    }

    fn changes_alpha(&self) -> bool {
        self.alpha_from != 0 || self.scale_a != 1.0 || self.offset_a != 0.0 || self.invert_a
    }

    /// The new alpha of a pixel with straight colour `rgb`.
    pub fn alpha(&self, rgb: [f32; 3], a: f32) -> f32 {
        let v = match self.alpha_from {
            1..=3 => rgb[self.alpha_from - 1],
            5 => luma(rgb),
            6 => 1.0,
            7 => 0.0,
            _ => a,
        };
        let v = v * self.scale_a + self.offset_a * (1.0 - v).max(0.0);
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        if self.invert_a { 1.0 - v } else { v }
    }

    /// The adjusted straight colour of an opaque pixel.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        self.apply_at(rgb, 1.0)
    }

    /// The adjusted straight colour; `alpha` is there for *… From: Alpha*.
    pub fn apply_at(&self, rgb: [f32; 3], alpha: f32) -> [f32; 3] {
        let mut c = [rgb[self.order[0]], rgb[self.order[1]], rgb[self.order[2]]];
        if self.from != [0; 3] {
            let before = c;
            c = [0, 1, 2].map(|i| match self.from[i] {
                1..=3 => rgb[self.from[i] - 1],
                4 => alpha,
                5 => luma(rgb),
                6 => 1.0,
                7 => 0.0,
                _ => before[i],
            });
        }
        if let Some(g) = &self.from_gamma {
            c = c.map(|v| g.at(v));
        }
        let kept = self.keep_luma.then(|| luma(c));
        if let Some(m) = &self.hue {
            c = [0, 1, 2].map(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]);
        }
        if self.sat != 1.0 {
            let l = luma(c);
            c = c.map(|v| l + (v - l) * self.sat);
        }
        if let Some(l) = kept {
            let d = l - luma(c);
            c = c.map(|v| v + d);
        }
        c = c.map(|v| (v * self.bright).max(0.0));
        if self.scale != [1.0; 3] || self.offset != [0.0; 3] {
            c = [0, 1, 2].map(|i| (c[i] * self.scale[i] + self.offset[i] * (1.0 - c[i]).max(0.0)).max(0.0));
        }
        for (v, g) in c.iter_mut().zip(&self.gamma) {
            if let Some(g) = g {
                *v = g.at(*v);
            }
        }
        if self.levels >= 2.0 {
            let n = self.levels - 1.0;
            let step = |v: f32, shift: f32| {
                let x = v.clamp(0.0, 1.0) * n + shift;
                let i = (x + 0.5).floor();
                // Smoothness widens the jump between two steps into a ramp centred on it.
                let d = x + 0.5 - i;
                let half = self.poster_soft / 2.0;
                let i = if d < half {
                    i - 1.0 + smoothstep(-half, half, d)
                } else if d > 1.0 - half {
                    i + smoothstep(-half, half, d - 1.0)
                } else {
                    i
                };
                ((i - shift) / n).clamp(0.0, 1.0)
            };
            if self.poster_keep > 0.0 {
                // Step only the brightness and scale the colour to it.
                let l = luma(c);
                let k = if l > 1e-6 { step(l, self.poster_shift[0]) / l } else { 0.0 };
                c = [0, 1, 2].map(|i| {
                    let own = step(c[i], self.poster_shift[i]);
                    own + (c[i] * k - own) * self.poster_keep
                });
            } else {
                c = [0, 1, 2].map(|i| step(c[i], self.poster_shift[i]));
            }
        }
        if let Some(t) = self.solar {
            c = c.map(|v| {
                let v = v.clamp(0.0, 1.0);
                (if v <= t { v } else { t * (1.0 - v) / (1.0 - t) }) * self.solar_bright
            });
        }
        if self.threshold.is_some() {
            let l = luma(c);
            c = [0, 1, 2].map(|i| smoothstep(self.thresh_soft[i].0, self.thresh_soft[i].1, l) + self.thresh_add[i]);
        }
        if self.invert {
            let c0 = c.map(|v| v.clamp(0.0, 1.0));
            let l = luma(c0);
            c = match self.invert_what {
                1 => c0.map(|v| (v + 1.0 - 2.0 * l).max(0.0)),
                2 => c0.map(|v| (2.0 * l - v).max(0.0)),
                _ => c0.map(|v| 1.0 - v),
            };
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
    let wave_amp = (fin(p.f("flickerWave"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let own = ["flickerR", "flickerG", "flickerB"].map(|id| (fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0) as f32);
    let wave = ["wavePhaseR", "wavePhaseG", "wavePhaseB"].map(|id| {
        if wave_amp > 0.0 {
            let turns = fin(t, 0.0) * fin(p.f("flickerWaveFreq"), 5.0).clamp(0.0, 120.0);
            wave_amp * (turns * std::f64::consts::TAU - fin(p.f(id), 0.0).to_radians()).sin() as f32
        } else {
            0.0
        }
    });
    if amp <= 0.0 && camp <= 0.0 {
        return [0, 1, 2].map(|c| (1.0 + wave[c] * own[c]).max(0.0));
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
    [0, 1, 2].map(|c| (1.0 + (base + wave[c] + v(c as u32 + 1) * camp * 0.4) * own[c]).max(0.0))
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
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
    let alpha = t.changes_alpha();
    majestic_core::par::rows(frame.pixels, frame.width, |_, band| {
        for px in band.iter_mut() {
            let a = px[3];
            // A new alpha can also show a pixel that was clear (it has no colour: black).
            if a <= 1e-6 && !alpha {
                continue;
            }
            let rgb = if a > 1e-6 { [px[0] / a, px[1] / a, px[2] / a] } else { [0.0; 3] };
            let na = if alpha { a + (t.alpha(rgb, a) - a) * mix } else { a };
            let mut c = t.apply_at(rgb, a);
            for i in 0..3 {
                c[i] *= fg[i];
            }
            for i in 0..3 {
                let v = rgb[i] + (c[i] - rgb[i]) * mix;
                px[i] = if v.is_finite() { v * na } else { 0.0 };
            }
            px[3] = na;
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
