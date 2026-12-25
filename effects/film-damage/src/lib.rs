//! # M_FilmDamage
//!
//! The wear of old projected film, new on every frame:
//!
//! * **Gate weave**: the frame drifts a little, as film does in a projector gate (smooth noise
//!   over time, ± *Weave* px).
//! * **Flicker**: the brightness of each frame varies by up to ± *Flicker* %.
//! * **Scratches**: thin vertical lines down the whole frame. Each scratch keeps its place for
//!   a couple of seconds (a scratch runs along the reel), shaking by a pixel or two from frame
//!   to frame and coming and going in strength.
//! * **Dust**: specks, mostly small, a few larger, in different places on every frame.
//! * **Hair**: now and then (*Hair Chance* % of frames) a thin curved hair across the frame.
//!
//!
//! The film look and burn kit (1.20.0):
//!
//! * **Fade** %: faded print colour (less saturation, lifted blacks, a warm cast).
//! * **Softness**: an old lens / generation-loss blur (px). **Vignette** %: darker corners.
//! * **Stains** %: brownish blotches (thresholded fractal noise), each staying a second or so.
//! * **Flashes** %: warm light-leak flashes washing in and out (two drifting blobs, orange at
//!   the rim, hot at the core), as when the film is fogged near a splice.
//! * **Sprockets**: the film's edges with sprocket holes on both sides, as if the gate were
//!   opened wide. **Leader Marks**: now and then a punched sync hole flashes in a corner.
//! * **Grain** %: fresh grain every frame, strongest in the mid-tones.
//!
//! Each kind of damage has its own group: dust (size spread, opacity, colours), scratches
//! (colours, width, length, roughness, gaps, the area they run in), hairs (how many, size,
//! opacity, colour, how long one stays and how it wiggles), stains (size, opacity, colour, how
//! long), grain (size, colour, darks and brights), flicker (rate, wave, colour), defocus
//! (random part), jumpy gate shake with blur, vignette (radius, softness) and a two-colour tint.
//!
//! Also: scratches can taper and light ones run longer; stains can have a second colour; the
//! weave has a speed, a black frame border shows when the picture moves in the gate, grain has
//! its own amount per colour and can stay for several frames, and there are a gamma and a glow.
//!
//! Damage is dark (dirt on the print), light (dirt on the negative) or mixed. All randomness is
//! hashed from the frame time and *Seed*, so a frame always renders the same. *Amount* scales
//! everything at once.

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
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, join, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scratches", "Scratches", 4.0, 0.0, 50.0, 0.0, 20.0, 0),
    slider("scratchOpacity", "Scratch Opacity %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dust", "Dust (specks per frame)", 30.0, 0.0, 2000.0, 0.0, 200.0, 0),
    slider("dustSize", "Dust Size", 3.0, 0.5, 50.0, 0.5, 12.0, 1),
    slider("hair", "Hair Chance %", 10.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flicker", "Flicker %", 6.0, 0.0, 100.0, 0.0, 30.0, 1),
    slider("weave", "Gate Weave", 1.5, 0.0, 100.0, 0.0, 10.0, 1),
    popup("tone", "Damage", &["Dark", "Light", "Mixed"], 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    // 1.20.0: film look and burn kit.
    slider("fade", "Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softness", "Softness", 0.0, 0.0, 50.0, 0.0, 6.0, 1),
    slider("vignette", "Vignette %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stains", "Stains %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flashes", "Flashes %", 0.0, 0.0, 300.0, 0.0, 150.0, 0),
    checkbox("sprockets", "Sprockets", false),
    checkbox("leader", "Leader Marks", false),
    slider("grain", "Grain %", 0.0, 0.0, 100.0, 0.0, 60.0, 0),
    // Per-group controls (defaults keep the look of earlier versions).
    slider("dustVary", "Dust Size Variation %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dustOpacity", "Dust Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("dustColor", "Dust Dark Color", [0.0, 0.0, 0.0, 1.0]),
    color("dustLight", "Dust Light Color", [1.0, 1.0, 1.0, 1.0]),
    slider("scratchWidth", "Scratch Width %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("scratchLength", "Scratch Length %", 100.0, 1.0, 100.0, 1.0, 100.0, 0),
    slider("scratchRough", "Scratch Roughness", 0.0, 0.0, 100.0, 0.0, 10.0, 1),
    slider("scratchGaps", "Scratch Gaps %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scratchCenter", "Scratch Area Center %", 50.0, -100.0, 200.0, 0.0, 100.0, 1),
    slider("scratchArea", "Scratch Area Width %", 100.0, 0.0, 400.0, 0.0, 100.0, 1),
    color("scratchColor", "Scratch Dark Color", [0.0, 0.0, 0.0, 1.0]),
    color("scratchLight", "Scratch Light Color", [1.0, 1.0, 1.0, 1.0]),
    slider("hairCount", "Hairs per Frame", 1.0, 1.0, 30.0, 1.0, 10.0, 0),
    slider("hairSize", "Hair Size %", 100.0, 0.0, 1000.0, 10.0, 300.0, 0),
    slider("hairOpacity", "Hair Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("hairHold", "Hair Stays (seconds)", 0.0, 0.0, 60.0, 0.0, 3.0, 2),
    slider("hairWiggle", "Hair Wiggle", 0.0, 0.0, 200.0, 0.0, 20.0, 1),
    color("hairColor", "Hair Dark Color", [0.0, 0.0, 0.0, 1.0]),
    color("hairLight", "Hair Light Color", [1.0, 1.0, 1.0, 1.0]),
    slider("stainSize", "Stain Size %", 100.0, 5.0, 1000.0, 20.0, 300.0, 0),
    slider("stainOpacity", "Stain Opacity %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("stainHold", "Stain Stays (seconds)", 1.0, 0.02, 1000.0, 0.05, 5.0, 2),
    color("stainColor", "Stain Color", [0.42, 0.3, 0.16, 1.0]),
    slider("grainSize", "Grain Size", 1.0, 1.0, 40.0, 1.0, 8.0, 1),
    slider("grainColor", "Grain Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("grainDarks", "Grain In Darks %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("grainBrights", "Grain In Brights %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("flickerRate", "Flicker Rate (per s, 0 = every frame)", 0.0, 0.0, 120.0, 0.0, 30.0, 1),
    slider("flickerWave", "Flicker Wave %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("flickerWaveFreq", "Flicker Wave Frequency (Hz)", 5.0, 0.0, 60.0, 0.0, 20.0, 2),
    slider("flickerColor", "Flicker Color %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("defocusRand", "Softness Flutter", 0.0, 0.0, 50.0, 0.0, 6.0, 1),
    slider("defocusRate", "Softness Flutter Rate (Hz)", 10.0, 0.1, 120.0, 0.5, 30.0, 1),
    slider("shake", "Shake", 0.0, 0.0, 1000.0, 0.0, 80.0, 1),
    slider("shakeRate", "Shake Rate (Hz)", 8.0, 0.0, 120.0, 0.0, 30.0, 1),
    slider("shakeBlur", "Shake Blur %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("vignetteRadius", "Vignette Radius %", 100.0, 10.0, 400.0, 30.0, 200.0, 0),
    slider("vignetteSoft", "Vignette Softness %", 100.0, 1.0, 100.0, 1.0, 100.0, 0),
    color("tintDarks", "Tint Darks", [0.0, 0.0, 0.0, 1.0]),
    color("tintLights", "Tint Lights", [1.0, 1.0, 1.0, 1.0]),
    slider("scratchTaper", "Scratch Taper %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scratchLightLength", "Light Scratch Length %", 100.0, 1.0, 1000.0, 10.0, 200.0, 0),
    color("stainColor2", "Stain Second Color", [0.25, 0.125, 0.0, 1.0]),
    slider("stainMix", "Stain Second Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("weaveRate", "Weave Speed %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("frameBorder", "Frame Border %", 0.0, 0.0, 50.0, 0.0, 20.0, 1),
    slider("vignetteHeight", "Vignette Height %", 100.0, 10.0, 1000.0, 30.0, 300.0, 0),
    slider("grainRed", "Grain Red %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("grainGreen", "Grain Green %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("grainBlue", "Grain Blue %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("grainHold", "Grain Stays (seconds, 0 = one frame)", 0.0, 0.0, 10.0, 0.0, 0.5, 3),
    slider("gamma", "Gamma", 1.0, 0.1, 10.0, 0.3, 3.0, 2),
    slider("glow", "Glow %", 0.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("glowWidth", "Glow Width %", 5.0, 0.0, 100.0, 0.0, 30.0, 1),
    slider("glowThreshold", "Glow Threshold %", 70.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("glowColor", "Glow Color", [1.0, 0.85, 0.7, 1.0]),
    // Added in 1.24.
    popup("damageStep", "Damage Steps", &["Every Frame", "3:2 Pulldown", "18 per Second", "12 per Second"], 0),
    slider("pulldownPhase", "Pulldown Phase", 0.0, 0.0, 4.0, 0.0, 4.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.filmdamage",
    name: "M_FilmDamage",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Old film wear: scratches, dust, hairs, flicker and gate weave, different on every frame.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The time the damage is drawn for: held on a slower film rate. 3:2 pulldown is 24 film frames
/// spread over 30 video frames.
fn stepped(t: f64, mode: usize, phase: f64) -> f64 {
    let held = |rate: f64| (t * rate + 1e-6).floor() / rate;
    match mode {
        1 => (((t * 30.0 + 1e-6).floor() + phase) * 0.8 + 1e-6).floor() / 24.0,
        2 => held(18.0),
        3 => held(12.0),
        _ => t,
    }
}

/// A random number in [0, 1) for (`a`, `b`) under `seed`.
fn rnd(a: u32, b: u32, seed: u32) -> f32 {
    unit(hash2(a, b, seed))
}

/// Paints the straight colour `value` over the pixel with coverage `k`.
fn paint(px: &mut [f32; 4], value: [f32; 3], k: f32) {
    let k = k.clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let a = px[3];
    for (v, t) in px.iter_mut().zip(value) {
        *v += (t * a - *v) * k;
    }
}

/// Where the gate shake holds the frame at time `t` (up to ±1 each way, mostly up and down):
/// a new position `rate` times a second.
fn shake_at(t: f64, rate: f64, seed: u32) -> [f32; 2] {
    let n = (t * rate).floor() as i64 as u32;
    [(rnd(n, 0x5a1, seed) - 0.5) * 0.7, (rnd(n, 0x5a2, seed) - 0.5) * 2.0]
}

/// Smooth value noise on a lattice `size` px apart (±1 or so), for grain coarser than a pixel.
fn coarse_grain(x: f32, y: f32, size: f32, seed: u32) -> f32 {
    let (u, v) = (x / size, y / size);
    let (iu, iv) = (u.floor(), v.floor());
    let (fu, fv) = (u - iu, v - iv);
    let n = |dx: u32, dy: u32| majestic_core::noise::white_gauss(iu as u32 + dx, iv as u32 + dy, seed);
    let top = n(0, 0) + (n(1, 0) - n(0, 0)) * fu;
    let bot = n(0, 1) + (n(1, 1) - n(0, 1)) * fu;
    // Blending lattice values narrows their spread; give some of it back.
    (top + (bot - top) * fv) * 1.4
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
    let t = stepped(fin(time, 0.0), p.e("damageStep"), fin(p.f("pulldownPhase"), 0.0).clamp(0.0, 4.0).round());
    // One random draw per frame time (milliseconds).
    let fr = (t * 1000.0).round() as i64 as u32;
    let tone = p.e("tone");
    // Dark dirt is on the print, light dirt on the negative.
    let light = |h: u32| -> bool {
        match tone {
            0 => false,
            1 => true,
            _ => unit(h) >= 0.5,
        }
    };
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let rgb = |id: &str| {
        let c = p.color(id);
        [c[0], c[1], c[2]].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 })
    };
    let (wf, hf) = (w as f32, h as f32);

    // Gate weave and flicker.
    let weave = fin(p.f("weave"), 1.5).max(0.0) as f32 * s * amount;
    let g = Gradient::new(seed ^ 0x5eed);
    let wt = t * fin(p.f("weaveRate"), 100.0).clamp(0.0, 2000.0) / 100.0;
    let (dx, dy) = (g.fbm(wt as f32 * 2.0, 0.5, 0.0, 2.0, 0.5) * 1.6 * weave, g.fbm(wt as f32 * 2.0, 7.5, 0.0, 2.0, 0.5) * 1.6 * weave);
    // Flicker: a new level every frame, or held `flickerRate` times a second, plus a steady wave
    // and a separate wobble per colour.
    let rate = fin(p.f("flickerRate"), 0.0).clamp(0.0, 120.0);
    let fk = if rate > 0.0 { (t * rate).floor() as i64 as u32 } else { fr };
    let pct100 = |id: &str| num(id, 0.0, 0.0, 100.0) / 100.0;
    let famp = num("flicker", 6.0, 0.0, 100.0) / 100.0;
    let mut flick = 1.0 + (rnd(fk, 1, seed) - 0.5) * 2.0 * famp * amount;
    let wave = pct100("flickerWave") * amount;
    if wave > 0.0 {
        flick += wave * (t * fin(p.f("flickerWaveFreq"), 5.0).clamp(0.0, 60.0) * std::f64::consts::TAU).sin() as f32;
    }
    let tinge = pct100("flickerColor") * amount;
    let gains = [0u32, 1, 2].map(|c| if tinge > 0.0 { flick + (rnd(fk, 21 + c, seed) - 0.5) * 2.0 * tinge } else { flick });

    // Shake: the frame jumps in the gate, streaking from where it was.
    let shake = num("shake", 0.0, 0.0, 1000.0) * s * amount;
    let srate = fin(p.f("shakeRate"), 8.0).clamp(0.0, 120.0);
    let (mut mx, mut my, mut trail) = (dx, dy, [0.0f32; 2]);
    if shake > 0.0 && srate > 0.0 {
        let now = shake_at(t, srate, seed);
        mx += now[0] * shake;
        my += now[1] * shake;
        let blur = pct100("shakeBlur");
        if blur > 0.0 {
            let was = shake_at(t - 1.0 / srate, srate, seed);
            trail = [(was[0] - now[0]) * shake * blur, (was[1] - now[1]) * shake * blur];
        }
    }
    if mx != 0.0 || my != 0.0 || trail != [0.0; 2] {
        let src = Padded::of(w, h, frame.pixels, Edge::Repeat);
        // The black bar between two frames of film: what moves in past it is the next frame.
        let gap = num("frameBorder", 0.0, 0.0, 50.0) / 100.0 * hf;
        let at = |x: f32, y: f32| {
            if gap <= 0.0 {
                return src.at(x, y);
            }
            let y = y.rem_euclid(hf + gap);
            if y < hf { src.at(x, y) } else { [0.0, 0.0, 0.0, 1.0] }
        };
        // One sample every 3 px of streak, at most 12.
        let taps = ((trail[0].hypot(trail[1]) / 3.0).ceil() as usize + 1).min(12);
        let plain = gap <= 0.0 && taps <= 1;
        par::rows(frame.pixels, w, |y0, band| {
            if plain {
                // The weave alone, the usual case: one sample each.
                for (i, px) in band.iter_mut().enumerate() {
                    *px = src.at((i % w) as f32 + 0.5 - mx, (y0 + i / w) as f32 + 0.5 - my);
                }
                return;
            }
            for (i, px) in band.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5 - mx, (y0 + i / w) as f32 + 0.5 - my);
                *px = at(x, y);
                if taps > 1 {
                    for k in 1..taps {
                        let u = k as f32 / (taps - 1) as f32;
                        let q = at(x - trail[0] * u, y - trail[1] * u);
                        for c in 0..4 {
                            px[c] += q[c];
                        }
                    }
                    *px = px.map(|v| v / taps as f32);
                }
            }
        });
    }
    if gains != [1.0; 3] {
        par::each(frame.pixels, |_, px| {
            for (v, g) in px.iter_mut().zip(gains) {
                *v = (*v * g).max(0.0);
            }
        });
    }

    // The film look: fade, softness, vignette.
    let pc = |id: &str| (fin(p.f(id), 0.0).clamp(0.0, 300.0) / 100.0) as f32;
    let mut soft = fin(p.f("softness"), 0.0).clamp(0.0, 50.0);
    let flutter = fin(p.f("defocusRand"), 0.0).clamp(0.0, 50.0);
    if flutter > 0.0 {
        let n = (t * fin(p.f("defocusRate"), 10.0).clamp(0.1, 120.0)).floor() as i64 as u32;
        soft += flutter * f64::from(rnd(n, 31, seed) * amount);
    }
    let soft = soft * f64::from(s);
    if soft > 0.05 {
        let b = majestic_core::blur::gaussian_edges(&Image::from_pixels(w, h, frame.pixels), soft, soft, Edge::Repeat);
        par::copy(frame.pixels, &b.data);
    }
    let (fade, vig) = (pc("fade").min(1.0) * amount, pc("vignette").min(1.0) * amount);
    let (vr, vs) = (num("vignetteRadius", 100.0, 10.0, 400.0) / 100.0, num("vignetteSoft", 100.0, 1.0, 100.0) / 100.0);
    let (lo, hi) = (rgb("tintDarks"), rgb("tintLights"));
    let tinted = lo != [0.0; 3] || hi != [1.0; 3];
    let tall = num("vignetteHeight", 100.0, 10.0, 1000.0) / 100.0;
    let gamma = num("gamma", 1.0, 0.1, 10.0);
    if fade > 0.0 || vig > 0.0 || tinted || gamma != 1.0 {
        let (cx, cy) = (wf / 2.0, hf / 2.0);
        let r2 = cx * cx + cy * cy;
        par::each(frame.pixels, |i, px| {
            let a = px[3];
            if a <= 1e-6 {
                return;
            }
            let mut c = [px[0] / a, px[1] / a, px[2] / a];
            if fade > 0.0 {
                let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let warm = [1.06, 1.0, 0.86];
                for k in 0..3 {
                    let d = l + (c[k] - l) * (1.0 - 0.6 * fade);
                    c[k] = (0.08 * fade + d * (1.0 - 0.12 * fade)) * (1.0 + (warm[k] - 1.0) * fade);
                }
            }
            if gamma != 1.0 {
                c = c.map(|v| majestic_core::fast::min(majestic_core::fast::max(v, 0.0).powf(1.0 / gamma), 65_504.0));
            }
            if tinted {
                for k in 0..3 {
                    c[k] = lo[k] + (hi[k] - lo[k]) * c[k];
                }
            }
            if vig > 0.0 {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, ((i / w) as f32 + 0.5 - cy) / tall);
                // 0 at the centre, 1 at the corner (at Radius 100 %); Softness is how far in
                // from the radius the darkening starts.
                let e = ((dx * dx + dy * dy) / r2).sqrt() / vr;
                let u = ((e - (1.0 - vs)) / vs).clamp(0.0, 1.0);
                let k = 1.0 - vig * 0.75 * u * u * u * u;
                c = c.map(|v| v * k.max(0.0));
            }
            for k in 0..3 {
                px[k] = c[k].max(0.0) * a;
            }
        });
    }
    // Stains: brownish blotches, a new set about every second.
    let stains = pc("stains").min(1.0) * amount;
    if stains > 0.0 {
        let slot = (t / fin(p.f("stainHold"), 1.0).clamp(0.02, 1000.0)).floor() as i64 as u32;
        let ns = Gradient::new(hash2(slot, 0x57a1, seed));
        let size = (hf.min(wf) * 0.12 * num("stainSize", 100.0, 5.0, 1000.0) / 100.0).max(1.0);
        let st = rgb("stainColor");
        let op = num("stainOpacity", 100.0, 0.0, 200.0) / 100.0;
        let (st2, mix2) = (rgb("stainColor2"), num("stainMix", 0.0, 0.0, 100.0) / 100.0);
        let field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 3.0), |x, y| {
            let other = if mix2 > 0.0 { ns.fbm(x / size + 31.7, y / size + 11.3, 0.0, 2.0, 0.5) } else { 0.0 };
            [ns.fbm(x / size, y / size, 0.0, 4.0, 0.55), other, 0.0, 0.0]
        });
        par::each(frame.pixels, |i, px| {
            let f = field[i];
            let k = (((f[0] - (0.45 - 0.25 * stains)) * 6.0).clamp(0.0, 1.0) * 0.55 * stains * op).min(1.0);
            if k > 0.0 {
                for c in 0..3 {
                    let tone = st[c] + (st2[c] - st[c]) * (0.5 + f[1] * 4.0).clamp(0.0, 1.0) * mix2;
                    px[c] *= 1.0 - k * (1.0 - tone);
                }
            }
        });
    }

    // Scratches: each holds its place for a stretch of about 2 s.
    let n_scr = fin(p.f("scratches"), 4.0).clamp(0.0, 50.0).round() as u32;
    let scr_op = fin(p.f("scratchOpacity"), 50.0).clamp(0.0, 100.0) as f32 / 100.0 * amount;
    let widen = num("scratchWidth", 100.0, 0.0, 2000.0) / 100.0;
    let long = num("scratchLength", 100.0, 1.0, 100.0) / 100.0;
    let rough = num("scratchRough", 0.0, 0.0, 100.0) * s;
    let gaps = num("scratchGaps", 0.0, 0.0, 100.0) / 100.0;
    let area_c = num("scratchCenter", 50.0, -100.0, 200.0) / 100.0;
    let area_w = num("scratchArea", 100.0, 0.0, 400.0) / 100.0;
    let (scr_dark, scr_light) = (rgb("scratchColor"), rgb("scratchLight"));
    let taper = num("scratchTaper", 0.0, 0.0, 100.0) / 100.0;
    let light_long = num("scratchLightLength", 100.0, 1.0, 1000.0) / 100.0;
    // Each band of rows draws its own rows of every mark, in the same order.
    let mut scratches = Vec::new();
    for i in 0..n_scr {
        let stretch = ((t * 0.5) + f64::from(rnd(i, 2, seed))).floor() as i64 as u32;
        let id = hash2(i, stretch, seed);
        if rnd(id, fr, 3) < 0.25 {
            continue; // not on this frame
        }
        let x = (area_c + (unit(id) - 0.5) * area_w) * wf + (rnd(id, fr, 4) - 0.5) * 3.0 * s;
        let width = (0.6 + unit(hash32(id ^ 5)) * 1.2) * s * widen;
        let op = scr_op * (0.4 + 0.6 * rnd(id, fr, 6));
        let bright = light(hash32(id ^ 7));
        let v = if bright { scr_light } else { scr_dark };
        // Some scratches run only part of the frame.
        let (mut y_a, mut y_b) = if unit(hash32(id ^ 9)) < 0.3 {
            let a = unit(hash32(id ^ 10)) * hf;
            (a, (a + hf * 0.5).min(hf))
        } else {
            (0.0, hf)
        };
        let long = if bright { long * light_long } else { long };
        if long < 1.0 {
            let len = (y_b - y_a) * long;
            y_a += unit(hash32(id ^ 11)) * (y_b - y_a - len);
            y_b = y_a + len;
        }
        if width <= 0.0 {
            continue;
        }
        let x0 = (x - width - rough - 1.0).floor().max(0.0) as usize;
        let x1 = ((x + width + rough + 1.0).ceil().max(0.0) as usize).min(w);
        scratches.push((x, width, op, v, x0, x1, y_a as usize, (y_b as usize).min(h), id));
    }
    let wobble = Gradient::new(seed ^ 0x0b0b);
    par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        for &(x, width, op, v, x0, x1, y_a, y_b, id) in &scratches {
            for y in y_a.max(b0)..y_b.min(b1) {
                // Roughness bends the line a little down its length; gaps break it.
                let x = if rough > 0.0 { x + wobble.at(y as f32 / (9.0 * s), unit(id) * 91.0, 0.5) * rough * 1.6 } else { x };
                if gaps > 0.0 && rnd(id ^ (y as f32 / (7.0 * s)) as u32, fr, 0x6a9) < gaps {
                    continue;
                }
                // Tapered ends: thinner and fainter over up to half the scratch at each end.
                let end = if taper > 0.0 {
                    let near = (y - y_a).min(y_b - 1 - y) as f32 + 0.5;
                    (near / ((y_b - y_a) as f32 * 0.5 * taper)).min(1.0)
                } else {
                    1.0
                };
                for xx in x0..x1 {
                    let d = ((xx as f32 + 0.5) - x).abs();
                    let k = ((width * end / 2.0 + 0.5 - d).clamp(0.0, 1.0)) * op * end;
                    if let Some(px) = band.get_mut((y - b0) * w + xx) {
                        paint(px, v, k);
                    }
                }
            }
        }
    });

    // Dust specks.
    let n_dust = (fin(p.f("dust"), 30.0).clamp(0.0, 2000.0) as f32 * amount).round() as u32;
    let dsize = fin(p.f("dustSize"), 3.0).clamp(0.5, 50.0) as f32 * s;
    let vary = num("dustVary", 100.0, 0.0, 100.0) / 100.0;
    let d_op = num("dustOpacity", 100.0, 0.0, 100.0) / 100.0;
    let (dust_dark, dust_light) = (rgb("dustColor"), rgb("dustLight"));
    let mut specks = Vec::new();
    for i in 0..n_dust {
        let id = hash2(i, fr, seed ^ 0xd057);
        let (cx, cy) = (unit(id) * wf, unit(hash32(id ^ 1)) * hf);
        // Mostly small, a few large (a cube makes big ones rare).
        let r = dsize * (1.0 + (-0.7 + 1.7 * unit(hash32(id ^ 2)).powi(3)) * vary);
        let v = if light(hash32(id ^ 3)) { dust_light } else { dust_dark };
        let op = (0.6 + 0.4 * unit(hash32(id ^ 4))) * d_op;
        let (x0, x1) = ((cx - r - 1.0).max(0.0) as usize, ((cx + r + 1.0) as usize).min(w));
        let (y0, y1) = ((cy - r - 1.0).max(0.0) as usize, ((cy + r + 1.0) as usize).min(h));
        specks.push((cx, cy, r, v, op, x0, x1, y0, y1));
    }
    par::rows(frame.pixels, w, |b0, band| {
        let b1 = b0 + band.len() / w;
        for &(cx, cy, r, v, op, x0, x1, y0, y1) in &specks {
            for y in y0.max(b0)..y1.min(b1) {
                for x in x0..x1 {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    if let Some(px) = band.get_mut((y - b0) * w + x) {
                        paint(px, v, (r + 0.5 - d).clamp(0.0, 1.0) * op);
                    }
                }
            }
        }
    });

    // Hairs: curves stamped as thin lines.
    let chance = fin(p.f("hair"), 10.0).clamp(0.0, 100.0) as f32 / 100.0 * amount;
    let hold = fin(p.f("hairHold"), 0.0).clamp(0.0, 60.0);
    // Which hair is up: a new one each frame, or one every `hold` seconds.
    let hk = if hold > 0.0 { (t / hold).floor() as i64 as u32 } else { fr };
    if rnd(hk, 11, seed) < chance {
        let count = num("hairCount", 1.0, 1.0, 30.0).round() as u32;
        let hsize = num("hairSize", 100.0, 0.0, 1000.0) / 100.0;
        let hop = num("hairOpacity", 100.0, 0.0, 100.0) / 100.0;
        let wiggle = num("hairWiggle", 0.0, 0.0, 200.0) * s;
        let (dark, bright) = (rgb("hairColor"), rgb("hairLight"));
        for n in 0..count {
            let id = hash2(hk, 12u32.wrapping_add(n.wrapping_mul(131)), seed);
            let pt = |k: u32| {
                let j = |a: u32| if wiggle > 0.0 { (rnd(id ^ (k * 8 + a), fr, 0x91) - 0.5) * 2.0 * wiggle } else { 0.0 };
                [unit(hash32(id ^ (k * 2 + 1))) * wf + j(0), unit(hash32(id ^ (k * 2 + 2))) * hf + j(1)]
            };
            let (a, b, c) = (pt(0), pt(1), pt(2));
            // Keep the hair short: pull the ends towards the middle point.
            let pull = 0.35 * hsize;
            let a = [b[0] + (a[0] - b[0]) * pull, b[1] + (a[1] - b[1]) * pull];
            let c = [b[0] + (c[0] - b[0]) * pull, b[1] + (c[1] - b[1]) * pull];
            let v = if light(hash32(id ^ 99)) { bright } else { dark };
            let rad = 0.8 * s;
            let len = (a[0] - b[0]).hypot(a[1] - b[1]) + (b[0] - c[0]).hypot(b[1] - c[1]);
            let steps = (len * 2.0).ceil().clamp(2.0, 20_000.0) as usize;
            let ctrl = [2.0 * b[0] - 0.5 * (a[0] + c[0]), 2.0 * b[1] - 0.5 * (a[1] + c[1])];
            for k in 0..=steps {
                let u = k as f32 / steps as f32;
                let q = [
                    (1.0 - u).powi(2) * a[0] + 2.0 * (1.0 - u) * u * ctrl[0] + u * u * c[0],
                    (1.0 - u).powi(2) * a[1] + 2.0 * (1.0 - u) * u * ctrl[1] + u * u * c[1],
                ];
                if !(q[0] > -2.0 && q[1] > -2.0 && q[0] < wf + 2.0 && q[1] < hf + 2.0) {
                    continue;
                }
                let (xi, yi) = (q[0] as isize, q[1] as isize);
                for yy in yi - 1..=yi + 1 {
                    for xx in xi - 1..=xi + 1 {
                        if xx < 0 || yy < 0 || xx as usize >= w || yy as usize >= h {
                            continue;
                        }
                        let d = ((xx as f32 + 0.5 - q[0]).powi(2) + (yy as f32 + 0.5 - q[1]).powi(2)).sqrt();
                        if let Some(px) = frame.pixels.get_mut(yy as usize * w + xx as usize) {
                            // Neighbouring stamps overlap, so each paints a little and the line
                            // builds up to a soft, even stroke.
                            let k = (rad + 0.5 - d).clamp(0.0, 1.0) * 0.35 * hop;
                            paint(px, v, k);
                        }
                    }
                }
            }
        }
    }
    // Flashes: warm light leaks washing in and out.
    let flashes = pc("flashes") * amount;
    if flashes > 0.0 {
        let gn = Gradient::new(seed ^ 0xf1a5);
        let level = ((gn.fbm(t as f32 * 0.9, 3.3, 0.0, 3.0, 0.5) + 0.15) * 2.2).clamp(0.0, 1.0) * flashes;
        if level > 0.0 {
            let blobs: Vec<([f32; 2], f32)> = (0..2u32)
                .map(|k| {
                    let fk = k as f32 * 17.0;
                    let x = (0.5 + gn.fbm(t as f32 * 0.3 + fk, 1.0, 0.0, 2.0, 0.5) * 1.6) * wf;
                    let y = (0.5 + gn.fbm(t as f32 * 0.3 + fk, 5.0, 0.0, 2.0, 0.5) * 1.6) * hf;
                    ([x, y], hf.max(wf) * (0.35 + 0.15 * k as f32))
                })
                .collect();
            par::each(frame.pixels, |i, px| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut l = [0.0f32; 3];
                for (c, r) in &blobs {
                    let d = (((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt() / r).min(1.0);
                    let k = (1.0 - d) * (1.0 - d) * level;
                    // Hot core, orange rim.
                    let col = [1.0, 0.35 + 0.55 * (1.0 - d), 0.1 + 0.5 * (1.0 - d) * (1.0 - d)];
                    for ch in 0..3 {
                        l[ch] += col[ch] * k;
                    }
                }
                for ch in 0..3 {
                    px[ch] += l[ch].min(1.0) * (1.0 - px[ch]).max(0.0);
                }
            });
        }
    }
    // Sprockets: dark film edges with rounded holes, the holes moving with the weave.
    if p.b("sprockets") {
        let edge = wf * 0.06;
        let pitch = hf / 4.0;
        let (hw, hh) = (edge * 0.45, pitch * 0.42);
        par::each(frame.pixels, |i, px| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let xe = if x < edge { x } else if x > wf - edge { wf - x } else { return };
            // The hole: a rounded rectangle centred in the strip.
            let yy = (y - dy).rem_euclid(pitch) - pitch / 2.0;
            let qx = ((xe - edge / 2.0).abs() - hw / 2.0).max(0.0);
            let qy = (yy.abs() - hh / 2.0 + hw * 0.3).max(0.0);
            let inside = ((hw * 0.3 - (qx * qx + qy * qy).sqrt()) + 0.5).clamp(0.0, 1.0);
            let base = [0.06, 0.05, 0.04];
            for c in 0..3 {
                px[c] = base[c] + (0.92 - base[c]) * inside;
            }
            px[3] = 1.0;
        });
    }
    // Leader marks: a punched sync hole in the top-right corner on about 1 frame in 25.
    if p.b("leader") && rnd(fr, 0x1ead, seed) < 0.04 {
        let (cx, cy, r) = (wf * 0.88, hf * 0.12, hf.min(wf) * 0.035);
        par::each(frame.pixels, |i, px| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let k = (r + 0.5 - d).clamp(0.0, 1.0);
            if k > 0.0 {
                paint(px, [1.0; 3], k);
            }
        });
    }
    // Glow: light spreading out of the bright parts.
    let glow = num("glow", 0.0, 0.0, 500.0) / 100.0 * amount;
    if glow > 0.0 {
        let thr = num("glowThreshold", 70.0, 0.0, 100.0) / 100.0;
        let tint = rgb("glowColor");
        let mut lit = Image::from_pixels(w, h, frame.pixels);
        par::each(&mut lit.data, |_, px| {
            let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            let k = if l > thr { (l - thr) / l.max(1e-6) } else { 0.0 };
            *px = [px[0] * k * tint[0], px[1] * k * tint[1], px[2] * k * tint[2], 0.0];
        });
        let sigma = f64::from(num("glowWidth", 5.0, 0.0, 100.0) / 100.0 * wf * 0.5);
        majestic_core::blur::boxes(&mut lit, sigma, sigma, majestic_core::blur::Past::Edge, 3);
        par::each(frame.pixels, |i, px| {
            for c in 0..3 {
                px[c] += (lit.data[i][c] * glow).min(1.0) * (px[3] - px[c]).max(0.0);
            }
        });
    }
    // Grain, last: fresh every frame, strongest in the mid-tones.
    let grain = pc("grain").min(1.0) * amount;
    if grain > 0.0 {
        let size = num("grainSize", 1.0, 1.0, 40.0) * s;
        let chroma = num("grainColor", 0.0, 0.0, 100.0) / 100.0;
        let darks = num("grainDarks", 100.0, 0.0, 400.0) / 100.0;
        let brights = num("grainBrights", 100.0, 0.0, 400.0) / 100.0;
        let per_color = ["grainRed", "grainGreen", "grainBlue"].map(|id| num(id, 100.0, 0.0, 400.0) / 100.0);
        // The grain pattern's own clock: held for a while when asked.
        let stay = fin(p.f("grainHold"), 0.0).clamp(0.0, 10.0);
        let fr = if stay > 0.0 { (t / stay).floor() as i64 as u32 } else { fr };
        par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (x, y) = ((i % w) as u32, (y0 + i / w) as u32);
                let noise = |salt: u32| {
                    if size > 1.01 {
                        coarse_grain(x as f32, y as f32, size, fr ^ seed ^ salt)
                    } else {
                        majestic_core::noise::white_gauss(x, y, fr ^ seed ^ salt)
                    }
                };
                let n = noise(0x6a1);
                let a = px[3].max(1e-6);
                let l = ((px[0] + px[1] + px[2]) / (3.0 * a)).clamp(0.0, 1.0);
                let k = grain * 0.18 * (0.35 + 2.6 * l * (1.0 - l)) * (darks + (brights - darks) * l) * a;
                let per = if chroma > 0.0 { [0x77a, 0x88b, 0x99c].map(|salt| n + (noise(salt) - n) * chroma) } else { [n; 3] };
                for c in 0..3 {
                    px[c] = (px[c] + k * per[c] * per_color[c]).max(0.0);
                }
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
