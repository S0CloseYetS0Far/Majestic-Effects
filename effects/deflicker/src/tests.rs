use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 16;
const H: usize = 8;

/// A 10 fps clip of flat grey 0.5 that flickers: odd frames are 20 % brighter, and frame 30
/// (3 s) is tinted red.
struct Clip;

fn frame_at(t: f64) -> Vec<Px> {
    let k = (t * 10.0).round() as i64;
    let v = if k % 2 != 0 { 0.6 } else { 0.5 };
    let c = if k == 30 { [v * 1.2, v, v, 1.0] } else { [v, v, v, 1.0] };
    vec![c; W * H]
}

impl TimeHost for Clip {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        Some(frame_at(t))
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

fn run(t: f64, set: &[(&str, &[f64])]) -> Vec<Px> {
    let flat = with(PARAMS, [W as f64, H as f64], set);
    let mut px = frame_at(t);
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t, &mut Clip).unwrap();
    px
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Deflicker");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 10 + 8);
}

#[test]
fn remove_brings_bright_and_dark_frames_together() {
    let bright = run(1.1, &[("frames", &[2.0])])[0][0];
    let dark = run(1.2, &[("frames", &[2.0])])[0][0];
    assert!((bright - dark).abs() < 0.03, "{bright} vs {dark} (was 0.6 vs 0.5)");
}

#[test]
fn match_takes_the_reference_frame_and_per_channel_fixes_colour() {
    let m = run(1.1, &[("mode", &[1.0]), ("matchTo", &[1.0])]);
    assert!((m[0][0] - 0.5).abs() < 1e-3, "{}", m[0][0]);
    // The red-tinted frame: one gain keeps the tint, per channel removes it.
    let one = run(3.0, &[("mode", &[1.0]), ("matchTo", &[1.0])]);
    let per = run(3.0, &[("mode", &[1.0]), ("matchTo", &[1.0]), ("perChannel", &[1.0])]);
    assert!(one[0][0] > one[0][1] + 0.05);
    assert!((per[0][0] - per[0][1]).abs() < 1e-3);
    // Strength 0 leaves it.
    assert_eq!(run(1.1, &[("strength", &[0.0])])[0][0], 0.6);
}

/// Left half: a wall flickering 0.5 / 0.6 by frame; right half: an actor going 0.1 → 0.9 over
/// the clip. The Measure Matte covers the left half; the Match Layer is grey `0.25 + 0.05·k`.
struct Wall;

fn wall(t: f64) -> Vec<Px> {
    let k = (t * 10.0).round() as i64;
    let v = if k % 2 != 0 { 0.6 } else { 0.5 };
    let actor = 0.1 + 0.8 * (k as f32 / 40.0).clamp(0.0, 1.0);
    (0..W * H).map(|i| if i % W < W / 2 { [v, v, v, 1.0] } else { [actor, actor, actor, 1.0] }).collect()
}

impl TimeHost for Wall {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        Some(wall(t))
    }
    fn layer_at(&mut self, param: &str, t: f64) -> Option<Vec<Px>> {
        match param {
            "matte" => Some((0..W * H).map(|i| if i % W < W / 2 { [1.0; 4] } else { [0.0; 4] }).collect()),
            "matchLayer" => {
                let v = 0.25 + 0.05 * (t * 10.0).round() as f32;
                Some(vec![[v, v, v, 1.0]; W * H])
            }
            _ => None,
        }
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

fn run_wall(t: f64, set: &[(&str, &[f64])]) -> Vec<Px> {
    let flat = with(PARAMS, [W as f64, H as f64], set);
    let mut px = wall(t);
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t, &mut Wall).unwrap();
    px
}

#[test]
fn the_measure_matte_ignores_what_moves_outside_it() {
    let with_matte: &[(&str, &[f64])] = &[("frames", &[2.0]), ("matte", &[5.0])];
    let a = run_wall(1.1, with_matte)[0][0];
    let b = run_wall(1.2, with_matte)[0][0];
    assert!((a - b).abs() < 0.03, "wall evened out: {a} vs {b}");
}

#[test]
fn match_layer_copies_its_flicker() {
    // Match Layer at 0.5 (frame 5) = Match Level: unchanged; at 0.6 (frame 7): ×1.2.
    let set: &[(&str, &[f64])] = &[("mode", &[2.0]), ("matchLayer", &[9.0])];
    assert!((run_wall(0.5, set)[0][0] - 0.6).abs() < 1e-4);
    assert!((run_wall(0.7, set)[0][0] - 0.72).abs() < 1e-4, "{}", run_wall(0.7, set)[0][0]);
}

#[test]
fn hold_level_and_measure_area() {
    for t in [1.1, 1.2] {
        let o = run(t, &[("mode", &[3.0]), ("matchLevel", &[40.0])]);
        assert!((o[0][0] - 0.4).abs() < 1e-3, "{}", o[0][0]);
    }
    let c = run(3.0, &[("mode", &[3.0]), ("perChannel", &[1.0]), ("holdColor", &[0.2, 0.3, 0.4, 1.0])])[0];
    assert!((c[0] - 0.2).abs() < 1e-3 && (c[2] - 0.4).abs() < 1e-3, "{c:?}");
    // An area that is the whole clip behaves as before; an empty one measures nothing.
    let area: &[(&str, &[f64])] = &[("areaMin", &[0.0, 0.0]), ("areaMax", &[8.0, 8.0])];
    assert!((run(1.1, area)[0][0] - run(1.1, &[])[0][0]).abs() < 1e-5);
}

#[test]
fn a_wide_window_fetches_fewer_frames_and_still_evens_the_flicker() {
    let w = window(15);
    assert_eq!(w.len(), 18);
    assert_eq!(w.iter().map(|x| x.1).sum::<f64>(), 30.0);
    // Odd and even offsets weigh the same, so alternating flicker averages out.
    assert_eq!(w.iter().filter(|x| x.0 % 2 == 0).map(|x| x.1).sum::<f64>(), 15.0);
    for k in 1..=15 {
        assert_eq!(window(k).iter().map(|x| x.1).sum::<f64>(), 2.0 * k as f64);
    }
    let bright = run(1.1, &[("frames", &[15.0])])[0][0];
    let dark = run(1.2, &[("frames", &[15.0])])[0][0];
    assert!((bright - dark).abs() < 0.012, "{bright} vs {dark}");
}

#[test]
fn frames_past_a_scene_cut_do_not_count() {
    /// A dark shot until frame 10, a bright one from there on (10 fps).
    struct Cut;
    fn at(t: f64) -> Vec<Px> {
        let second = (t * 10.0).round() >= 10.0;
        (0..64 * 36)
            .map(|i| {
                let (x, y) = (i % 64 / 22, i / 64 / 18);
                let v = if second { 0.55 + 0.4 * (y % 2) as f32 } else { 0.05 + 0.3 * (x % 2) as f32 };
                [v, v, v, 1.0]
            })
            .collect()
    }
    impl TimeHost for Cut {
        fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
            Some(at(t))
        }
        fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
            None
        }
        fn frame_rate(&self) -> f64 {
            10.0
        }
        fn frame_range(&self) -> Option<(f64, f64)> {
            Some((0.0, 2.0))
        }
    }
    let flat = with(PARAMS, [64.0, 36.0], &[]);
    for t in [0.8, 0.9, 1.0, 1.1] {
        let mut px = at(t);
        let mut frame = Frame { width: 64, height: 36, pixels: &mut px, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t, &mut Cut).unwrap();
        assert!(px.iter().zip(at(t)).all(|(a, b)| (a[0] - b[0]).abs() < 1e-4), "at {t}: {} {}", px[0][0], at(t)[0][0]);
    }
}
