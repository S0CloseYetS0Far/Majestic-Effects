use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn coverage(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_MotionTransition");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 5);
}

#[test]
fn every_style_is_exact_at_the_ends_and_moves_away() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    for (st, name) in STYLES.iter().enumerate() {
        let s = [st as f64];
        assert_eq!(run(&opaque, &[("style", &s), ("progress", &[0.0])], 0.3), opaque, "{name}");
        assert!(run(&opaque, &[("style", &s), ("progress", &[100.0])], 0.3).data.iter().all(|p| *p == [0.0; 4]), "{name}");
        let late = run(&opaque, &[("style", &s), ("progress", &[90.0])], 0.3);
        assert!(late.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        if st != 7 {
            assert!(coverage(&late) < 0.9, "{name}: {}", coverage(&late));
        }
    }
}

#[test]
fn card_flip_narrows_the_card() {
    let white = Image { width: 100, height: 60, data: vec![[1.0; 4]; 6000] };
    let o = run(&white, &[("progress", &[50.0])], 0.0);
    // Half way (45°): the right side has turned away from the camera, out of the frame.
    assert_eq!(o.data[30 * 100 + 97][3], 0.0, "the far edge has turned away");
    assert!(o.data[30 * 100 + 50][3] > 0.99, "the middle is still there");
    assert!(ease(0.5) == 0.5 && ease(0.0) == 0.0 && ease(1.0) == 1.0);
}

#[test]
fn swish_3d_is_identity_at_rest_and_swings_away() {
    let rest = Pose::swish(0.0, 100.0, 120.0);
    let (a, b, shade) = rest.map(13.0, -7.0, 120.0).unwrap();
    assert!((a - 13.0).abs() < 1e-3 && (b + 7.0).abs() < 1e-3 && (shade - 1.0).abs() < 1e-6);
    let p = Pose::swish(0.4, 100.0, 120.0);
    for (sx, sy) in [(10.0, 5.0), (-30.0, 20.0), (40.0, -25.0)] {
        assert_eq!(p.map(sx, sy, 120.0).map(|m| (m.0.round(), m.1.round())), p.map_fast(sx, sy, 120.0).map(|m| (m.0.round(), m.1.round())));
    }
    let white = Image { width: 100, height: 60, data: vec![[1.0; 4]; 6000] };
    let mid = run(&white, &[("style", &[8.0]), ("progress", &[40.0])], 0.0);
    let c = coverage(&mid);
    assert!(c > 0.05 && c < 0.8, "{c}");
}
