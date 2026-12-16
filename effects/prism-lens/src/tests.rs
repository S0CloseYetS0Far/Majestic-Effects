use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 120;
const H: usize = 80;

/// A dark frame with a bright spot left of centre.
fn picture() -> Image {
    let mut img = Image::new(W, H);
    for (i, p) in img.data.iter_mut().enumerate() {
        let (x, y) = (i % W, i / W);
        let spot = (x as i32 - 50).abs() < 4 && (y as i32 - 40).abs() < 4;
        *p = if spot { [1.0, 1.0, 1.0, 1.0] } else { [0.05, 0.05, 0.05, 1.0] };
    }
    img
}

fn run(set: &[(&str, &[f64])]) -> Image {
    let mut img = picture();
    let flat = with(PARAMS, [W as f64, H as f64], set);
    let mut frame = Frame { width: W, height: H, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PrismLens");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 20);
}

#[test]
fn polygon_radius_is_one_at_a_corner_and_cos_mid_edge() {
    assert!((polygon_radius(1.0, 0.0, 4.0) - 1.0).abs() < 1e-3);
    let mid = polygon_radius(1.0, 1.0, 4.0);
    assert!((mid - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "{mid}");
}

#[test]
fn the_spot_is_mirrored_into_the_facet() {
    // One facet centred at (80, 40), reflecting about the frame centre (60, 40): the spot 10 px
    // left of the centre shows 10 px right of the facet centre.
    let o = run(&[("mode", &[0.0]), ("position", &[80.0, 40.0]), ("size", &[30.0]), ("chroma", &[0.0])]);
    assert!(o.data[40 * W + 90][0] > 0.5, "{:?}", o.data[40 * W + 90]);
    assert!(o.data[40 * W + 70][0] < 0.1);
    // Outside any facet: unchanged.
    assert_eq!(o.data[5 * W + 5], [0.05, 0.05, 0.05, 1.0]);
}

#[test]
fn linear_and_radial_make_copies_and_only_shows_them_alone() {
    let count = |img: &Image| img.data.iter().filter(|p| p[0] > 0.3).count();
    let single = run(&[("mode", &[0.0]), ("combine", &[2.0])]);
    let line = run(&[("mode", &[1.0]), ("combine", &[2.0])]);
    let ring = run(&[("mode", &[2.0]), ("combine", &[2.0]), ("position", &[60.0, 40.0]), ("size", &[15.0])]);
    assert!(count(&line) > count(&single), "{} vs {}", count(&line), count(&single));
    assert!(count(&ring) > 0);
    assert_eq!(single.data[0][3], 0.0, "reflections only: transparent elsewhere");
}
