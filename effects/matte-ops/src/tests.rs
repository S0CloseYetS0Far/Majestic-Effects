use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// A red square on transparent.
fn square() -> Image {
    let mut img = Image::new(80, 40);
    for y in 0..40 {
        for x in 30..50 {
            img.data[y * 80 + x] = [1.0, 0.0, 0.0, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_MatteOps");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 16);
}

#[test]
fn defaults_leave_the_layer_alone() {
    assert_eq!(run(&square(), &[]), square());
}

#[test]
fn grow_keeps_the_colour_and_shrink_trims() {
    let g = run(&square(), &[("grow", &[6.0])]);
    let p = g.data[20 * 80 + 26];
    assert!(p[3] > 0.9 && p[0] > 0.9 && p[1] < 0.01, "grown edge is red, not black: {p:?}");
    let s = run(&square(), &[("grow", &[-6.0])]);
    assert!(s.data[20 * 80 + 33][3] < 0.1 && s.data[20 * 80 + 40][3] > 0.99);
}

#[test]
fn luminance_invert_and_matte_output() {
    let mut img = Image::new(10, 1);
    for (x, p) in img.data.iter_mut().enumerate() {
        let v = x as f32 / 9.0;
        *p = [v, v, v, 1.0];
    }
    let l = run(&img, &[("matte", &[1.0])]);
    assert!((l.data[9][3] - 1.0).abs() < 1e-5 && l.data[0][3] < 1e-5);
    let m = run(&img, &[("matte", &[1.0]), ("invert", &[1.0]), ("output", &[1.0])]);
    assert!((m.data[0][0] - 1.0).abs() < 1e-5 && m.data[9][0] < 1e-5 && m.data[0][3] == 1.0);
}

#[test]
fn the_matte_can_come_out_as_alpha() {
    let o = run(&square(), &[("output", &[2.0])]);
    assert_eq!(o.data[20 * 80 + 40], [1.0; 4]);
    assert_eq!(o.data[0], [0.0; 4]);
}

#[test]
fn noise_shape_and_blur_shape() {
    let rough: &[(&str, &[f64])] = &[("noise", &[6.0]), ("noiseSize", &[8.0]), ("softness", &[1.0])];
    let base = run(&square(), rough);
    for (id, v) in [("noiseOctaves", 1.0), ("noiseWide", 400.0), ("noiseShiftX", 13.0), ("noiseShiftY", 13.0)] {
        let v = [v];
        let mut set = rough.to_vec();
        set.push((id, &v[..]));
        assert_ne!(run(&square(), &set), base, "{id}");
    }
    let gauss = run(&square(), &[("postBlur", &[4.0])]);
    for shape in [1.0, 2.0] {
        let o = run(&square(), &[("postBlur", &[4.0]), ("blurShape", &[shape])]);
        assert!(o != gauss && o.data[20 * 80 + 28][3] > 0.02 && o.data[20 * 80 + 28][3] < 0.6, "{shape}");
    }
}

#[test]
fn unmultiplied_output_keeps_the_colour_in_soft_edges() {
    let mut img = Image { width: 4, height: 4, data: vec![[0.4, 0.2, 0.0, 0.5]; 16] };
    img.data[0] = [0.0; 4];
    let o = run(&img, &[("output", &[3.0])]);
    assert!((o.data[5][0] - 0.8).abs() < 1e-5 && (o.data[5][3] - 0.5).abs() < 1e-5, "{:?}", o.data[5]);
}
