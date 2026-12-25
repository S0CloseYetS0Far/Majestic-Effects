//! # M_Shake
//!
//! Hand-held or impact camera shake. Position, rotation and zoom each follow their own smooth
//! random curve over time: fractal gradient noise (`fbm`) sampled at `time · Frequency`, on its
//! own track per motion and per *Seed*, so it is the same on every render and frames can be
//! rendered in any order. *Roughness* adds faster, smaller jitter on top (more octaves).
//!
//! The picture is moved by `Amplitude · (nx, ny)` px, turned by `Rotation · nr` degrees and
//! scaled by `1 + Zoom % · |nz|` about *Center*, all multiplied by *Amount* (key it to start and
//! stop the shake). *Scale to Hide Edges* zooms in just enough that the moved frame never shows
//! its edges at full amplitude.
//!
//! Position, turn and zoom can each run faster or slower (*Frequency %*), and each has a steady
//! *Wave* on top of the random part (the Y wave *Wave Phase* degrees behind X, 90 = circles).
//! *Style*: Smooth; Twitchy (quiet, with sudden bursts); Jumpy (holds a new random place
//! *Frequency* times a second). *Motion Blur* averages the picture along its movement over
//! *Motion Blur Length* (100 % = 1/30 s). *Color Separation* shakes red further and blue less
//! than green; each colour also has its own amount, time offset and wander. Each axis has its
//! own frequency (random and wave), Twitchy has stillness and burst frequency, *Drift* adds a
//! slow wander, *Center Bias* keeps the frame near rest and *Z Distance* moves it away. Past the edges: nothing, the edge pixels, the picture mirrored, or tiled.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::Gradient;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, point, popup, slider};
use majestic_core::noise::{hash2, unit};
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("amplitude", "Amplitude", 20.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("rotation", "Rotation (degrees)", 0.0, 0.0, 180.0, 0.0, 20.0, 2),
    slider("zoom", "Zoom %", 0.0, 0.0, 200.0, 0.0, 30.0, 1),
    slider("frequency", "Frequency (Hz)", 8.0, 0.0, 120.0, 0.0, 30.0, 2),
    slider("roughness", "Roughness", 2.0, 1.0, 6.0, 1.0, 6.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    point("center", "Center", [0.5, 0.5]),
    checkbox("cover", "Scale to Hide Edges", false),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Mirror", "Tile"], 2),
    popup("style", "Style", &["Smooth", "Twitchy", "Jumpy"], 0),
    slider("phase", "Time Offset (seconds)", 0.0, -100_000.0, 100_000.0, -10.0, 10.0, 2),
    slider("ampX", "Horizontal Amount %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("ampY", "Vertical Amount %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("posFreq", "Position Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("turnFreq", "Rotation Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("zoomFreq", "Zoom Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("waveX", "Wave: Horizontal", 0.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("waveY", "Wave: Vertical", 0.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("waveTurn", "Wave: Rotation (degrees)", 0.0, 0.0, 180.0, 0.0, 20.0, 2),
    slider("waveZoom", "Wave: Zoom %", 0.0, 0.0, 99.0, 0.0, 30.0, 1),
    slider("waveFreq", "Wave Frequency (Hz)", 2.0, 0.0, 120.0, 0.0, 20.0, 2),
    angle("wavePhase", "Wave Phase (vertical)", 90.0),
    checkbox("motionBlur", "Motion Blur", false),
    slider("blurLength", "Motion Blur Length %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("rgbSplit", "Color Separation %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("xFreq", "Horizontal Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("yFreq", "Vertical Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("waveFreqX", "Wave: Horizontal Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("waveFreqY", "Wave: Vertical Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("wavePhaseX", "Wave Phase (horizontal)", 0.0),
    slider("stillness", "Twitchy: Stillness %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("twitchRate", "Twitchy: Burst Frequency %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("drift", "Drift %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("centerBias", "Center Bias", 0.0, 0.0, 20.0, 0.0, 4.0, 2),
    slider("zDist", "Z Distance", 1.0, 0.05, 100.0, 0.2, 4.0, 2),
    slider("redAmp", "Red Amount %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("greenAmp", "Green Amount %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blueAmp", "Blue Amount %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("redPhase", "Red Time Offset (seconds)", 0.0, -1000.0, 1000.0, -0.5, 0.5, 3),
    slider("greenPhase", "Green Time Offset (seconds)", 0.0, -1000.0, 1000.0, -0.5, 0.5, 3),
    slider("bluePhase", "Blue Time Offset (seconds)", 0.0, -1000.0, 1000.0, -0.5, 0.5, 3),
    slider("rgbRandom", "Color Randomness %", 0.0, 0.0, 500.0, 0.0, 100.0, 0),
    slider("rgbFreq", "Color Randomness Frequency (Hz)", 2.0, 0.0, 120.0, 0.0, 20.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.shake",
    name: "M_Shake",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Smooth random camera shake: position, rotation and zoom from fractal noise over time, seeded and repeatable.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The shake at layer time `time`: offset (px, before Amount and scale), rotation (radians)
/// and zoom factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: [f32; 2],
    pub turn: f32,
    pub zoom: f32,
}

pub fn pose(p: &Params, time: f64, px_scale: f32) -> Pose {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi);
    let amount = (num("amount", 100.0, 0.0, 100.0) / 100.0) as f32;
    let seed = num("seed", 0.0, 0.0, 1e9) as u32;
    let g = Gradient::new(seed);
    let time = fin(time, 0.0) + num("phase", 0.0, -1e5, 1e5);
    let freq = num("frequency", 6.0, 0.0, 120.0);
    let oct = num("roughness", 2.0, 1.0, 6.0) as f32;
    let style = p.e("style");
    // Twitchy: the shake only comes through in bursts.
    let gate = if style == 1 {
        let often = num("twitchRate", 100.0, 0.0, 1000.0) / 100.0;
        let still = (num("stillness", 50.0, 0.0, 100.0) as f32 - 50.0) / 100.0;
        ((g.fbm((time * freq * 0.35 * often) as f32, 411.5, 1.7, 1.0, 0.5) - 0.02 - still * 0.5) * 5.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let bias = num("centerBias", 0.0, 0.0, 20.0) as f32;
    let drift = (num("drift", 0.0, 0.0, 200.0) / 100.0) as f32;
    // Four tracks of the same noise, far apart (fbm is roughly ±0.6: × 1.6, kept within ±1).
    let n = |track: u32, speed: &str, axis: &str| {
        let own = if axis.is_empty() { 1.0 } else { num(axis, 100.0, 0.0, 1000.0) / 100.0 };
        let t = time * freq * num(speed, 100.0, 0.0, 1000.0) / 100.0 * own;
        let v = if style == 2 {
            // Jumpy: a new place each step, held.
            unit(hash2(t.floor() as i64 as u32, track, seed ^ 0x1b9)) * 2.0 - 1.0
        } else {
            (g.fbm(t as f32, track as f32 * 37.17 + 0.5, 3.3, oct, 0.5) * 1.6).clamp(-1.0, 1.0) * gate
        };
        // Center Bias keeps the picture nearer to rest, with the same reach.
        let v = if bias > 0.0 { v.abs().powf(1.0 + bias).copysign(v) } else { v };
        if drift > 0.0 {
            // A slow wander under the shake.
            v + drift * (g.fbm((time * freq * 0.12) as f32, track as f32 * 53.3 + 217.5, 8.1, 1.0, 0.5) * 1.6).clamp(-1.0, 1.0)
        } else {
            v
        }
    };
    let amp = num("amplitude", 20.0, 0.0, 5000.0) as f32 * px_scale * amount;
    let rot = (num("rotation", 1.5, 0.0, 180.0) as f32).to_radians() * amount;
    let zoom = (num("zoom", 0.0, 0.0, 200.0) / 100.0) as f32 * amount;
    let (ax, ay) = ((num("ampX", 100.0, 0.0, 1000.0) / 100.0) as f32, (num("ampY", 100.0, 0.0, 1000.0) / 100.0) as f32);
    // Waves: whole turns of the cycle, so they stay exact at any time.
    let cycle = |pct: f64| (time * num("waveFreq", 2.0, 0.0, 120.0) * pct).rem_euclid(1.0) * std::f64::consts::TAU;
    let wave = cycle(1.0).sin() as f32;
    let wave_x = (cycle(num("waveFreqX", 100.0, 0.0, 1000.0) / 100.0) - num("wavePhaseX", 0.0, -1e6, 1e6).to_radians()).sin() as f32;
    let wave_y = (cycle(num("waveFreqY", 100.0, 0.0, 1000.0) / 100.0) - num("wavePhase", 90.0, -1e6, 1e6).to_radians()).sin() as f32;
    let wx = num("waveX", 0.0, 0.0, 5000.0) as f32 * px_scale * amount;
    let wy = num("waveY", 0.0, 0.0, 5000.0) as f32 * px_scale * amount;
    let wr = (num("waveTurn", 0.0, 0.0, 180.0) as f32).to_radians() * amount;
    let wz = (num("waveZoom", 0.0, 0.0, 99.0) / 100.0) as f32 * amount;
    Pose {
        offset: [n(0, "posFreq", "xFreq") * amp * ax + wave_x * wx, n(1, "posFreq", "yFreq") * amp * ay + wave_y * wy],
        turn: n(2, "turnFreq", "") * rot + wave * wr,
        zoom: (1.0 + zoom * n(3, "zoomFreq", "").abs()) * (1.0 + wave * wz) / (1.0 + (num("zDist", 1.0, 0.05, 100.0) as f32 - 1.0) * amount),
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let px_scale = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let fin = |v: f64| if v.is_finite() { v as f32 } else { 0.0 };
    let (wf, hf) = (w as f32, h as f32);
    let t = if time.is_finite() { time } else { 0.0 };
    let amount = fin(p.f("amount")).clamp(0.0, 100.0) / 100.0;
    // Enough zoom to cover the largest offset and the corners' swing at the largest turn.
    let mut need = 1.0;
    if p.b("cover") {
        let big = fin(p.f("ampX")).max(fin(p.f("ampY"))).clamp(0.0, 1000.0) / 100.0;
        let big = big * (1.0 + fin(p.f("drift")).clamp(0.0, 200.0) / 100.0);
        let amp = fin(p.f("amplitude")).max(0.0) * px_scale * amount * 1.2 * big
            + fin(p.f("waveX")).max(fin(p.f("waveY"))).clamp(0.0, 5000.0) * px_scale * amount;
        let rot = fin(p.f("rotation")).clamp(0.0, 180.0).to_radians() * amount * 1.2
            + fin(p.f("waveTurn")).clamp(0.0, 180.0).to_radians() * amount;
        need = 1.0 + 2.0 * amp / wf.min(hf) + rot.sin().abs() * (wf.max(hf) / wf.min(hf));
        need /= 1.0 - fin(p.f("waveZoom")).clamp(0.0, 99.0) / 100.0 * amount;
        need *= 1.0 + (fin(p.f("zDist")).clamp(1.0, 100.0) - 1.0) * amount;
    }
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let split = fin(p.f("rgbSplit")).clamp(0.0, 100.0) / 100.0;
    // How much further each colour moves, how much later, and its own wander.
    let amps = ["redAmp", "greenAmp", "blueAmp"].map(|id| fin(p.f(id)).clamp(0.0, 1000.0) / 100.0);
    let lag = ["redPhase", "greenPhase", "bluePhase"].map(|id| f64::from(fin(p.f(id)).clamp(-1000.0, 1000.0)));
    let loose = fin(p.f("rgbRandom")).clamp(0.0, 500.0) / 100.0 * fin(p.f("amplitude")).clamp(0.0, 5000.0) * px_scale * amount;
    let colored = split > 0.0 || amps != [1.0; 3] || lag != [0.0; 3] || loose > 0.0;
    let wander = |c: usize, at: f64| {
        let g = Gradient::new(fin(p.f("seed")).clamp(0.0, 1e9) as u32 ^ 0xc0105);
        let x = (at * f64::from(fin(p.f("rgbFreq")).clamp(0.0, 120.0))) as f32;
        [0.0, 1.0].map(|axis| (g.fbm(x, c as f32 * 41.7 + axis * 13.3 + 0.5, 2.2, 2.0, 0.5) * 1.6).clamp(-1.0, 1.0) * loose)
    };
    // One sample of colour `c` at time `at`: (offset, sine, cosine, 1 / zoom).
    let sample = |c: usize, at: f64| {
        let ps = pose(p, at + lag[c], px_scale);
        let mut o = ps.offset;
        if colored {
            let k = amps[c] * [1.0 + split, 1.0, 1.0 - split][c];
            let w = if loose > 0.0 { wander(c, at) } else { [0.0; 2] };
            o = [o[0] * k + w[0], o[1] * k + w[1]];
        }
        let (sn, cs) = ps.turn.sin_cos();
        (o, sn, cs, 1.0 / (ps.zoom * need).max(1e-3))
    };

    // The moments the shutter is open at (one without motion blur).
    let mut times = vec![t];
    if p.b("motionBlur") {
        let open = f64::from(fin(p.f("blurLength")).clamp(0.0, 400.0) / 100.0) / 30.0;
        if open > 0.0 {
            let at = |k: usize, n: usize| t + open * (k as f64 / (n - 1) as f64 - 0.5);
            let probe: Vec<Pose> = (0..5).map(|k| pose(p, at(k, 5), px_scale)).collect();
            let radius = wf.hypot(hf) / 2.0;
            let travel: f32 = probe
                .windows(2)
                .map(|q| {
                    (q[1].offset[0] - q[0].offset[0]).hypot(q[1].offset[1] - q[0].offset[1])
                        + ((q[1].turn - q[0].turn).abs() + (q[1].zoom - q[0].zoom).abs()) * radius
                })
                .sum();
            // One sample every 2 px of movement, at most 16.
            let n = ((travel / 2.0).ceil() as usize).min(16);
            if n > 1 {
                times = (0..n).map(|k| at(k, n)).collect();
            }
        }
    }
    // Each moment's sample per colour (green alone when the colours move together).
    let moves: Vec<[([f32; 2], f32, f32, f32); 3]> = times
        .iter()
        .map(|&at| if colored { [sample(0, at), sample(1, at), sample(2, at)] } else { [sample(1, at); 3] })
        .collect();
    if moves.iter().flatten().all(|&(o, sn, _, inv)| o == [0.0, 0.0] && sn == 0.0 && inv == 1.0) {
        return Ok(());
    }
    let e = p.e("edges");
    let edge = if e == 0 { Edge::Transparent } else { Edge::Repeat };
    let wrap = match e {
        2 => Wrap::Reflect,
        3 => Wrap::Tile,
        _ => Wrap::No,
    };
    let src = Padded::of(w, h, frame.pixels, edge);
    let each = 1.0 / moves.len() as f32;
    if let ([[(o, sn, cs, inv), ..]], Wrap::No, false) = (moves.as_slice(), wrap, colored) {
        // One place, no wrapping: the plain shake.
        let (o, sn, cs, inv) = (*o, *sn, *cs, *inv);
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let x = (i % w) as f32 + 0.5 - cx - o[0];
                let y = (y0 + i / w) as f32 + 0.5 - cy - o[1];
                *px = src.at(cx + (x * cs + y * sn) * inv, cy + (-x * sn + y * cs) * inv);
            }
        });
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            // Output point -> undo the move, the turn and the zoom about the centre.
            let read = |&(o, sn, cs, inv): &([f32; 2], f32, f32, f32)| {
                let x = (i % w) as f32 + 0.5 - cx - o[0];
                let y = (y0 + i / w) as f32 + 0.5 - cy - o[1];
                let (rx, ry) = ((x * cs + y * sn) * inv, (-x * sn + y * cs) * inv);
                src.at(wrap.fold(cx + rx, wf), wrap.fold(cy + ry, hf))
            };
            let mut out = [0.0f32; 4];
            for m in &moves {
                if colored {
                    let mut alpha = 0.0f32;
                    for c in 0..3 {
                        let q = read(&m[c]);
                        out[c] += q[c];
                        alpha = alpha.max(q[3]);
                    }
                    out[3] += alpha;
                } else {
                    let q = read(&m[0]);
                    for c in 0..4 {
                        out[c] += q[c];
                    }
                }
            }
            *px = out.map(|v| v * each);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
