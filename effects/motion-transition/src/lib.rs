//! # M_MotionTransition
//!
//! Transitions that move the layer away (*Transition Completion* 0 % untouched, 100 % gone;
//! key 100 → 0 % to bring a layer in). With `e` the eased progress:
//!
//! * **Card Flip**: the layer turns about its vertical centre line, in perspective (focal
//!   length = the frame diagonal), darkening as it turns, until it is edge-on (90°) and gone.
//!   Each output column is mapped back in closed form: a point `X` across the card shows at
//!   `x = X·cosθ·f / (f + X·sinθ)`, so `X = x·f / (f·cosθ − x·sinθ)`, and its height is scaled
//!   by `f / (f + X·sinθ)`.
//! * **Film Roll**: the picture slips up out of the gate like film off its sprockets, blurred
//!   along the roll by its speed (running sums down each column, any length at the same
//!   cost), with the black frame line between frames showing.
//! * **TV Channel Change**: the picture squeezes to a bright horizontal line, then to a dot, as
//!   an old set switching off, with static rising.
//! * **Strip Slide**: horizontal strips (*Strip Size*) slide off, alternately left and right,
//!   each a little later than the one above.
//! * **Parallax Strips**: vertical strips rise off at different random speeds.
//! * **Hyper Push** / **Hyper Pull**: the layer shoots away into the distance or rushes past
//!   the camera, with zoom blur.
//! * **Flutter Cut**: the layer flickers off and on, faster and more often off, until gone.
//! * **Swish 3D**: the layer swings away in 3D (swivels up to 100°, tilts 25°, slides right and
//!   recedes), seen through a camera with focal length = the frame diagonal, motion-blurred
//!   over the poses of the last moment and fading out at the end. Each pixel's ray from the
//!   camera is intersected with the layer's plane (closed form).
//!
//! **Every style**: *Direction* (move the layer away, or bring it on), *Slow In* / *Slow Out*
//! (100 % is the eased move, 0 % steady), *Amount* (how far it travels), *Blur* (motion blur).
//! *Wrap* fills what the movement uncovers with the picture again (Parallax Strips, Hyper
//! Push / Pull, Swish 3D). *Brightness* / *Mid Brightness* light the whole transition, and
//! each style has a few finishing settings of its own (card shadow, film glow, flicker and
//! shake, TV bars, colour stripes and jitter, lens distortion, swing scale and shear). The other settings are named for the style they belong to or say what
//! they do: angle of the strips, order and size of the sliding strips, turns, direction, slide
//! and shading of the card, frames and frame line of the film roll, spin, colour fringe, bright
//! boost and camera shake of the zooms, the 3D swing, flicker rate and flashes, and the TV's
//! static, rolling, tearing and ghost picture.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::sin_turns;
use majestic_core::noise::{hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, point, popup, slider};
use majestic_core::sample::{Edge, Padded, WRAPS, Wrap};
use majestic_core::transition::{PROGRESS, progress};
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const STYLES: &[&str] =
    &["Card Flip", "Film Roll", "TV Channel Change", "Strip Slide", "Parallax Strips", "Hyper Push", "Hyper Pull", "Flutter Cut", "Swish 3D", "Floating Strips"];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 0),
    slider("strip", "Strip Size", 80.0, 2.0, 5000.0, 10.0, 400.0, 1),
    slider("blur", "Blur %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("direction", "Direction", &["Move Off", "Move On"], 0),
    slider("slowIn", "Slow In %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("slowOut", "Slow Out %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("amount", "Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("wrap", "Wrap", WRAPS, 2),
    slider("angle", "Strip Angle", 0.0, -36000.0, 36000.0, -180.0, 180.0, 1),
    popup("order", "Slide Order", &["Top Down", "Bottom Up", "Random", "Center Out", "Edges In"], 0),
    popup("slideMode", "Slide Ways", &["Alternate", "Same Way"], 0),
    slider("sizeVary", "Strip Size Variation %", 0.0, 0.0, 90.0, 0.0, 90.0, 0),
    slider("speedVary", "Parallax Speed Variation %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("flipTurns", "Flip Turns", 0.25, 0.0, 100.0, 0.0, 2.0, 2),
    popup("flipDirection", "Flip Direction", &["Right Edge Back", "Left Edge Back", "Bottom Edge Back", "Top Edge Back"], 0),
    slider("flipShift", "Flip Slide %", 0.0, -1000.0, 1000.0, -100.0, 100.0, 0),
    slider("shadow", "Flip Shading %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("perspective", "Perspective", 1.0, 0.1, 10.0, 0.25, 4.0, 2),
    slider("rolls", "Film Frames Rolled", 1.0, 1.0, 100.0, 1.0, 10.0, 0),
    slider("frameLine", "Film Frame Line %", 10.0, 0.0, 100.0, 0.0, 30.0, 1),
    point("center", "Zoom Center", [0.5, 0.5]),
    slider("rotate", "Spin", 0.0, -36000.0, 36000.0, -360.0, 360.0, 1),
    slider("fringe", "Color Fringe %", 30.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("boost", "Bright Boost %", 30.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("camShake", "Camera Shake %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("swivel", "Swivel", 100.0, -36000.0, 36000.0, -180.0, 180.0, 1),
    slider("tilt", "Tilt", 25.0, -36000.0, 36000.0, -180.0, 180.0, 1),
    slider("shiftX", "Swing Shift X %", 30.0, -1000.0, 1000.0, -100.0, 100.0, 0),
    slider("shiftY", "Swing Shift Y %", 0.0, -1000.0, 1000.0, -100.0, 100.0, 0),
    slider("depth", "Swing Depth %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("flutterRate", "Flutter Rate", 24.0, 0.0, 1000.0, 1.0, 60.0, 1),
    popup("flash", "Flutter Flash", &["None", "Black", "White", "Negative"], 0),
    slider("tvStatic", "TV Static %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("tvRoll", "TV Vertical Roll %", 50.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("tvTear", "TV Horizontal Tear %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("tvGhost", "TV Ghost %", 40.0, 0.0, 200.0, 0.0, 100.0, 0),
    // 1.23.0
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("midBrightness", "Mid Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("swingScale", "Swing Scale %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("swingShear", "Swing Shear %", 0.0, -400.0, 400.0, -100.0, 100.0, 0),
    slider("lensDistort", "Zoom Lens Distortion %", 0.0, -400.0, 400.0, -100.0, 100.0, 0),
    slider("shakeRate", "Camera Shake Rate", 30.0, 0.0, 1000.0, 1.0, 60.0, 1),
    slider("boostThreshold", "Boost Threshold %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("darken", "Darken Darks %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("cardShadow", "Card Shadow Opacity %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("cardShadowSoft", "Card Shadow Softness %", 4.0, 0.0, 100.0, 0.0, 30.0, 1),
    slider("cardShadowX", "Card Shadow Shift X %", 3.0, -200.0, 200.0, -30.0, 30.0, 1),
    slider("cardShadowY", "Card Shadow Shift Y %", 3.0, -200.0, 200.0, -30.0, 30.0, 1),
    slider("filmGlow", "Film Glow %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("filmGlowWidth", "Film Glow Width %", 22.0, 0.0, 100.0, 0.0, 60.0, 1),
    slider("filmFlicker", "Film Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("filmShake", "Film Shake %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("stripStagger", "Strip Stagger %", 40.0, 0.0, 95.0, 0.0, 95.0, 0),
    slider("stripShift", "Strip Shift %", 0.0, -1000.0, 1000.0, -100.0, 100.0, 0),
    slider("tvBars", "TV Bars %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("tvStripes", "TV Color Stripes %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("tvJitter", "TV Jitter", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    // Added in 1.24.
    slider("floatCount", "Floating Strips: Count", 50.0, 1.0, 300.0, 1.0, 150.0, 0),
    slider("floatDepth", "Floating Strips: Depth", 2.0, 0.0, 10.0, 0.0, 5.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.motiontransition",
    name: "M_MotionTransition",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Moving transitions: card flip, film roll, TV channel change, strip slide, parallax strips, hyper push, hyper pull, flutter cut, swish 3D.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Cubic ease in-out.
pub fn ease(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (2.0 - 2.0 * p).powi(3) / 2.0 }
}

/// The speed curve: from steady (`slow` 0) to the cubic ease (`slow` 1), separately for the
/// first and second half (they meet in the middle whatever the two values).
pub fn curve(p: f32, slow_in: f32, slow_out: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    let k = if p < 0.5 { slow_in } else { slow_out };
    p + k * (ease(p) - p)
}

/// 1 until `from`, then a smooth fade to 0 at the end.
fn fade_from(p: f32, from: f32) -> f32 {
    let t = ((p - from) / (1.0 - from)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    draw(frame, p, time)?;
    let pct = |id: &str| (p.f(id).clamp(0.0, 1000.0) / 100.0) as f32;
    let (base, at_mid) = (pct("brightness"), pct("midBrightness"));
    let env = (progress(p.f("progress")) * std::f32::consts::PI).sin().max(0.0);
    let gain = base * (1.0 + (at_mid - 1.0) * env);
    if gain.is_finite() && gain != 1.0 {
        majestic_core::par::each(frame.pixels, |_, px| *px = [px[0] * gain, px[1] * gain, px[2] * gain, px[3]]);
    }
    Ok(())
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, d: f64, lo: f64, hi: f64| fin(p.f(id), d).clamp(lo, hi) as f32;
    let pct = |id: &str, d: f64, hi: f64| num(id, d, 0.0, hi) / 100.0;
    let mut pr = progress(p.f("progress"));
    if p.e("direction") == 1 {
        pr = 1.0 - pr;
    }
    if w == 0 || h == 0 || pr <= 0.0 {
        return Ok(());
    }
    if pr >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let style = p.e("style").min(STYLES.len() - 1);
    let blur = pct("blur", 100.0, 400.0);
    let strip = (fin(p.f("strip"), 80.0).clamp(2.0, 1e6) as f32 * s).max(1.0);
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let time = fin(time, 0.0).clamp(-1e9, 1e9);
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    let (slow_in, slow_out) = (pct("slowIn", 100.0, 100.0), pct("slowOut", 100.0, 100.0));
    let e = curve(pr, slow_in, slow_out);
    let before = |d: f32| curve(pr - d, slow_in, slow_out);
    let amount = pct("amount", 100.0, 400.0);
    // Only these styles read past the frame.
    let wrap = if matches!(style, 4 | 5 | 6 | 8) { Wrap::from_index(p.e("wrap").min(2)) } else { Wrap::No };
    // Something of the picture may be left near the end when it does not travel the whole way
    // or wraps around: fade it out then.
    let leftover = if amount < 1.0 || wrap != Wrap::No { fade_from(pr, 0.6) } else { 1.0 };
    let angle = num("angle", 0.0, -36000.0, 36000.0).to_radians();
    let (asn, acs) = angle.sin_cos();
    let rotate = num("rotate", 0.0, -36000.0, 36000.0).to_radians();
    let fringe = pct("fringe", 30.0, 400.0);
    let diag = (wf * wf + hf * hf).sqrt();
    let focal = diag / num("perspective", 1.0, 0.1, 10.0);
    // Strength of the passing disturbances: nothing at the ends, full half way.
    let mid = (pr * std::f32::consts::PI).sin().max(0.0);

    if style == 9 {
        let size = [(strip * 4.0).min(wf * 0.5), (strip * 1.2).min(hf * 0.25)];
        let travel = [acs, asn].map(|d| d * wf * 0.6 * amount);
        let f = Floating {
            count: num("floatCount", 50.0, 1.0, 300.0) as u32,
            depth: num("floatDepth", 2.0, 0.0, 10.0),
            size,
            travel,
            vary: pct("speedVary", 100.0, 200.0),
            blur: blur.min(2.0),
            seed,
        };
        f.draw(frame.pixels, w, h, e, before(0.02), pr);
        return Ok(());
    }
    if style == 7 {
        // Flutter cut: on/off flicker, more often off as it goes.
        let rate = f64::from(num("flutterRate", 24.0, 0.0, 1000.0));
        let slot = (time * rate).floor() as i64 as u32;
        let off = unit(hash2(slot, 0xf1, seed)) < pr * pr * 1.2 + pr * 0.2;
        let flash = p.e("flash");
        if off && flash > 0 && unit(hash2(slot, 0xf2, seed)) > pr {
            majestic_core::par::each(frame.pixels, |_, px| {
                let a = px[3];
                *px = match flash {
                    1 => [0.0, 0.0, 0.0, a],
                    2 => [a, a, a, a],
                    _ => [(a - px[0]).max(0.0), (a - px[1]).max(0.0), (a - px[2]).max(0.0), a],
                };
            });
        } else {
            let k = if off { 0.0 } else { 1.0 - pr * 0.3 };
            majestic_core::par::each(frame.pixels, |_, px| *px = px.map(|v| v * k));
        }
        return Ok(());
    }
    if style == 1 {
        let rolls = num("rolls", 1.0, 1.0, 100.0).round();
        let line = pct("frameLine", 10.0, 100.0);
        film_roll(frame.pixels, w, h, e, before(0.02), blur, line, rolls);
        let flick = pct("filmFlicker", 0.0, 100.0);
        let shake = pct("filmShake", 0.0, 400.0) * hf * 0.03 * mid;
        let tick = (time * 24.0).floor() as i64 as u32;
        let jump = |k: u32| (unit(hash2(tick, k, seed)) - 0.5) * 2.0;
        film_finish(
            frame.pixels,
            w,
            h,
            pct("filmGlow", 0.0, 1000.0) * mid,
            pct("filmGlowWidth", 22.0, 100.0) * wf,
            1.0 + jump(0xf11c) * flick * 0.5 * (mid * 4.0).min(1.0),
            [(jump(0x5a) * shake * 0.5).round() as isize, (jump(0x5b) * shake).round() as isize],
        );
        return Ok(());
    }
    let src = Padded::of(w, h, frame.pixels, if wrap == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    // Only the styles that wrap read past the frame through this.
    // Most samples are inside the frame: they skip the fold (a library call on some processors).
    // ([`Wrap::fold`] with the floor done in integers.)
    let fold = |v: f32, n: f32| {
        if (v >= 0.0 && v <= n) || wrap == Wrap::No {
            return v;
        }
        let period = if wrap == Wrap::Tile { n } else { 2.0 * n };
        let turns = v / period;
        let whole = turns as i32 as f32;
        let u = v - if whole > turns { whole - 1.0 } else { whole } * period;
        if wrap == Wrap::Reflect && u > n { period - u } else { u }
    };
    let at = |x: f32, y: f32| src.at(fold(x, wf), fold(y, hf));
    // Motion-blur samples along the way: (offset fraction, weight).
    let speed_blur = |v: f32| ((v * blur / 3.0).ceil() as usize).clamp(1, 16);

    // Swish 3D: the poses to average (the last moment's motion).
    let swing = Swing {
        swivel: num("swivel", 100.0, -36000.0, 36000.0).to_radians() * amount,
        tilt: num("tilt", 25.0, -36000.0, 36000.0).to_radians() * amount,
        roll: rotate * amount,
        shift: [num("shiftX", 30.0, -1000.0, 1000.0) / 100.0 * wf * amount, num("shiftY", 0.0, -1000.0, 1000.0) / 100.0 * hf * amount],
        depth: pct("depth", 100.0, 1000.0) * diag * 1.5 * amount,
    };
    // Each with its plane's normal.
    let poses: Vec<(Pose, [f32; 3])> = if style == 8 {
        let e0 = before(0.05);
        let n = speed_blur((e - e0) * diag * 0.5).min(5);
        (0..n).map(|k| Pose::swung(e0 + (e - e0) * (k as f32 + 1.0) / n as f32, &swing)).map(|p| (p, p.normal())).collect()
    } else {
        vec![]
    };
    let swish_fade = fade_from(pr, 0.6);

    // Card flip: the angle and the card's slide are the same for every pixel.
    let turns = num("flipTurns", 0.25, 0.0, 100.0);
    let dir = p.e("flipDirection").min(3);
    let upright = dir >= 2;
    let (flip_sin, flip_cos) = (e * turns * std::f32::consts::TAU * amount).sin_cos();
    let flip_sin = if dir % 2 == 1 { -flip_sin } else { flip_sin };
    let flip_shift = num("flipShift", 0.0, -1000.0, 1000.0) / 100.0 * e * if upright { hf } else { wf } * if dir % 2 == 1 { 1.0 } else { -1.0 };
    let shadow = pct("shadow", 60.0, 100.0);
    // A card that does not end edge-on fades out instead.
    let edge_on = ((turns * amount * 4.0).round() as i64).rem_euclid(2) == 1 && (turns * amount * 4.0).fract().abs() < 1e-3;
    let flip_fade = if edge_on { 1.0 } else { fade_from(pr, 0.75) };

    // TV channel change.
    let tv_static = pct("tvStatic", 100.0, 400.0);
    let tv_roll = pct("tvRoll", 50.0, 1000.0) * hf * pr * 1.5;
    let tv_tear = pct("tvTear", 50.0, 400.0) * wf * 0.08 * mid;
    let tv_ghost = pct("tvGhost", 40.0, 200.0) * mid;
    let frame_no = (time * 30.0).floor() as i64 as u32;
    let tv_bars = pct("tvBars", 0.0, 400.0) * mid;
    let tv_stripes = pct("tvStripes", 0.0, 400.0) * mid;
    let tv_jitter = num("tvJitter", 0.0, 0.0, 1000.0) * s * mid;

    // Strips: `u` runs along them, `v` across, both measured from one corner of the turned frame.
    let along = (wf * acs).abs() + (hf * asn).abs();
    let across = (wf * asn).abs() + (hf * acs).abs();
    let order = p.e("order").min(4);
    let vary = pct("sizeVary", 0.0, 90.0);
    let same_way = p.e("slideMode") == 1;
    let stagger = pct("stripStagger", 40.0, 95.0).min(0.95);
    let strip_shift = num("stripShift", 0.0, -1000.0, 1000.0) / 100.0 * strip;
    let speed_vary = pct("speedVary", 100.0, 200.0);
    let parallax_fade = fade_from(pr, 0.85);

    // Hyper push / pull.
    let centre = p.point("center", [w as f64, h as f64]);
    let (hx, hy) = (centre[0] as f32, centre[1] as f32);
    let boost = pct("boost", 30.0, 400.0) * mid;
    let jolt = pct("camShake", 0.0, 400.0) * diag * 0.03 * mid;
    let shake_no = (time * f64::from(num("shakeRate", 30.0, 0.0, 1000.0))).floor() as i64 as u32;
    let jolt = [
        (unit(hash2(shake_no, 0x51, seed)) - 0.5) * 2.0 * jolt,
        (unit(hash2(shake_no, 0x52, seed)) - 0.5) * 2.0 * jolt,
    ];
    let threshold = pct("boostThreshold", 50.0, 100.0);
    let darken = pct("darken", 0.0, 400.0) * mid;
    let lens = num("lensDistort", 0.0, -400.0, 400.0) / 100.0 * 1.2 * mid / (diag * diag);
    let swing_scale = 1.0 + (pct("swingScale", 100.0, 1000.0).max(0.01) - 1.0) * e * amount.min(1.0);
    let shear = num("swingShear", 0.0, -400.0, 400.0) / 100.0 * e * amount;
    // The taps of the zoom: (sin, cos) over the scale, along the motion since a moment ago.
    let zoom: Vec<(f32, f32)> = if style == 5 || style == 6 {
        let sc = if style == 5 { (1.0 - e * 0.98 * amount).max(0.02) } else { 1.0 + e * e * 12.0 * amount };
        let vel = if style == 5 { 0.98 } else { 24.0 * e } * 0.05 * blur * amount;
        let spin = (e - before(0.03)) * rotate * blur;
        let n = speed_blur((vel * 20.0).max(spin.abs() * diag * 0.25));
        (0..n)
            .map(|k| {
                let t = (k as f32 + 0.5) / n as f32 - 0.5;
                let (sn, cs) = (rotate * e + spin * t).sin_cos();
                let near = 1.0 / (sc * (1.0 + vel * t));
                (near * sn, near * cs)
            })
            .collect()
    } else {
        vec![]
    };
    let zoom_fade = if style == 6 { fade_from(pr, 0.5) } else { leftover };

    if style == 0 {
        // Its own loop: the default style stays as fast as it can.
        let card = Card { sin: flip_sin, cos: flip_cos, f: focal, centre: [cx, cy], upright, slide: flip_shift, shadow, fade: flip_fade };
        card.draw(frame.pixels, w, &src);
        let opacity = pct("cardShadow", 0.0, 100.0);
        if opacity > 0.0 {
            let shift = [num("cardShadowX", 3.0, -200.0, 200.0) / 100.0 * wf, num("cardShadowY", 3.0, -200.0, 200.0) / 100.0 * hf];
            card_shadow(frame.pixels, w, h, opacity, pct("cardShadowSoft", 4.0, 100.0) * wf * 0.5, shift.map(|v| (v * e).round() as isize));
        }
        return Ok(());
    }
    // Strip Slide and Parallax Strips: how far strip `row` (or `col`) has gone, how far it moved
    // just now, and the blur samples that takes. The same all along a strip.
    let slide = |row: f32| {
        let d = (row * strip / across).clamp(0.0, 1.0);
        let d = match order {
            1 => 1.0 - d,
            2 => unit(hash2(row as i32 as u32, 0x0d, seed)),
            3 => (2.0 * d - 1.0).abs(),
            4 => 1.0 - (2.0 * d - 1.0).abs(),
            _ => d,
        };
        let t = ((pr - d * stagger) / (1.0 - stagger)).clamp(0.0, 1.0);
        let way = if same_way || (row as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
        let reach = along * 1.05 * way * amount;
        let off = curve(t, slow_in, slow_out) * reach;
        let moved = off - curve(t - 0.03, slow_in, slow_out) * reach;
        let n = speed_blur(moved.abs()).min(8);
        (off, moved, n)
    };
    let parallax = |col: f32| {
        let sp = 1.0 + speed_vary * (0.8 * unit(hash2(col as i32 as u32, 0x9a, seed)) - 0.4);
        let reach = across * 1.6 * amount;
        let off = (e * sp).clamp(0.0, 1.0).powf(1.5) * reach;
        let moved = off - (before(0.02) * sp).clamp(0.0, 1.0).powf(1.5) * reach;
        let n = speed_blur(moved.abs()).min(8);
        (off, moved, n)
    };
    let strip_motion = |k: f32| if style == 3 { slide(k) } else { parallax(k) };
    let strips: Vec<(f32, f32, usize)> = match style {
        3 | 4 => (0..(along.max(across) / strip).ceil().clamp(0.0, 10_000.0) as usize + 2).map(|k| strip_motion(k as f32)).collect(),
        _ => vec![],
    };
    let strip_at = |k: f32| if k >= 0.0 && let Some(s) = strips.get(k as usize) { *s } else { strip_motion(k) };
    let draw = |px: usize, py: usize, o: &mut Px| {
            let i = py * w + px;
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let (dx, dy) = (x - cx, y - cy);
            let px: Px = match style {
                2 => {
                    // Squeeze to a line (first 60 %), then to a dot, while the set loses hold.
                    let sy = (1.0 - (pr / 0.6).min(1.0)).max(0.004);
                    let sx = if pr < 0.6 { 1.0 } else { (1.0 - (pr - 0.6) / 0.4).max(0.002) };
                    let (mut qx, mut qy) = (cx + dx / sx, cy + dy / sy);
                    if (0.0..=hf).contains(&qy) {
                        qy = (qy + tv_roll).rem_euclid(hf);
                        if tv_tear > 0.0 {
                            let row = (y / (6.0 * s)).floor() as i64 as u32;
                            let n = unit(hash2(row, frame_no, seed ^ 0x7ea4)) - 0.5;
                            qx += tv_tear * (n * n * n * 8.0 + 0.3 * sin_turns(y / hf * 3.0 + pr * 5.0));
                        }
                        if tv_jitter > 0.0 {
                            qx += tv_jitter * (unit(hash2((y / s.max(1.0)) as u32, frame_no, seed ^ 0x717)) - 0.5) * 2.0;
                        }
                    }
                    let mut q = src.at(qx, qy);
                    if tv_ghost > 0.0 {
                        let g = src.at(qx - wf * 0.06, qy);
                        for c in 0..4 {
                            q[c] = (q[c] + g[c] * tv_ghost * 0.5) / (1.0 + tv_ghost * 0.5);
                        }
                    }
                    let glow = 1.0 + 2.0 * (pr / 0.6).min(1.0);
                    let n = (unit(hash2(i as u32, (pr * 997.0) as u32, seed)) - 0.5) * pr * tv_static;
                    let mut out = [(q[0] * glow + n * q[3]).max(0.0), (q[1] * glow + n * q[3]).max(0.0), (q[2] * glow + n * q[3]).max(0.0), q[3]];
                    if tv_bars > 0.0 || tv_stripes > 0.0 {
                        let bar = 1.0 + tv_bars * 0.6 * sin_turns(y / hf * 2.0 - pr * 7.0);
                        for (c, v) in out.iter_mut().take(3).enumerate() {
                            let stripe = tv_stripes * 0.4 * sin_turns(y / hf * 9.0 + pr * 4.0 + c as f32 / 3.0);
                            *v = (*v * bar + stripe * q[3]).max(0.0);
                        }
                    }
                    out
                }
                3 => {
                    let v = -dx * asn + dy * acs + across / 2.0 + strip_shift;
                    let mut row = (v / strip).floor();
                    if vary > 0.0 {
                        let edge = |k: f32| (k + (unit(hash2(k as i32 as u32, 0x3e, seed)) - 0.5) * vary) * strip;
                        if v < edge(row) {
                            row -= 1.0;
                        } else if v >= edge(row + 1.0) {
                            row += 1.0;
                        }
                    }
                    let (off, moved, n) = strip_at(row);
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let back = off - moved * blur.min(2.0) * 0.5 * k as f32 / n as f32;
                        let q = src.at(x - back * acs, y - back * asn);
                        for c in 0..4 {
                            acc[c] += q[c];
                        }
                    }
                    let fade = if amount < 1.0 { fade_from(pr, 0.8) } else { 1.0 };
                    acc.map(|v| v / n as f32 * fade)
                }
                4 => {
                    let u = dx * acs + dy * asn + along / 2.0;
                    let col = (u / strip).floor();
                    let (off, moved, n) = strip_at(col);
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let back = off - moved * blur.min(2.0) * 0.5 * k as f32 / n as f32;
                        let q = at(x - back * asn, y + back * acs);
                        for c in 0..4 {
                            acc[c] += q[c];
                        }
                    }
                    acc.map(|v| v / n as f32 * parallax_fade)
                }
                8 => {
                    let mut acc = [0.0f32; 4];
                    for (pose, n) in &poses {
                        if let Some((a, b, shade)) = pose.map_fast(*n, dx, dy, focal) {
                            let (a, b) = if swing_scale == 1.0 && shear == 0.0 { (a, b) } else { ((a - shear * b) / swing_scale, b / swing_scale) };
                            let q = at(cx + a, cy + b);
                            acc = [acc[0] + q[0] * shade, acc[1] + q[1] * shade, acc[2] + q[2] * shade, acc[3] + q[3]];
                        }
                    }
                    let k = swish_fade / poses.len().max(1) as f32;
                    acc.map(|v| v * k)
                }
                _ => {
                    // Push: shrink to nothing; Pull: grow past the camera.
                    let (mut rx, mut ry) = (x - hx + jolt[0], y - hy + jolt[1]);
                    if lens != 0.0 {
                        let bend = (1.0 + lens * (rx * rx + ry * ry)).max(0.05);
                        (rx, ry) = (rx * bend, ry * bend);
                    }
                    let mut acc = [0.0f32; 4];
                    for &(sn, cs) in &zoom {
                        let (qx, qy) = (rx * cs + ry * sn, ry * cs - rx * sn);
                        let q = at(hx + qx, hy + qy);
                        for c in 0..4 {
                            acc[c] += q[c];
                        }
                    }
                    let k = zoom_fade / zoom.len().max(1) as f32;
                    let mut q = acc.map(|v| v * k);
                    if (boost > 0.0 || darken > 0.0) && q[3] > 1e-6 {
                        let l = (0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2]) / q[3];
                        let gain = (1.0 + boost * 4.0 * (l - threshold).max(0.0)) * (1.0 - darken * 2.0 * (threshold - l).max(0.0)).max(0.0);
                        for v in q.iter_mut().take(3) {
                            *v *= gain;
                        }
                    }
                    q
                }
            };
            *o = px.map(|v| if v.is_finite() { v } else { 0.0 });
    };
    majestic_core::par::tiles(frame.pixels, w, draw);
    // The colour fringe: red and blue scaled about the centre of the movement, once, after the
    // blur (the same picture as fringing every blur sample, a third of the samples).
    let k = fringe * 0.08 * mid;
    if k > 0.0 && (style == 5 || style == 6) {
        colour_fringe(frame.pixels, w, h, [hx, hy], 1.0 - k, 1.0 + k);
    }
    if k > 0.0 && style == 8
        && let Some((pose, _)) = poses.last() {
            let near = focal / (focal + pose.c[2]).max(focal * 0.05);
            colour_fringe(frame.pixels, w, h, [cx + pose.c[0] * near, cy + pose.c[1] * near], 1.0 + k, 1.0 - k);
        }
    Ok(())
}

/// Rectangles cut from the picture float off at their own depths while the picture fades
/// behind them.
struct Floating {
    count: u32,
    depth: f32,
    size: [f32; 2],
    travel: [f32; 2],
    vary: f32,
    blur: f32,
    seed: u32,
}

impl Floating {
    fn draw(&self, pixels: &mut [Px], w: usize, h: usize, e: f32, e_before: f32, pr: f32) {
        let copy = majestic_core::par::to_vec(pixels);
        let src = Padded::of(w, h, &copy, Edge::Transparent);
        let (wf, hf) = (w as f32, h as f32);
        let behind = 1.0 - fade_from_start(pr / 0.7);
        let alpha = (pr * 8.0).min(1.0) * (1.0 - fade_from_start((pr - 0.6) / 0.4));
        // Where each strip is: its home, its size now and how far it has gone; far ones first.
        let mut strips: Vec<[f32; 7]> = (0..self.count)
            .map(|k| {
                let r = |salt: u32| unit(hash2(k, salt, self.seed));
                let z = r(0xf0) * self.depth;
                let near = 1.0 + z * 0.35;
                let go = near * (1.0 + self.vary * (r(0xf1) - 0.5));
                let grow = 1.0 + e * z * 0.3;
                let wide = self.size[0] * (0.6 + 0.8 * r(0xf2)) * grow;
                let tall = self.size[1] * (0.6 + 0.8 * r(0xf3)) * grow;
                let moved = [(e - e_before) * self.travel[0] * go, (e - e_before) * self.travel[1] * go];
                [r(0xf4) * wf, r(0xf5) * hf, wide, tall, go, grow, moved[0].hypot(moved[1])]
            })
            .collect();
        strips.sort_by(|a, b| a[5].total_cmp(&b[5]));
        majestic_core::par::rows(pixels, w, |y0, rows| {
            for (y, line) in rows.chunks_exact_mut(w).enumerate() {
                let fy = (y0 + y) as f32 + 0.5;
                for p in line.iter_mut() {
                    *p = p.map(|v| v * behind);
                }
                for &[hx, hy, wide, tall, go, grow, speed] in &strips {
                    let off = [e * self.travel[0] * go, e * self.travel[1] * go];
                    let (cx, cy) = (hx + off[0], hy + off[1]);
                    if (fy - cy).abs() > tall / 2.0 {
                        continue;
                    }
                    let (a, b) = ((cx - wide / 2.0).max(0.0) as usize, (cx + wide / 2.0).clamp(0.0, wf) as usize);
                    let n = ((speed * self.blur / 3.0).ceil() as usize).clamp(1, 6);
                    let back = [(e - e_before) * self.travel[0] * go, (e - e_before) * self.travel[1] * go].map(|v| v * self.blur * 0.5);
                    for (x, p) in line.iter_mut().enumerate().take(b).skip(a) {
                        let dx = x as f32 + 0.5 - cx;
                        let mut q = [0.0f32; 4];
                        for i in 0..n {
                            let t = i as f32 / n as f32;
                            let s = src.at(hx + (dx + back[0] * t) / grow, hy + (fy - cy + back[1] * t) / grow);
                            for c in 0..4 {
                                q[c] += s[c];
                            }
                        }
                        let q = q.map(|v| v * alpha / n as f32);
                        for c in 0..4 {
                            p[c] = q[c] + p[c] * (1.0 - q[3].min(1.0));
                        }
                    }
                }
            }
        });
    }
}

fn fade_from_start(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Red read `red` times as far from `c`, blue `blue` times.
fn colour_fringe(px: &mut [Px], w: usize, h: usize, c: [f32; 2], red: f32, blue: f32) {
    let src = Padded::of(w, h, px, Edge::Repeat);
    majestic_core::par::rows(px, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (dx, dy) = ((i % w) as f32 + 0.5 - c[0], (y0 + i / w) as f32 + 0.5 - c[1]);
            o[0] = src.at(c[0] + dx * red, c[1] + dy * red)[0];
            o[2] = src.at(c[0] + dx * blue, c[1] + dy * blue)[2];
        }
    });
}

/// A black shadow of the card, moved by `shift` px and softened, laid under it.
fn card_shadow(px: &mut [Px], w: usize, h: usize, opacity: f32, soft: f32, shift: [isize; 2]) {
    let mut a = vec![0.0f32; w * h];
    majestic_core::par::each(&mut a, |i, v| {
        let (x, y) = ((i % w) as isize - shift[0], (i / w) as isize - shift[1]);
        if (0..w as isize).contains(&x) && (0..h as isize).contains(&y) {
            *v = px[y as usize * w + x as usize][3];
        }
    });
    majestic_core::blur::gaussian1(&mut a, w, h, f64::from(soft) / 2.0, f64::from(soft) / 2.0);
    majestic_core::par::each(px, |i, p| p[3] += a[i] * opacity * (1.0 - p[3]).max(0.0));
}

/// The film's glow around its brights, its flicker (`gain`) and its shake (`jump` px).
fn film_finish(px: &mut [Px], w: usize, h: usize, glow: f32, width: f32, gain: f32, jump: [isize; 2]) {
    if glow > 0.0 {
        // Glow is soft: a quarter-size copy is enough.
        let (half, hw, hh) = majestic_core::stylize::halve(px, w, h);
        let (mut small, sw, sh) = majestic_core::stylize::halve(&half, hw, hh);
        for v in &mut small {
            let l = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
            let k = (l - 0.5).max(0.0) * 2.0 / l.max(1e-6);
            *v = [v[0] * k, v[1] * k, v[2] * k, 0.0];
        }
        let mut img = majestic_core::Image { width: sw, height: sh, data: small };
        let sigma = f64::from(width) / 16.0;
        majestic_core::blur::gaussian(&mut img, sigma, sigma);
        let src = Padded::new(&img, Edge::Repeat);
        majestic_core::par::each(px, |i, p| {
            let g = src.at(((i % w) as f32 + 0.5) / 4.0, ((i / w) as f32 + 0.5) / 4.0);
            for c in 0..3 {
                p[c] += g[c] * glow;
            }
        });
    }
    if gain != 1.0 {
        majestic_core::par::each(px, |_, p| *p = [p[0] * gain, p[1] * gain, p[2] * gain, p[3]]);
    }
    if jump != [0, 0] {
        let src = majestic_core::par::to_vec(px);
        majestic_core::par::each(px, |i, p| {
            let x = ((i % w) as isize + jump[0]).clamp(0, w as isize - 1) as usize;
            let y = ((i / w) as isize + jump[1]).clamp(0, h as isize - 1) as usize;
            *p = src[y * w + x];
        });
    }
}

/// Card Flip's turned card.
struct Card {
    sin: f32,
    cos: f32,
    f: f32,
    centre: [f32; 2],
    /// Turning about the horizontal centre line instead of the vertical one.
    upright: bool,
    slide: f32,
    shadow: f32,
    fade: f32,
}

impl Card {
    fn draw(&self, pixels: &mut [Px], w: usize, plain: &Padded) {
        let Card { sin: sn, cos: cs, f, centre: [cx, cy], upright, slide, shadow, fade } = *self;
        let shade = (1.0 - shadow * sn.abs()) * fade;
        let half = if upright { cy } else { cx };
        majestic_core::par::rows(pixels, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
                // `a` runs across the turning axis, `b` along it.
                let (a, b) = if upright { (dy - slide, dx) } else { (dx - slide, dy) };
                let den = f * cs - a * sn;
                let xs = if den.abs() <= 1e-3 { f32::MAX } else { a * f / den };
                *o = if xs.abs() > half || f + xs * sn <= 1e-3 {
                    [0.0; 4]
                } else {
                    let qb = b / (f / (f + xs * sn));
                    let q = if upright { plain.at(cx + qb, cy + xs) } else { plain.at(cx + xs, cy + qb) };
                    [q[0] * shade, q[1] * shade, q[2] * shade, q[3] * fade].map(|v| if v.is_finite() { v } else { 0.0 })
                };
            }
        });
    }
}

/// How far the Swish 3D layer has moved by the end: angles in radians, lengths in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Swing {
    pub swivel: f32,
    pub tilt: f32,
    pub roll: f32,
    pub shift: [f32; 2],
    pub depth: f32,
}

/// The layer's plane in 3D: its centre and its x and y axes, camera at (0, 0, −f) looking
/// down +z through the frame (z = 0).
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub c: [f32; 3],
    pub u: [f32; 3],
    pub v: [f32; 3],
}

impl Pose {
    /// The default Swish 3D pose at eased progress `e`: swivel (about y) up to 100°, tilt
    /// (about x) 25°, slide right 30 % of the width and recede 1.5 diagonals.
    pub fn swish(e: f32, w: f32, diag: f32) -> Pose {
        let s = Swing { swivel: 100f32.to_radians(), tilt: 25f32.to_radians(), roll: 0.0, shift: [w * 0.3, 0.0], depth: diag * 1.5 };
        Pose::swung(e, &s)
    }

    /// The pose a part `e` of the way through the movement `s`.
    pub fn swung(e: f32, s: &Swing) -> Pose {
        let (st, ct) = (e * s.swivel).sin_cos();
        let (sp, cp) = (e * s.tilt).sin_cos();
        let (sr, cr) = (e * s.roll).sin_cos();
        let turn = |a: [f32; 3]| [a[0] * cr - a[1] * sr, a[0] * sr + a[1] * cr, a[2]];
        Pose { c: [e * s.shift[0], e * s.shift[1], e * s.depth], u: turn([ct, st * sp, -st * cp]), v: turn([0.0, cp, sp]) }
    }

    /// The layer point (from its centre) seen at frame point (`sx`, `sy`) (from the frame
    /// centre), and how lit it is (darker as it turns edge-on); `None` past the horizon.
    pub fn map(&self, sx: f32, sy: f32, f: f32) -> Option<(f32, f32, f32)> {
        let (u, v) = (self.u, self.v);
        let n = self.normal();
        let d = [sx, sy, f];
        let den = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
        if den.abs() < 1e-6 {
            return None;
        }
        let oc = [self.c[0], self.c[1], self.c[2] + f];
        let t = (n[0] * oc[0] + n[1] * oc[1] + n[2] * oc[2]) / den;
        if t <= 0.0 {
            return None;
        }
        let hc = [t * d[0] - self.c[0], t * d[1] - self.c[1], t * d[2] - f - self.c[2]];
        let a = u[0] * hc[0] + u[1] * hc[1] + u[2] * hc[2];
        let b = v[0] * hc[0] + v[1] * hc[1] + v[2] * hc[2];
        Some((a, b, 0.5 + 0.5 * n[2].abs()))
    }
}

impl Pose {
    /// [`Pose::map`] with the plane's normal and the constant terms worked out once per call
    /// site: the same result, a third of the arithmetic (every term is linear in the ray).
    #[inline(always)]
    pub fn map_fast(&self, n: [f32; 3], sx: f32, sy: f32, f: f32) -> Option<(f32, f32, f32)> {
        let (u, v, c) = (self.u, self.v, self.c);
        let den = n[0] * sx + n[1] * sy + n[2] * f;
        let k = n[0] * c[0] + n[1] * c[1] + n[2] * (c[2] + f);
        if den.abs() < 1e-6 || k / den <= 0.0 {
            return None;
        }
        let t = k / den;
        let oc = [c[0], c[1], c[2] + f];
        let a = t * (u[0] * sx + u[1] * sy + u[2] * f) - (u[0] * oc[0] + u[1] * oc[1] + u[2] * oc[2]);
        let b = t * (v[0] * sx + v[1] * sy + v[2] * f) - (v[0] * oc[0] + v[1] * oc[1] + v[2] * oc[2]);
        Some((a, b, 0.5 + 0.5 * n[2].abs()))
    }

    /// `u × v`.
    #[inline(always)]
    pub fn normal(&self) -> [f32; 3] {
        let (u, v) = (self.u, self.v);
        [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    }
}

/// Film Roll: the frame slides up by `e` of `rolls` frames-plus-bars (`line` = bar height as a
/// part of the frame) and is box-blurred along the roll
/// by its speed (from `e` and the eased progress a moment earlier, `e_before`). Each column
/// of the film strip (the frame, then a black frame line 10 % tall, then nothing) is summed
/// once; every output pixel is then a difference of two running sums.
#[allow(clippy::too_many_arguments)]
pub fn film_roll(px: &mut [Px], w: usize, h: usize, e: f32, e_before: f32, blur: f32, line: f32, rolls: f32) {
    let hf = h as f32;
    let bar = (hf * line).ceil() as usize;
    let len = h + bar;
    let off = e * (len as f32) * rolls;
    let vel = ((e - e_before) / 0.02 * hf * 0.08 * blur * rolls).max(1.0);
    let end = f64::from(rolls) * len as f64;
    // Each column is worked out as a row of a transposed buffer, then transposed back.
    let mut cols = vec![[0.0f32; 4]; w * h];
    majestic_core::par::rows(&mut cols, h, |x0, band| {
        let mut sum = vec![[0.0f64; 4]; len + 1];
        for (i, col) in band.chunks_exact_mut(h).enumerate() {
            let x = x0 + i;
            let mut acc = [0.0f64; 4];
            for j in 0..len {
                let v = if j < h { px.get(j * w + x).copied().unwrap_or([0.0; 4]) } else { [0.0, 0.0, 0.0, 1.0] };
                for c in 0..4 {
                    acc[c] += f64::from(v[c]);
                }
                sum[j + 1] = acc;
            }
            let integral = |t: f64| -> [f64; 4] {
                if t.is_nan() || t <= 0.0 {
                    return [0.0; 4];
                }
                // The film repeats for `rolls` frames, then ends.
                let t = t.min(end);
                let whole = (t / len as f64).floor();
                let t = t - whole * len as f64;
                let j = (t as usize).min(len - 1);
                let f = t - j as f64;
                [0, 1, 2, 3].map(|c| whole * sum[len][c] + sum[j][c] + f * (sum[j + 1][c] - sum[j][c]))
            };
            for (y, o) in col.iter_mut().enumerate() {
                let centre = y as f64 + 0.5 + f64::from(off);
                let (a, b) = (centre - f64::from(vel) / 2.0, centre + f64::from(vel) / 2.0);
                let (ia, ib) = (integral(a), integral(b));
                *o = [0, 1, 2, 3].map(|c| ((ib[c] - ia[c]) / (b - a)) as f32);
            }
        }
    });
    majestic_core::par::each(px, |i, p| *p = cols[(i % w) * h + i / w].map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 }));
}

#[cfg(test)]
mod tests;
