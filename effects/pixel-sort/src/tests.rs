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

fn g(v: f32) -> Px {
    [v, v, v, 1.0]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PixelSort");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6);
}

#[test]
fn runs_inside_the_range_sort_and_the_rest_stays() {
    let mut line = vec![g(0.1), g(0.7), g(0.3), g(0.5), g(0.95), g(0.6), g(0.4)];
    sort_line(&mut line, 0.25, 0.8, 0, 0, false);
    let v: Vec<f32> = line.iter().map(|p| p[0]).collect();
    assert_eq!(v, vec![0.1, 0.3, 0.5, 0.7, 0.95, 0.4, 0.6]);
    let mut line = vec![g(0.3), g(0.5), g(0.4)];
    sort_line(&mut line, 0.0, 1.0, 0, 0, true);
    assert_eq!(line.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0.5, 0.4, 0.3]);
}

#[test]
fn max_length_cuts_runs() {
    let mut line = vec![g(0.5), g(0.4), g(0.3), g(0.2)];
    sort_line(&mut line, 0.0, 1.0, 0, 2, false);
    assert_eq!(line.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0.4, 0.5, 0.2, 0.3]);
}

#[test]
fn hue_and_saturation_keys() {
    assert!(key(&[1.0, 0.0, 0.0, 1.0], 1) < key(&[0.0, 1.0, 0.0, 1.0], 1));
    assert!(key(&[0.0, 1.0, 0.0, 1.0], 1) < key(&[0.0, 0.0, 1.0, 1.0], 1));
    assert_eq!(key(&[0.5, 0.5, 0.5, 1.0], 2), 0.0);
    assert!((key(&[1.0, 0.0, 0.0, 1.0], 2) - 1.0).abs() < 1e-6);
}

#[test]
fn the_picture_keeps_its_pixels() {
    // A noisy picture (the test card is mostly sorted already).
    let mut card = Image::new(40, 30);
    for (i, p) in card.data.iter_mut().enumerate() {
        let v = ((i as f32 * 0.618).fract() * 0.9 + 0.05).min(1.0);
        *p = [v, (v * 7.0).fract(), 0.3, 1.0];
    }
    for dir in 0..4 {
        let out = run(&card, &[("direction", &[dir as f64]), ("lower", &[0.0]), ("upper", &[100.0])]);
        // Sorting only moves pixels: each row (or column) has the same total.
        let sum = |i: &Image| i.data.iter().map(|p| p[0] as f64).sum::<f64>();
        assert!((sum(&out) - sum(&card)).abs() < 1e-3, "dir {dir}");
        assert_ne!(out, card, "dir {dir}");
    }
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
}
