use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 8;
const H: usize = 6;

/// A 10 fps clip, 0-10 s, flat grey t/10, with a white flash frame at 2.0 s and a cut at
/// 5.0 s (after it, 0.9 - t/100).
struct Clip;

fn value(t: f64) -> f32 {
    let k = (t * 10.0).round() as i64;
    if k == 20 {
        return 1.0;
    }
    if k >= 50 { 0.9 - k as f32 / 1000.0 } else { k as f32 / 100.0 }
}

fn frame_at(t: f64) -> Vec<Px> {
    let v = value(t);
    vec![[v, v, v, 1.0]; W * H]
}

impl TimeHost for Clip {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        (0.0..10.0).contains(&t).then(|| frame_at(t))
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        None
    }
    fn frame_rate(&self) -> f64 {
        10.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 10.0))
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
    assert_eq!(v["name"], "M_EditTools");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 9);
}

#[test]
fn reverse_edits_play_each_segment_backwards() {
    // Segments of 10 frames (1 s): at 1.2 s the piece 1.0-1.9 shows 1.7.
    let o = run(1.2, &[("mode", &[1.0]), ("segment", &[10.0])]);
    assert!((o[0][0] - value(1.7)).abs() < 1e-5, "{}", o[0][0]);
}

#[test]
fn repair_replaces_the_flash_frame() {
    let o = run(2.0, &[("mode", &[2.0])]);
    assert!((o[0][0] - 0.2).abs() < 0.02, "{}", o[0][0]);
    let ok = run(3.0, &[("mode", &[2.0])]);
    assert_eq!(ok[0][0], value(3.0), "a normal frame stays");
}

#[test]
fn motion_detect_and_field_remove() {
    let m = run(3.0, &[("mode", &[3.0]), ("gain", &[1000.0])]);
    assert!((m[0][0] - 0.1).abs() < 1e-4, "difference 0.01 x 10");
    let f = run(3.0, &[("mode", &[5.0])]);
    assert_eq!(f[0][0], value(3.0));
}

#[test]
fn cut_to_dissolve_blends_across_the_cut() {
    let o = run(5.0, &[("mode", &[4.0]), ("frames", &[6.0]), ("threshold", &[20.0])]);
    let (a, b) = (value(4.9), value(5.0));
    assert!(o[0][0] > b.min(a) + 0.05 && o[0][0] < b.max(a) - 0.05, "between the shots: {}", o[0][0]);
    let far = run(7.0, &[("mode", &[4.0]), ("frames", &[6.0]), ("threshold", &[20.0])]);
    assert_eq!(far[0][0], value(7.0));
}
