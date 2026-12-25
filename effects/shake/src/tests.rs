use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn pose_at(set: &[(&str, &[f64])], t: f64) -> Pose {
    let flat = with(PARAMS, [200.0, 100.0], set);
    pose(&Params::new(PARAMS, &flat), t, 1.0)
}

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Shake");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 11);
}

#[test]
fn it_shakes_smoothly_within_the_amplitude_and_repeats() {
    let set = [("amplitude", &[20.0][..])];
    let xs: Vec<f32> = (0..300).map(|i| pose_at(&set, i as f64 / 30.0).offset[0]).collect();
    let max = xs.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(max > 8.0 && max < 40.0, "{max}");
    // Smooth: neighbouring frames are close compared with the range.
    let step = xs.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(step < max * 0.8, "{step} vs {max}");
    assert_eq!(pose_at(&set, 1.234), pose_at(&set, 1.234));
    assert_ne!(pose_at(&[("seed", &[5.0])], 1.234), pose_at(&set, 1.234));
}

#[test]
fn amount_zero_is_still_and_amount_scales() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])], 0.7), card);
    let a = pose_at(&[], 0.7).offset;
    let b = pose_at(&[("amount", &[50.0])], 0.7).offset;
    assert!((b[0] - a[0] / 2.0).abs() < 1e-4 && (b[1] - a[1] / 2.0).abs() < 1e-4);
}

#[test]
fn it_moves_the_picture_and_cover_hides_the_edges() {
    let card = test_card(false);
    let moved = run(&card, &[("amplitude", &[30.0]), ("edges", &[0.0])], 0.8);
    assert_ne!(moved, card);
    // An opaque picture: with cover, no transparent pixels creep in from outside the frame.
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    let open = run(&opaque, &[("amplitude", &[30.0]), ("edges", &[0.0])], 0.8);
    assert!(open.data.iter().any(|p| p[3] < 0.5), "the edge shows without cover");
    let covered = run(&opaque, &[("amplitude", &[30.0]), ("edges", &[0.0]), ("cover", &[1.0])], 0.8);
    assert!(covered.data.iter().all(|p| p[3] > 0.99));
}
