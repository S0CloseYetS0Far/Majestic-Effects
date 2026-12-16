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

fn black() -> Image {
    Image { width: 200, height: 100, data: vec![[0.0, 0.0, 0.0, 1.0]; 20_000] }
}

fn lit(img: &Image) -> usize {
    img.data.iter().filter(|p| p[0] > 0.05).count()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Sparkles");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 10 + 4);
}

#[test]
fn sparkles_appear_and_twinkle() {
    let a = run(&black(), &[], 0.3);
    assert!(lit(&a) > 50, "{}", lit(&a));
    let b = run(&black(), &[], 0.7);
    assert_ne!(a, b, "they twinkle");
    assert_eq!(run(&black(), &[("count", &[0.0])], 0.3), black());
    assert_eq!(a, run(&black(), &[], 0.3), "repeatable");
}

#[test]
fn bright_areas_only_puts_them_on_highlights() {
    // Left half black, right half white: with Bright Areas every sparkle centre is on the right,
    // so the far left stays dark.
    let mut img = black();
    for y in 0..100 {
        for x in 100..200 {
            img.data[y * 200 + x] = [0.9, 0.9, 0.9, 1.0];
        }
    }
    let o = run(&img, &[("emit", &[1.0]), ("size", &[10.0])], 0.4);
    let left = (0..100).flat_map(|y| (0..85).map(move |x| (x, y))).filter(|(x, y)| o.data[y * 200 + x][0] > 0.05).count();
    assert_eq!(left, 0);
}

#[test]
fn twinkle_is_mostly_dark_with_flashes() {
    let samples: Vec<f32> = (0..1000).map(|i| twinkle(1.0, 0.1, i as f32 / 1000.0)).collect();
    let dark = samples.iter().filter(|v| **v < 0.05).count();
    assert!(dark > 450, "{dark}");
    assert!(samples.iter().cloned().fold(0.0, f32::max) > 0.99);
}
