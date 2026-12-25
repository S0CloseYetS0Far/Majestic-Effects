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
    // The original 15 values, then 7 newer controls and the two box counts.
    assert_eq!(flat_len(PARAMS), 15 + 7 + 2 + 1);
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

#[test]
fn line_weights_major_lines_and_exclusion() {
    let img = Image { width: 100, height: 100, data: vec![[1.0, 1.0, 1.0, 1.0]; 10_000] };
    let set: &[(&str, &[f64])] = &[("spacingX", &[20.0]), ("spacingY", &[20.0]), ("origin", &[0.0, 0.0]), ("width", &[2.0])];
    let empty = Image::new(100, 100);
    let go = |extra: &[(&str, &[f64])]| run(&empty, &[set, extra].concat());
    let a = |o: &Image, x: usize, y: usize| o.data[y * 100 + x][3];
    assert_eq!(a(&go(&[("vWidth", &[0.0])]), 20, 10), 0.0);
    assert!(a(&go(&[("vWidth", &[0.0])]), 10, 20) > 0.5);
    assert_eq!(a(&go(&[("hWidth", &[0.0])]), 10, 20), 0.0);
    let major = go(&[("majorEvery", &[2.0]), ("majorWidth", &[400.0])]);
    assert!(a(&major, 42, 10) > 0.5 && a(&major, 22, 10) == 0.0, "every second line is thick");
    let out = run(&img, &[set, &[("output", &[2.0][..])]].concat());
    assert!(out.data[10 * 100 + 20][0] < 0.6 && out.data[10 * 100 + 10][0] == 1.0, "white lines on white invert");
}

#[test]
fn tilt_and_swing_put_the_grid_in_perspective() {
    let empty = Image::new(200, 200);
    let set: &[(&str, &[f64])] = &[("style", &[3.0]), ("spacingX", &[20.0]), ("spacingY", &[20.0])];
    let flat = run(&empty, set);
    for id in ["tilt", "swing"] {
        let lean = run(&empty, &[set, &[(id, &[50.0][..])]].concat());
        assert_ne!(lean, flat, "{id}");
    }
    // Tilted back, the cells above the origin and below it differ in size: count the changes
    // along the middle column in each half.
    let lean = run(&empty, &[set, &[("tilt", &[60.0][..])]].concat());
    let changes = |from: usize| (from..from + 60).filter(|&y| (lean.data[y * 200 + 110][3] > 0.5) != (lean.data[(y + 1) * 200 + 110][3] > 0.5)).count();
    assert_ne!(changes(20), changes(119));
}

#[test]
fn hostile_values_do_not_panic() {
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            let small = Image { width: 7, height: 5, data: vec![[0.5, 0.5, 0.5, 1.0]; 35] };
            run(&small, &[(d.id, &[v, v, v, v][..n])]);
        }
    }
}

#[test]
fn background_brightness_dims_only_the_layer() {
    let grey = Image { width: 40, height: 30, data: vec![[0.5, 0.5, 0.5, 1.0]; 1200] };
    let flat = with(PARAMS, [40.0, 30.0], &[("bgBrightness", &[50.0])]);
    let mut o = grey.clone();
    let mut frame = Frame { width: 40, height: 30, pixels: &mut o.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(o.data.iter().any(|p| (p[0] - 0.25).abs() < 1e-5), "the layer at half");
    assert!(o.data.iter().all(|p| p[3] == 1.0));
}
