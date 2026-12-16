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

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Caustics");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 4);
}

#[test]
fn a_net_of_light_that_moves() {
    let vals: Vec<f32> = (0..400).map(|i| caustic((i % 20) as f32 * 0.11, (i / 20) as f32 * 0.13, 0.5, 4.0, 1)).collect();
    let bright = vals.iter().filter(|v| **v > 0.5).count();
    assert!(bright > 10 && bright < 300, "thin bright lines: {bright}");
    let pool = Image { width: 120, height: 80, data: vec![[0.0, 0.2, 0.4, 1.0]; 9600] };
    let a = run(&pool, &[("size", &[30.0])], 0.0);
    assert_ne!(a, run(&pool, &[("size", &[30.0])], 2.0));
    assert!(a.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    assert_eq!(run(&pool, &[("intensity", &[0.0])], 0.0), pool);
}
