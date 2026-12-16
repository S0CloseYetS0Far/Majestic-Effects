use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 8;
const H: usize = 4;

/// A clip at 10 fps from 0 to 10 s whose frame at t is flat grey t / 10 (red channel only gets
/// +0.0), recording which times were asked for.
struct Clip {
    asked: Vec<f64>,
}

fn frame_value(t: f64) -> f32 {
    (t / 10.0) as f32
}

impl TimeHost for Clip {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        self.asked.push(t);
        if !(0.0..10.0).contains(&t) {
            return None;
        }
        let v = frame_value(t);
        Some(vec![[v, v, v, 1.0]; W * H])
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

fn run(t: f64, set: &[(&str, &[f64])]) -> (Vec<Px>, Vec<f64>) {
    let flat = with(PARAMS, [W as f64, H as f64], set);
    let v = frame_value(t);
    let mut px = vec![[v, v, v, 1.0]; W * H];
    let mut host = Clip { asked: vec![] };
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t, &mut host).unwrap();
    (px, host.asked)
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_TimeTools");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 20);
}

#[test]
fn trails_read_earlier_frames_with_decay() {
    let (out, asked) = run(5.0, &[("echoes", &[3.0]), ("step", &[2.0]), ("echoBlend", &[0.0]), ("decay", &[50.0])]);
    let want: Vec<f64> = vec![4.8, 4.6, 4.4];
    assert!(asked.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-9), "{asked:?}");
    // Add: 0.5 + 0.48·0.5 + 0.46·0.25 + 0.44·0.125.
    let v = 0.5 + 0.48 * 0.5 + 0.46 * 0.25 + 0.44 * 0.125;
    assert!((out[0][0] - v).abs() < 1e-4, "{}", out[0][0]);
}

#[test]
fn rgb_offset_takes_each_channel_from_its_frame() {
    let (out, _) = run(5.0, &[("mode", &[1.0]), ("redOffset", &[-10.0]), ("greenOffset", &[0.0]), ("blueOffset", &[10.0])]);
    assert!((out[0][0] - 0.4).abs() < 1e-5 && (out[0][1] - 0.5).abs() < 1e-5 && (out[0][2] - 0.6).abs() < 1e-5, "{:?}", out[0]);
}

#[test]
fn freeze_and_reverse() {
    let (out, _) = run(7.0, &[("mode", &[2.0]), ("freezeAt", &[2.0])]);
    assert!((out[0][0] - 0.2).abs() < 1e-5);
    let (out, asked) = run(2.0, &[("mode", &[3.0])]);
    assert!((asked[0] - 7.9).abs() < 1e-9, "{asked:?}");
    assert!((out[0][0] - 0.79).abs() < 1e-4);
}

#[test]
fn time_average_is_the_mean_around() {
    let (out, asked) = run(5.0, &[("mode", &[4.0]), ("frames", &[5.0])]);
    assert_eq!(asked.len(), 4, "the current frame isn't read again");
    assert!((out[0][0] - 0.5).abs() < 1e-4, "symmetric: {}", out[0][0]);
}

#[test]
fn time_displace_by_position_is_a_time_slice() {
    let (out, _) = run(5.0, &[("mode", &[5.0]), ("displaceBy", &[1.0]), ("maxFrames", &[10.0])]);
    // Top row: the current frame; bottom row: 10 frames back.
    assert!((out[0][0] - 0.5).abs() < 1e-5);
    assert!((out[(H - 1) * W][0] - 0.4).abs() < 1e-5, "{}", out[(H - 1) * W][0]);
}

#[test]
fn missing_frames_and_mix_zero_leave_it_alone() {
    // At t = 0 there are no earlier frames: trails change nothing.
    let (out, _) = run(0.0, &[]);
    assert!(out.iter().all(|p| p[0] == 0.0));
    let (out, asked) = run(5.0, &[("mix", &[0.0])]);
    assert!(asked.is_empty() && out.iter().all(|p| (p[0] - 0.5).abs() < 1e-6));
}

#[test]
fn jitter_frames_jump_within_the_range_and_mosh_reads_its_anchor() {
    // Each frame's value is t / 10; at 10 fps one frame is 0.01.
    let mut seen = std::collections::BTreeSet::new();
    for k in 0..40 {
        let t = 5.0 + k as f64 * 0.1;
        let (px, _) = run(t, &[("mode", &[6.0]), ("jitterRange", &[3.0]), ("jitterRate", &[10.0])]);
        let off = ((px[0][0] - frame_value(t)) / 0.01).round() as i64;
        assert!(off.abs() <= 3, "{off}");
        seen.insert(off);
    }
    assert!(seen.len() >= 4, "{seen:?}");
    // Pixel Mosh at 3 frames past an anchor (every 10): reads the anchor frame.
    let (_, asked) = run(1.3, &[("mode", &[7.0]), ("moshEvery", &[10.0])]);
    assert!(asked.iter().any(|t| (t - 1.0).abs() < 1e-9), "{asked:?}");
    // On the anchor itself: unchanged.
    let (px, _) = run(1.0, &[("mode", &[7.0]), ("moshEvery", &[10.0])]);
    assert!((px[0][0] - frame_value(1.0)).abs() < 1e-6);
}
