use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let base: &[(&str, &[f64])] = &[("darkColor", &[0.0, 0.0, 0.0, 1.0])];
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[base, set].concat());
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
    assert_eq!(flat_len(PARAMS), flat_len(OWN) + 1 + flat_len(LIGHT) + flat_len(MORE));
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

#[test]
fn shift_dark_colour_complexity_and_wobble() {
    let pool = Image { width: 120, height: 80, data: vec![[0.0, 0.0, 0.0, 1.0]; 9600] };
    let go = |set: &[(&str, &[f64])]| run(&pool, &[&[("size", &[30.0][..])], set].concat(), 0.0);
    let plain = go(&[]);
    // Shift moves the net by the distance from the middle.
    let moved = go(&[("shift", &[70.0, 40.0])]);
    assert!((moved.data[40 * 120 + 70][0] - plain.data[40 * 120 + 60][0]).abs() < 0.02);
    let blue = go(&[("darkColor", &[0.0, 0.0, 0.5, 1.0])]);
    let low = |i: &Image| i.data.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
    assert!(low(&blue) > low(&plain) + 0.05);
    assert_ne!(go(&[("complexity", &[100.0])]), plain);
    assert_ne!(go(&[("wobble", &[100.0])]), plain);
    for (w, h) in [(0, 0), (1, 1)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        run(&img, &[("shift", &[f64::NAN, 1e30]), ("complexity", &[1e30])], 0.0);
    }
}

#[test]
fn blur_offset_and_blue_water() {
    let pool = Image { width: 120, height: 80, data: vec![[0.0, 0.0, 0.0, 1.0]; 9600] };
    let go = |set: &[(&str, &[f64])]| run(&pool, &[&[("size", &[30.0][..])], set].concat(), 0.0);
    let spread = |i: &Image| i.data.iter().map(|p| p[1]).fold(0.0f32, f32::max) - i.data.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    assert!(spread(&go(&[("rayBlur", &[5.0])])) < 0.7 * spread(&go(&[])));
    let blue: &[(&str, &[f64])] = &[("darkColor", &[0.0, 0.0, 0.5, 1.0])];
    assert!(go(&[blue, &[("darkOffset", &[50.0])]].concat()) != go(blue));
    // The table of points gives what single values give.
    let cells = Cells::new([0.0, 0.0], [6.0, 4.0], 0.7, 3);
    for i in 0..60 {
        let (u, v) = (i as f32 * 0.11, i as f32 * 0.07);
        assert_eq!(cells.walls(u, v), walls(u, v, 0.7, 3));
    }
}
