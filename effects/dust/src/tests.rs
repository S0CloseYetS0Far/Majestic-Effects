use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn dark() -> Image {
    Image { width: 160, height: 90, data: vec![[0.05, 0.05, 0.05, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Dust");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 7 + 4 + 4);
}

#[test]
fn motes_float_and_static_flickers() {
    let a = run(&dark(), &[("count", &[100.0])], 0.0);
    let lit = a.data.iter().filter(|p| p[0] > 0.1).count();
    assert!(lit > 50 && lit < 160 * 90 / 3, "{lit}");
    assert_ne!(a, run(&dark(), &[("count", &[100.0])], 1.0));
    assert_eq!(run(&dark(), &[("count", &[0.0])], 0.0), dark());
    let s1 = run(&dark(), &[("mode", &[1.0])], 0.0);
    let s2 = run(&dark(), &[("mode", &[1.0])], 1.0 / 24.0);
    assert_ne!(s1, s2, "new static every frame");
    assert!(s1.data.iter().all(|p| p[0] <= 0.05 * 0.65 + 0.35 + 1e-4));
}
