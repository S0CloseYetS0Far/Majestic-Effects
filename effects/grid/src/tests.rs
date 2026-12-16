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

fn black() -> Image {
    Image { width: 100, height: 100, data: vec![[0.0, 0.0, 0.0, 1.0]; 10_000] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Grid");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 9 + 2 + 4);
}

#[test]
fn lines_fall_every_spacing_from_the_origin() {
    let o = run(&black(), &[("spacingX", &[20.0]), ("spacingY", &[20.0]), ("origin", &[0.0, 0.0]), ("width", &[2.0]), ("softness", &[0.0])]);
    // Columns 19 and 20 straddle the line at x = 20; column 10 is between lines.
    assert!(o.data[5 * 100 + 20][0] > 0.9 && o.data[5 * 100 + 19][0] > 0.9);
    assert!(o.data[5 * 100 + 10][0] < 0.01);
    assert!(o.data[40 * 100 + 10][0] > 0.9 || o.data[39 * 100 + 10][0] > 0.9, "horizontal line at y = 40");
}

#[test]
fn dots_and_checkerboard() {
    assert!(coverage(1, 0.0, 0.0, 20.0, 20.0, 2.0, 8.0, 0.5) > 0.99);
    assert!(coverage(1, 10.0, 0.0, 20.0, 20.0, 2.0, 8.0, 0.5) < 0.01);
    let a = coverage(3, 5.0, 5.0, 20.0, 20.0, 2.0, 8.0, 0.5);
    let b = coverage(3, 25.0, 5.0, 20.0, 20.0, 2.0, 8.0, 0.5);
    assert!((a - b).abs() > 0.99, "{a} {b}");
}

#[test]
fn grid_only_is_transparent_between_lines_and_opacity_zero_does_nothing() {
    let o = run(&black(), &[("output", &[1.0]), ("origin", &[0.0, 0.0])]);
    assert_eq!(o.data[50 * 100 + 30][3], 0.0);
    assert_eq!(run(&black(), &[("opacity", &[0.0])]), black());
}
