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
    assert_eq!(flat_len(PARAMS), 2 + 4 + 4 + 1 + 1 + 1 + 4 + 1 + 4 + 8 + 8);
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

#[test]
fn dyes_key_layer_dog_pairs_tint_and_grain() {
    let card = test_card(false);
    let go = |mode: f64, extra: &[(&'static str, &[f64])]| {
        let m = [mode];
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &m)];
        set.extend_from_slice(extra);
        run(&card, &set)
    };
    let flat = Image { width: 1, height: 1, data: vec![[0.4, 0.6, 0.2, 1.0]] };
    let o = run(&flat, &[]).data[0];
    let want = look(0, [0.4, 0.6, 0.2]);
    assert!((0..3).all(|i| (o[i] - want[i]).abs() < 1e-5), "default dyes keep the look: {o:?}");
    assert_ne!(go(0.0, &[("redDye", &[0.6, 0.2, 0.0, 1.0])]), go(0.0, &[]));
    let lum = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    assert!(lum(&go(1.0, &[("keyDensity", &[80.0])])) < lum(&go(1.0, &[])));
    let cyan = run(&flat, &[("mode", &[4.0]), ("dogPair", &[1.0])]).data[0];
    assert!(cyan[1] == cyan[2] && (cyan[0] - 0.4).abs() < 1e-6);
    assert_ne!(go(4.0, &[("dogTurn", &[90.0])]), go(4.0, &[]));
    assert!(go(5.0, &[("tint", &[0.0, 1.0, 1.0, 1.0])]).data.iter().all(|p| p[0] == 0.0));
    assert_ne!(go(5.0, &[("grain", &[50.0])]), go(5.0, &[]));
}

#[test]
fn camera_filters_dog_weights_blurs_and_sharpen() {
    let card = test_card(false);
    let go = |mode: f64, id: &'static str, v: &[f64]| {
        let m = [mode];
        run(&card, &[("mode", &m), (id, v)])
    };
    let base = |mode: f64| run(&card, &[("mode", &[mode])]);
    assert_ne!(go(0.0, "redFilter", &[0.5, 0.5, 0.0, 1.0]), base(0.0));
    assert_ne!(go(4.0, "dogG", &[20.0]), base(4.0));
    for id in ["dogBlur1", "dogBlur2", "softFocus", "sharpen"] {
        let o = go(4.0, id, &[20.0]);
        assert!(o != base(4.0) && o.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)), "{id}");
    }
}
