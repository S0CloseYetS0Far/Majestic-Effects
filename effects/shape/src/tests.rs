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

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Shape");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 1 + 2 + 8 + 4 + 1 + 4 + 1 + 7 + 1 + 1);
}

#[test]
fn distances_are_negative_inside_and_zero_on_the_edge() {
    assert!((sdf(0, [50.0, 0.0], 50.0, 30.0, 5, 0.5, 0.0)).abs() < 1e-4);
    assert!(sdf(0, [0.0, 0.0], 50.0, 30.0, 5, 0.5, 0.0) < 0.0);
    assert!((sdf(1, [0.0, 30.0], 50.0, 30.0, 5, 0.5, 0.0)).abs() < 1e-3);
    // A pentagon's top point is on its circumcircle; the polygon's flat side is at the apothem.
    assert!(sdf(2, [0.0, -40.0], 40.0, 40.0, 5, 0.5, 0.0).abs() < 1e-3, "the top corner");
    assert!(sdf(2, [0.0, -41.0], 40.0, 40.0, 5, 0.5, 0.0) > 0.0);
    assert!(sdf(3, [0.0, -39.0], 40.0, 40.0, 5, 0.5, 0.0) < 0.0, "inside the star's top point");
    assert!(sdf(3, [0.0, 30.0], 40.0, 40.0, 5, 0.5, 0.0) > 0.0, "between two points at the bottom");
    assert!(sdf(4, [0.0, 0.0], 40.0, 40.0, 5, 0.5, 0.0) > 0.0, "the ring's hole");
}

#[test]
fn it_draws_over_alone_and_as_a_matte() {
    let grey = Image { width: 100, height: 100, data: vec![[0.5, 0.5, 0.5, 1.0]; 10_000] };
    let set = [("width", &[40.0][..]), ("height", &[40.0]), ("center", &[50.0, 50.0]), ("fill", &[1.0, 0.8, 0.2, 1.0])];
    let o = run(&grey, &set);
    assert_eq!(o.data[50 * 100 + 50], [1.0, 0.8, 0.2, 1.0]);
    assert_eq!(o.data[5 * 100 + 5], [0.5, 0.5, 0.5, 1.0]);
    let mut cut = set.to_vec();
    cut.push(("composite", &[2.0]));
    let m = run(&grey, &cut);
    assert_eq!(m.data[5 * 100 + 5], [0.0; 4]);
    assert_eq!(m.data[50 * 100 + 50], [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn swirl_circle_background_and_blend_modes() {
    let empty = Image::new(100, 100);
    let set: &[(&str, &[f64])] = &[("width", &[60.0]), ("height", &[60.0])];
    let go = |extra: &[(&str, &[f64])]| run(&empty, &[set, extra].concat());
    let star: &[(&str, &[f64])] = &[("shape", &[3.0])];
    assert_ne!(go(&[star, &[("swirl", &[1.0][..])]].concat()), go(star));
    // Fully rounded, a rectangle is the circle inside it.
    let round = go(&[("circle", &[100.0])]);
    assert_eq!(round.data[22 * 100 + 22][3], 0.0);
    assert!(go(&[]).data[22 * 100 + 22][3] > 0.9 && round.data[50 * 100 + 50][3] > 0.9);
    let bg = go(&[("background", &[0.0, 0.0, 1.0, 1.0]), ("backgroundOpacity", &[100.0])]);
    assert_eq!(bg.data[0], [0.0, 0.0, 1.0, 1.0]);
    let grey = Image { width: 100, height: 100, data: vec![[0.5, 0.5, 0.5, 1.0]; 10_000] };
    let red = |mode: f64| run(&grey, &[set, &[("composite", &[mode][..])]].concat()).data[50 * 100 + 50][0];
    for (mode, want) in [(3.0, 0.5), (4.0, 1.5), (5.0, 1.0), (6.0, 0.5), (7.0, 1.0)] {
        assert!((red(mode) - want).abs() < 1e-5, "{mode}: {}", red(mode));
    }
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
fn rotating_before_stretching_keeps_the_box() {
    let img = Image { width: 80, height: 60, data: vec![[0.0; 4]; 4800] };
    let set: &[(&str, &[f64])] = &[("width", &[60.0]), ("height", &[20.0])];
    let a = run(&img, set);
    let b = run(&img, &[set, &[("innerRotation", &[45.0][..])]].concat());
    assert_ne!(a, b);
    // A diamond in the same 60 x 20 box: the middle of the sides stays, the corners empty.
    assert!(b.data[30 * 80 + 40][3] > 0.99 && b.data[22 * 80 + 13][3] < 0.01 && a.data[22 * 80 + 13][3] > 0.99);
}

#[test]
fn background_brightness_dims_only_the_layer() {
    let grey = Image { width: 40, height: 30, data: vec![[0.5, 0.5, 0.5, 1.0]; 1200] };
    let flat = with(PARAMS, [40.0, 30.0], &[("width", &[10.0]), ("height", &[10.0]), ("bgBrightness", &[50.0])]);
    let mut o = grey.clone();
    let mut frame = Frame { width: 40, height: 30, pixels: &mut o.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(o.data.iter().any(|p| (p[0] - 0.25).abs() < 1e-5), "the layer at half");
    assert!(o.data.iter().all(|p| p[3] == 1.0));
}
