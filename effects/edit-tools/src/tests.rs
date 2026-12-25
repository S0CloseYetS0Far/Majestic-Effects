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
    assert_eq!(flat_len(PARAMS), 24);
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

#[test]
fn manual_edit_controls() {
    // Segments of 10 frames from frame 5: at 1.2 s the piece 0.5-1.4 shows 0.7.
    let o = run(1.2, &[("mode", &[1.0]), ("segment", &[10.0]), ("editsStart", &[5.0])]);
    assert!((o[0][0] - value(0.7)).abs() < 1e-5, "{}", o[0][0]);
    let all = run(1.0, &[("mode", &[1.0]), ("reverseAll", &[1.0])]);
    assert!((all[0][0] - value(8.9)).abs() < 1e-5, "{}", all[0][0]);
    // Frames 30 to 32 repaired between 29 and 33.
    for (with, frame) in [(0.0, 31), (1.0, 31), (0.0, 34)] {
        let o = run(frame as f64 / 10.0, &[("mode", &[2.0]), ("badFrame", &[30.0]), ("badCount", &[3.0]), ("repairWith", &[with])]);
        assert!((o[0][0] - frame as f32 / 100.0).abs() < 2e-3, "{}", o[0][0]);
    }
}

#[test]
fn motion_and_dissolve_options() {
    let motion = |set: &[(&str, &[f64])]| run(3.0, &[&[("mode", &[3.0][..]), ("gain", &[1000.0])][..], set].concat())[0];
    assert!((motion(&[("delay", &[3.0])])[0] - 0.3).abs() < 1e-4);
    assert!((motion(&[("motionKind", &[1.0])])[0] - 0.1).abs() < 1e-4);
    assert!(motion(&[("motionKind", &[2.0])])[0] == 0.0);
    assert!((motion(&[("motionOffset", &[20.0])])[0] - 0.3).abs() < 1e-4);
    assert!((motion(&[("motionOutput", &[3.0])])[0] - 0.4).abs() < 1e-4);
    let cut = |set: &[(&str, &[f64])]| run(5.0, &[&[("mode", &[4.0][..]), ("frames", &[6.0]), ("threshold", &[20.0])][..], set].concat())[0][0];
    let found = cut(&[]);
    assert!((cut(&[("cutFrame", &[50.0])]) - found).abs() < 1e-5);
    assert_ne!(cut(&[("ease", &[3.0])]), found);
    assert_ne!(cut(&[("gamma", &[2.2])]), found);
}

#[test]
fn both_fields_only_rebuild_combed_lines() {
    let mut px = vec![[0.5f32, 0.5, 0.5, 1.0]; W * H];
    for x in 0..W {
        px[2 * W + x] = [1.0; 4];
    }
    let flat = with(PARAMS, [W as f64, H as f64], &[("mode", &[5.0]), ("field", &[2.0])]);
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0, &mut Clip).unwrap();
    assert!((px[2 * W][0] - 0.75).abs() < 1e-5 && px[0][0] == 0.5 && px[4 * W][0] == 0.5);
}

#[test]
fn half_speed_shows_one_field_per_frame() {
    // Output frames 30 and 31 both come from source frame 15.
    for t in [3.0, 3.1] {
        let o = run(t, &[("mode", &[5.0]), ("fieldSpeed", &[1.0])]);
        assert!((o[0][0] - value(1.5)).abs() < 1e-5, "{}", o[0][0]);
    }
}
