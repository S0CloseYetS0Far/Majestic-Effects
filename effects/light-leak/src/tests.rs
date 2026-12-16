use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn grey() -> Image {
    Image { width: 160, height: 90, data: vec![[0.2, 0.2, 0.2, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LightLeak");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 5 + 3 * 4 + 4);
}

#[test]
fn it_adds_warm_light_that_drifts() {
    let a = run(&grey(), &[], 1.0);
    let gain = a.data.iter().map(|p| p[0] - 0.2).sum::<f32>() / a.data.len() as f32;
    assert!(gain > 0.02, "{gain}");
    // Warm: more red than blue was added.
    let blue = a.data.iter().map(|p| p[2] - 0.2).sum::<f32>() / a.data.len() as f32;
    assert!(gain > blue);
    let b = run(&grey(), &[], 4.0);
    assert_ne!(a, b, "it drifts");
    assert_eq!(run(&grey(), &[("intensity", &[0.0])], 1.0), grey());
}

#[test]
fn light_is_smooth_and_finite() {
    let o = run(&grey(), &[("output", &[1.0])], 2.0);
    assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)));
    let w = 160;
    let worst = (1..w).map(|x| (o.data[45 * w + x][0] - o.data[45 * w + x - 1][0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.05, "no steps: {worst}");
}
