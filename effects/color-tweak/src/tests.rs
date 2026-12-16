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

fn one(rgb: [f32; 3], set: &[(&str, &[f64])]) -> [f32; 3] {
    let img = Image { width: 1, height: 1, data: vec![[rgb[0], rgb[1], rgb[2], 1.0]] };
    let o = run(&img, set).data[0];
    [o[0], o[1], o[2]]
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 2e-3)
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_ColorTweak");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 17);
}

#[test]
fn defaults_change_nothing() {
    let card = test_card(false);
    assert_eq!(run(&card, &[]), card);
}

#[test]
fn invert_channels_and_hue() {
    assert!(close(one([0.2, 0.5, 0.9], &[("invert", &[1.0])]), [0.8, 0.5, 0.1]));
    assert!(close(one([0.2, 0.5, 0.9], &[("channels", &[5.0])]), [0.9, 0.5, 0.2]));
    // A third of a turn moves red to green, greys stay grey.
    assert!(close(one([1.0, 0.0, 0.0], &[("hue", &[120.0])]), [0.0, 1.0, 0.0]));
    assert!(close(one([0.4, 0.4, 0.4], &[("hue", &[77.0])]), [0.4, 0.4, 0.4]));
}

#[test]
fn saturation_brightness_and_gamma() {
    let grey = one([0.9, 0.3, 0.1], &[("saturation", &[0.0])]);
    assert!((grey[0] - grey[1]).abs() < 1e-5 && (grey[1] - grey[2]).abs() < 1e-5);
    assert!(close(one([0.2, 0.4, 0.1], &[("brightness", &[200.0])]), [0.4, 0.8, 0.2]));
    let g = one([0.25, 0.25, 0.25], &[("gamma", &[2.0])]);
    assert!((g[0] - 0.5).abs() < 2e-3, "{g:?}");
}

#[test]
fn posterize_solarize_threshold() {
    assert!(close(one([0.1, 0.45, 0.8], &[("levels", &[2.0])]), [0.0, 0.0, 1.0]));
    // Solarize 50 %: below 0.5 unchanged, 0.75 -> 0.25, 1 -> 0.
    assert!(close(one([0.3, 0.75, 1.0], &[("solarize", &[50.0])]), [0.3, 0.25, 0.0]));
    assert!(close(one([0.9, 0.9, 0.9], &[("threshold", &[1.0])]), [1.0, 1.0, 1.0]));
    assert!(close(one([0.2, 0.2, 0.2], &[("threshold", &[1.0])]), [0.0, 0.0, 0.0]));
}

#[test]
fn mix_and_alpha() {
    // Premultiplied: half-transparent white inverted at half mix gives half grey (x alpha).
    let img = Image { width: 1, height: 1, data: vec![[0.5, 0.5, 0.5, 0.5]] };
    let o = run(&img, &[("invert", &[1.0]), ("mix", &[50.0])]).data[0];
    assert!((o[0] - 0.25).abs() < 1e-5 && o[3] == 0.5, "{o:?}");
    let empty = Image { width: 1, height: 1, data: vec![[0.0; 4]] };
    assert_eq!(run(&empty, &[("invert", &[1.0])]).data[0], [0.0; 4]);
}

#[test]
fn flicker_changes_brightness_over_time_and_colour_flicker_tints() {
    let flat = with(PARAMS, [1.0, 1.0], &[("flicker", &[100.0]), ("flickerSmooth", &[0.0])]);
    let p = Params::new(PARAMS, &flat);
    let gains: Vec<f32> = (0..20).map(|k| flicker_gain(&p, k as f64 / 12.0 + 0.01)[0]).collect();
    assert!(gains.iter().any(|g| *g > 1.1) && gains.iter().any(|g| *g < 0.9), "{gains:?}");
    assert!(flicker_gain(&p, 0.3).iter().all(|g| (g - flicker_gain(&p, 0.3)[0]).abs() < 1e-6), "no colour flicker: same gain");
    let flat = with(PARAMS, [1.0, 1.0], &[("colorFlicker", &[100.0])]);
    let p = Params::new(PARAMS, &flat);
    assert!((0..20).any(|k| { let g = flicker_gain(&p, k as f64 / 12.0); (g[0] - g[2]).abs() > 0.05 }));
}
