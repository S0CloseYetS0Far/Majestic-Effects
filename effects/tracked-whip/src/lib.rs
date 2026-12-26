//! # M_TrackedWhip
//!
//! A whip pan that follows the shot's own camera move, so the cut feels like one continuous
//! whip. The motion is tracked by optical flow (`majestic_core::flow`) between the layer's
//! frame *Track Frames* earlier and the current one (or the *Track Layer*, for example the
//! clean plate or the clip under an adjustment layer); the average vector of the moving
//! picture gives the whip's direction, and, with *Match Speed*, its distance scales with how
//! fast the picture already moves. Then the layer whips off as M_SwishPan does (*Transition
//! Completion*, *Blur*, *Easing*, *RGB Split*), the direction held from where the transition
//! starts so it doesn't wander. M_SwishPan's other controls are here too (Transition, Slow In /
//! Out, Edges, Rotate, Scale, Brightness, Blur Angle), and *Angle Offset* turns the whip away
//! from the tracked direction.
//!
//! Native helper only: it reads the layer at other times. (A planar tracker like Mocha follows
//! a surface; this follows the whole picture's dominant motion, which is what a whip matches.)

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::borrow::Cow;

use majestic_core::cut;
use majestic_core::flow::{Pair, Settings};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, layer, point, popup, slider, with};
use majestic_core::sample::WRAPS;
use majestic_core::stylize::halve;
use majestic_core::time::TimeHost;
use majestic_core::transition::PROGRESS;
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    slider("trackFrames", "Track Frames", 2.0, 1.0, 30.0, 1.0, 10.0, 0),
    layer("trackLayer", "Track Layer"),
    checkbox("matchSpeed", "Match Speed", true),
    slider("distance", "Distance %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("blur", "Blur %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    popup("easing", "Easing", &["Whip", "Accelerate", "Linear", "Bounce", "Snap"], 3),
    slider("rgbSplit", "RGB Split %", 0.0, 0.0, 100.0, 0.0, 50.0, 0),
    popup("transition", "Transition", &["Whip Off", "Whip On"], 0),
    slider("slowIn", "Slow In %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("slowOut", "Slow Out %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("edges", "Edges", WRAPS, 0),
    point("center", "Center", [0.5, 0.5]),
    angle("blurAngle", "Blur Angle", 0.0),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("rotate", "Rotate", 0.0),
    slider("scale", "Scale % (at the end)", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    angle("angleOffset", "Angle Offset", 0.0),
    // 1.23.0
    slider("redBlur", "Red Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("greenBlur", "Green Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blueBlur", "Blue Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offsetDarks", "Offset Darks %", 0.0, -800.0, 200.0, -100.0, 100.0, 0),
    // Added in 1.24.
    slider("blurBias", "Blur Bias %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.trackedwhip",
    name: "M_TrackedWhip",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "A whip pan transition that follows the shot's own motion (optical flow tracking): direction and speed matched. Native helper only.",
    params: PARAMS,
};

/// The mean motion of the moving part of `a → b` (px per frame), and how fast it is.
pub fn dominant_motion(a: &[Px], b: &[Px], w: usize, h: usize) -> [f32; 2] {
    // One average direction doesn't need every pixel: track on a copy about 480 px across.
    let (mut a, mut b, mut sw, mut sh, mut k) = (Cow::Borrowed(a), Cow::Borrowed(b), w, h, 1.0f32);
    while sw.max(sh) >= 960 {
        let (small, nw, nh) = halve(&a, sw, sh);
        (b, a) = (Cow::Owned(halve(&b, sw, sh).0), Cow::Owned(small));
        (sw, sh, k) = (nw, nh, k * 2.0);
    }
    let flow = Pair::new(&a, &b, sw, sh).flow(&Settings::default(), false).scaled(k);
    let (mut sx, mut sy, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for d in &flow.d {
        let m = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if m > 0.25 {
            sx += f64::from(d[0]);
            sy += f64::from(d[1]);
            n += 1.0;
        }
    }
    if n < (sw * sh) as f64 * 0.02 {
        return [0.0, 0.0];
    }
    [(sx / n) as f32, (sy / n) as f32]
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 || !time.is_finite() {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pr = fin(p.f("progress"), 0.0).clamp(0.0, 100.0);
    let transition = p.e("transition").min(1);
    if pr <= 0.0 && transition == 0 {
        return Ok(());
    }
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let k = fin(p.f("trackFrames"), 2.0).clamp(1.0, 30.0).round();
    // Track where the transition starts (progress first left 0) is unknown to a single frame,
    // so the motion is read just before this frame: it changes slowly in a whip-worthy move.
    let use_layer = p.layer("trackLayer").is_some();
    let mut fetch = |t: f64| if use_layer { host.layer_at("trackLayer", t) } else { host.frame_at(t) };
    let (Some(a), Some(b)) = (fetch(time - k / fps), fetch(time)) else { return Ok(()) };
    if a.len() != w * h || b.len() != w * h {
        return Ok(());
    }
    let mut v = [0.0; 2];
    if !cut::between(&a, &b, w, h) {
        v = dominant_motion(&a, &b, w, h);
    } else if let Some(c) = fetch(time + k / fps).filter(|c| c.len() == w * h && !cut::between(&b, c, w, h)) {
        // Just after a cut: this shot's motion is still ahead.
        v = dominant_motion(&b, &c, w, h);
    }
    drop((a, b));
    let speed = (v[0] * v[0] + v[1] * v[1]).sqrt() / k as f32;
    // Screen angle, clockwise from up (Majestic VFX directions); no motion: a right whip.
    let dir = if speed > 0.05 { f64::from(v[0].atan2(-v[1])).to_degrees() } else { 90.0 };
    let mut dist = fin(p.f("distance"), 100.0).clamp(0.0, 400.0);
    if p.b("matchSpeed") && speed > 0.05 {
        // A picture already moving 2 % of the frame per frame whips at the set distance;
        // faster moves go further.
        let rel = f64::from(speed) / (w.max(h) as f64 * 0.02);
        dist *= rel.clamp(0.5, 3.0);
    }
    let dir = dir + fin(p.f("angleOffset"), 0.0) % 360.0;
    let size = [w as f64, h as f64];
    let c = p.point("center", size);
    let center = [c[0] / size[0], c[1] / size[1]];
    let sp = &majestic_swish_pan::PARAMS;
    let flat = with(
        sp,
        size,
        &[
            ("transition", &[transition as f64]),
            ("slowIn", &[fin(p.f("slowIn"), 0.0)]),
            ("slowOut", &[fin(p.f("slowOut"), 0.0)]),
            ("edges", &[p.e("edges").min(2) as f64]),
            ("center", &center),
            ("blurAngle", &[fin(p.f("blurAngle"), 0.0)]),
            ("brightness", &[fin(p.f("brightness"), 100.0)]),
            ("rotate", &[fin(p.f("rotate"), 0.0)]),
            ("scale", &[fin(p.f("scale"), 100.0)]),
            ("progress", &[pr]),
            ("direction", &[dir]),
            ("distance", &[dist]),
            ("redBlur", &[fin(p.f("redBlur"), 100.0)]),
            ("greenBlur", &[fin(p.f("greenBlur"), 100.0)]),
            ("blueBlur", &[fin(p.f("blueBlur"), 100.0)]),
            ("offsetDarks", &[fin(p.f("offsetDarks"), 0.0)]),
            ("blurBias", &[fin(p.f("blurBias"), 50.0)]),
            ("blur", &[fin(p.f("blur"), 100.0)]),
            ("easing", &[p.e("easing").min(4) as f64]),
            ("rgbSplit", &[fin(p.f("rgbSplit"), 0.0)]),
        ],
    );
    majestic_swish_pan::render(frame, &Params::new(sp, &flat), time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::params::{flat_len, manifest_json, validate};

    const W: usize = 64;
    const H: usize = 48;

    /// A textured picture moving 3 px right per frame (10 fps).
    fn picture(t: f64) -> Vec<Px> {
        let shift = (t * 10.0).round() as i64 * 3;
        (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as i64 - shift, (i / W) as i64);
                let v = (((x.rem_euclid(16)) < 8) ^ ((y.rem_euclid(16)) < 8)) as u8 as f32 * 0.8 + 0.1;
                [v, v, v, 1.0]
            })
            .collect()
    }

    struct Clip;

    impl TimeHost for Clip {
        fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
            Some(picture(t))
        }
        fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
            None
        }
        fn frame_rate(&self) -> f64 {
            10.0
        }
        fn frame_range(&self) -> Option<(f64, f64)> {
            None
        }
    }

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_TrackedWhip");
        assert_eq!(flat_len(PARAMS), 24);
    }

    #[test]
    fn the_whip_follows_the_tracked_motion() {
        let v = dominant_motion(&picture(1.0), &picture(1.1), W, H);
        assert!(v[0] > 1.5 && v[1].abs() < 0.8, "{v:?}");
        // Half way the picture has moved right: its left part is transparent.
        let flat = with(PARAMS, [W as f64, H as f64], &[("progress", &[40.0]), ("rgbSplit", &[0.0]), ("easing", &[2.0]), ("matchSpeed", &[0.0]), ("distance", &[60.0])]);
        let mut px = picture(2.0);
        let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 2.0, &mut Clip).unwrap();
        let left: f32 = (0..H).map(|y| px[y * W + 2][3]).sum::<f32>() / H as f32;
        let right: f32 = (0..H).map(|y| px[y * W + W - 3][3]).sum::<f32>() / H as f32;
        assert!(left < right, "moved right: left {left} right {right}");
    }

    #[test]
    fn the_extra_controls_reach_the_whip() {
        let go = |set: &[(&str, &[f64])]| {
            let mut all = vec![("progress", &[40.0][..]), ("matchSpeed", &[0.0][..])];
            all.extend_from_slice(set);
            let flat = with(PARAMS, [W as f64, H as f64], &all);
            let mut px = picture(2.0);
            let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), 2.0, &mut Clip).unwrap();
            px
        };
        let base = go(&[]);
        for (id, v) in [
            ("transition", 1.0),
            ("slowIn", 100.0),
            ("slowOut", 100.0),
            ("edges", 1.0),
            ("blurAngle", 90.0),
            ("brightness", 200.0),
            ("rotate", 30.0),
            ("scale", 200.0),
            ("angleOffset", 90.0),
            ("rgbSplit", 30.0),
            ("redBlur", 0.0),
            ("greenBlur", 0.0),
            ("blueBlur", 0.0),
        ] {
            assert!(go(&[(id, &[v])]) != base, "{id}");
        }
        assert!(go(&[("rotate", &[30.0]), ("center", &[0.0, 0.0])]) != go(&[("rotate", &[30.0])]));
    }
}
