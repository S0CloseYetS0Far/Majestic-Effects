//! # M_CleanPlate
//!
//! Rebuilds a clean background from a clip with things moving over a plain screen (a blue or
//! green screen, a sky, a wall): each pixel takes, from the current frame and the *Frames*
//! before it (every *Frame Step* frames), the colour closest to *Match Color*. Where something
//! passed in front, an earlier frame that showed the screen there wins.
//!
//! Closeness is the distance in brightness plus *Chroma Weight* × the distance in colour
//! (Y′CbCr, BT.709), so at 0 only brightness counts and high values match the hue. The frames
//! are read one at a time, so the memory used doesn't grow with *Frames*. Reading stops at a
//! scene cut.
//! *Alpha*: the result opaque, or with the chosen frame's own alpha.
//! Native helper only: it reads the layer at other times.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::cut::Thumb;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const PARAMS: &[ParamDef] = &[
    slider("frames", "Frames", 15.0, 1.0, 120.0, 1.0, 60.0, 0),
    slider("step", "Frame Step", 1.0, 1.0, 30.0, 1.0, 10.0, 0),
    color("match", "Match Color", [0.0, 0.0, 1.0, 1.0]),
    slider("chroma", "Chroma Weight", 1.0, 0.0, 20.0, 0.0, 5.0, 2),
    popup("alpha", "Alpha", &["Opaque", "Keep Alpha"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.cleanplate",
    name: "M_CleanPlate",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Rebuilds a clean background: each pixel takes, from recent frames, the colour closest to a Match Color. Native helper only.",
    params: PARAMS,
};

/// Y′CbCr (BT.709) of a straight colour.
fn ycc(c: [f32; 3]) -> [f32; 3] {
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    [y, (c[2] - y) / 1.8556, (c[0] - y) / 1.5748]
}

/// How far straight colour `c` is from the target (in Y′CbCr) with chroma weight `k`.
pub fn distance(c: [f32; 3], target: [f32; 3], k: f32) -> f32 {
    let q = ycc(c);
    let (dy, db, dr) = (q[0] - target[0], q[1] - target[1], q[2] - target[2]);
    dy * dy + k * (db * db + dr * dr)
}

fn straight(p: &Px) -> [f32; 3] {
    if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let frames = fin(p.f("frames"), 15.0).clamp(1.0, 120.0) as usize;
    let step = fin(p.f("step"), 1.0).clamp(1.0, 30.0).round();
    let m = p.color("match");
    let target = ycc([m[0], m[1], m[2]]);
    let k = fin(p.f("chroma"), 1.0).clamp(0.0, 20.0) as f32;
    let keep_alpha = p.e("alpha") == 1;
    let fps = host.frame_rate();
    let dt = if fps.is_finite() && fps > 0.0 { step / fps } else { step / 25.0 };
    let first = host.frame_range().map(|r| r.0);
    // The pixel chosen so far and its distance.
    let src: &[Px] = frame.pixels;
    let mut best: Vec<(Px, f32)> = par::map(src.len(), |i| (src[i], distance(straight(&src[i]), target, k)));
    // A few frames at a time: one pass over the choices for each few.
    let choose = |best: &mut [(Px, f32)], batch: &mut Vec<Vec<Px>>| {
        par::each(best, |i, (px, b)| {
            for other in batch.iter() {
                let q = other[i];
                let d = distance(straight(&q), target, k);
                if d < *b {
                    (*px, *b) = (q, d);
                }
            }
        });
        batch.clear();
    };
    let mut last = Thumb::new(src, w, h);
    let mut batch: Vec<Vec<Px>> = Vec::with_capacity(4);
    let times: Vec<f64> = (1..frames).map(|n| time - dt * n as f64).take_while(|t| first.is_none_or(|f| *t >= f - 1e-9)).collect();
    host.frames(&times, &mut |_, other| {
        let Some(other) = other.filter(|o| o.len() == w * h) else { return true };
        // An earlier shot has another background.
        let seen = Thumb::new(&other, w, h);
        if last.is_cut(&seen) {
            return false;
        }
        last = seen;
        batch.push(other);
        if batch.len() == 4 {
            choose(&mut best, &mut batch);
        }
        true
    });
    if !batch.is_empty() {
        choose(&mut best, &mut batch);
    }
    par::each(frame.pixels, |i, px| {
        let q = best[i].0;
        *px = if keep_alpha {
            q
        } else {
            let c = straight(&q);
            [c[0], c[1], c[2], 1.0]
        };
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::params::{manifest_json, validate, with};

    const W: usize = 10;

    /// A blue screen with a red square moving right one pixel a frame (10 fps).
    struct Clip;

    fn at(t: f64) -> Vec<Px> {
        let k = (t * 10.0).round() as usize;
        (0..W).map(|x| if x == k || x == k + 1 { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] }).collect()
    }

    impl TimeHost for Clip {
        fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
            (t >= -1e-9).then(|| at(t))
        }
        fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
            None
        }
        fn frame_rate(&self) -> f64 {
            10.0
        }
        fn frame_range(&self) -> Option<(f64, f64)> {
            Some((0.0, 1.0))
        }
    }

    fn run(t: f64, set: &[(&str, &[f64])]) -> Vec<Px> {
        let flat = with(PARAMS, [W as f64, 1.0], set);
        let mut px = at(t);
        let mut frame = Frame { width: W, height: 1, pixels: &mut px, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t, &mut Clip).unwrap();
        px
    }

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_CleanPlate");
    }

    #[test]
    fn the_moving_square_is_removed_once_enough_frames_are_read() {
        // At frame 5 the square covers x 5 and 6; two frames back showed blue at both.
        let clean = run(0.5, &[("frames", &[3.0])]);
        assert!(clean.iter().all(|p| *p == [0.0, 0.0, 1.0, 1.0]), "{clean:?}");
        // One frame only: the square stays.
        let one = run(0.5, &[("frames", &[1.0])]);
        assert_eq!(one[5], [1.0, 0.0, 0.0, 1.0]);
        // Matching red instead keeps the square and paints its trail red.
        let red = run(0.5, &[("frames", &[3.0]), ("match", &[1.0, 0.0, 0.0, 1.0])]);
        assert_eq!(red[3], [1.0, 0.0, 0.0, 1.0]);
        // At the very start there is nothing earlier: unchanged.
        assert_eq!(run(0.0, &[("frames", &[5.0])])[0], [1.0, 0.0, 0.0, 1.0]);
    }
}
