use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// Left half mid grey, right half near white.
fn halves() -> Image {
    let mut img = Image::new(60, 30);
    for y in 0..30 {
        for x in 0..60 {
            let v = if x >= 30 { 0.98 } else { 0.5 };
            img.data[y * 60 + x] = [v, v, v, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Zebra");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 4);
}

#[test]
fn zebra_stripes_only_the_bright_side() {
    let img = halves();
    let o = run(&img, &[]);
    assert!((0..30).all(|y| (0..30).all(|x| o.data[y * 60 + x] == img.data[y * 60 + x])));
    let right: Vec<f32> = (30..60).map(|x| o.data[15 * 60 + x][0]).collect();
    assert!(right.contains(&0.0) && right.contains(&1.0), "black and white stripes");
    let hot = run(&img, &[("mode", &[2.0])]);
    assert_eq!(hot.data[15 * 60 + 45], [1.0, 0.0, 0.8, 1.0]);
}

#[test]
fn bad_colors_and_clamp() {
    assert!(is_bad([1.2, 0.5, 0.5], 0.8));
    assert!(is_bad([0.9, 0.0, 0.0], 0.8));
    assert!(!is_bad([0.6, 0.4, 0.3], 0.8));
    let c = clamp_chroma([1.0, 0.0, 0.0], 0.5);
    let chroma = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    assert!((chroma - 0.5).abs() < 1e-4 && c[0] > c[1]);
    assert_eq!(clamp_chroma([0.4, 0.4, 0.4], 0.1), [0.4, 0.4, 0.4]);
    // Alpha and transparent pixels are left alone.
    let img = Image { width: 1, height: 1, data: vec![[0.0; 4]] };
    assert_eq!(run(&img, &[("mode", &[4.0])]), img);
}
