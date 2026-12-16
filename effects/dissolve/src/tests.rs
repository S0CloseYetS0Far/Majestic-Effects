use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.4).unwrap();
    out
}

fn alpha(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Dissolve");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 8);
}

#[test]
fn every_style_is_exact_at_both_ends_and_goes_away_in_between() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    for (style, name) in STYLES.iter().enumerate() {
        let st = [style as f64];
        assert_eq!(run(&opaque, &[("style", &st), ("progress", &[0.0])]), opaque, "{}", name);
        let gone = run(&opaque, &[("style", &st), ("progress", &[100.0])]);
        assert!(gone.data.iter().all(|p| *p == [0.0; 4]), "{}", name);
        let mid = run(&opaque, &[("style", &st), ("progress", &[50.0])]);
        let a = alpha(&mid);
        assert!(a > 0.05 && a < 0.95, "{}: {a}", name);
        assert!(mid.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        // Later means less.
        let late = run(&opaque, &[("style", &st), ("progress", &[85.0])]);
        assert!(alpha(&late) < a + 1e-4, "{}", name);
    }
}

#[test]
fn luma_takes_the_darks_first() {
    let mut img = Image::new(2, 1);
    img.data = vec![[0.1, 0.1, 0.1, 1.0], [0.9, 0.9, 0.9, 1.0]];
    let o = run(&img, &[("style", &[2.0]), ("progress", &[50.0]), ("softness", &[0.0])]);
    assert_eq!(o.data[0][3], 0.0);
    assert_eq!(o.data[1][3], 1.0);
    let o = run(&img, &[("style", &[2.0]), ("progress", &[50.0]), ("softness", &[0.0]), ("lumaOrder", &[1.0])]);
    assert_eq!(o.data[0][3], 1.0);
    assert_eq!(o.data[1][3], 0.0);
}

#[test]
fn fade_runs_from_one_to_zero() {
    assert_eq!(fade(0.0), 1.0);
    assert_eq!(fade(0.25), 1.0);
    assert!(fade(0.6) < 1.0 && fade(0.6) > 0.0);
    assert_eq!(fade(1.0), 0.0);
}
