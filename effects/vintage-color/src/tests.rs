use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_VintageColor");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 2);
}

#[test]
fn two_strip_cannot_tell_green_from_blue() {
    let g = look(0, [0.2, 0.8, 0.1]);
    let b = look(0, [0.2, 0.1, 0.8]);
    assert!((g[1] - b[1]).abs() < 1e-5 && (g[2] - b[2]).abs() < 1e-5);
}

#[test]
fn three_strip_keeps_greys_and_dog_vision_merges_red_and_green() {
    let grey = look(1, [0.4, 0.4, 0.4]);
    assert!(grey.iter().all(|v| (v - 0.4).abs() < 1e-5));
    let red = look(4, [1.0, 0.0, 0.0]);
    let green = look(4, [0.0, 1.0, 0.0]);
    // Red and green look alike (both yellowish) for a dichromat.
    assert!((red[0] - red[1]).abs() < 0.1 && (green[0] - green[1]).abs() < 0.1);
    let sepia = look(5, [0.2, 0.5, 0.9]);
    assert!(sepia[0] > sepia[1] && sepia[1] > sepia[2]);
}

#[test]
fn every_look_renders_and_amount_zero_is_the_identity() {
    let card = test_card(false);
    for (mode, name) in MODES.iter().enumerate() {
        let o = run(&card, &[("mode", &[mode as f64])]);
        assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)), "{name}");
        assert_ne!(o, card, "{name}");
    }
    assert_eq!(run(&card, &[("amount", &[0.0])]), card);
}
