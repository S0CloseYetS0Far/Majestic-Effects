use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.5).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LightDissolve");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 4 + 2 + 4 + 1);
}

#[test]
fn burst_and_fade_shapes() {
    assert_eq!(burst(0.0), 0.0);
    assert!((burst(0.5) - 1.0).abs() < 1e-3);
    assert!(burst(1.0).abs() < 1e-3);
    assert_eq!(fade(0.2), 1.0);
    assert_eq!(fade(0.9), 0.0);
}

#[test]
fn every_style_is_exact_at_the_ends_and_lights_up_in_the_middle() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    let energy = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    for (st, name) in STYLES.iter().enumerate() {
        let s = [st as f64];
        assert_eq!(run(&opaque, &[("style", &s), ("progress", &[0.0])]), opaque, "{name}");
        assert!(run(&opaque, &[("style", &s), ("progress", &[100.0])]).data.iter().all(|p| *p == [0.0; 4]), "{name}");
        let mid = run(&opaque, &[("style", &s), ("progress", &[45.0])]);
        assert!(mid.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        if st != 10 {
            assert!(energy(&mid) > energy(&opaque) * 1.02, "{name}: more light half way");
        }
        let late = run(&opaque, &[("style", &s), ("progress", &[95.0])]);
        let cover = late.data.iter().map(|p| p[3]).sum::<f32>() / late.data.len() as f32;
        assert!(cover < 0.7, "{name}: mostly gone near the end ({cover})");
    }
}
