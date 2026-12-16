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
    Image { width: 160, height: 90, data: vec![[0.0, 0.0, 0.0, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_BokehLights");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 7 + 2 * 4 + 2);
}

#[test]
fn discs_are_flat_with_a_brighter_rim_and_a_soft_edge() {
    assert!((disc(0.2, 0.0, 0, 0.08) - 1.0).abs() < 1e-5);
    assert!(disc(0.9, 0.0, 0, 0.05) > 1.0, "rim brighter than the middle");
    assert_eq!(disc(1.1, 0.0, 0, 0.08), 0.0);
    // A hexagon's corner reaches further than its flat side.
    assert!(disc(0.97, 0.0, 6, 0.05) > disc(0.97, std::f32::consts::PI / 6.0, 6, 0.05));
}

#[test]
fn bokeh_drifts_and_flashes_pop() {
    let a = run(&black(), &[("size", &[20.0])], 0.0);
    assert!(a.data.iter().filter(|p| p[0] > 0.05).count() > 200);
    assert_ne!(a, run(&black(), &[("size", &[20.0])], 2.0));
    assert_eq!(run(&black(), &[("count", &[0.0])], 0.0), black());
    let lit = (0..40).filter(|i| run(&black(), &[("mode", &[1.0]), ("size", &[10.0])], *i as f64 / 24.0).data.iter().any(|p| p[0] > 0.5)).count();
    assert!(lit > 5 && lit < 40, "flashes come and go: {lit}");
}
