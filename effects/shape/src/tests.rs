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
    assert_eq!(flat_len(PARAMS), 1 + 2 + 8 + 4 + 1 + 4 + 1);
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
    let set = [("width", &[40.0][..]), ("height", &[40.0]), ("center", &[50.0, 50.0])];
    let o = run(&grey, &set);
    assert_eq!(o.data[50 * 100 + 50], [1.0, 0.8, 0.2, 1.0]);
    assert_eq!(o.data[5 * 100 + 5], [0.5, 0.5, 0.5, 1.0]);
    let mut cut = set.to_vec();
    cut.push(("composite", &[2.0]));
    let m = run(&grey, &cut);
    assert_eq!(m.data[5 * 100 + 5], [0.0; 4]);
    assert_eq!(m.data[50 * 100 + 50], [0.5, 0.5, 0.5, 1.0]);
}
