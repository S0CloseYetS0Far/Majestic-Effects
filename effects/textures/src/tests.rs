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

fn blank() -> Image {
    Image { width: 120, height: 80, data: vec![[0.0; 4]; 9600] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Textures");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 1 + 1 + 2 + 2 + 2 * 4 + 1 + 1 + 1 + 1);
}

#[test]
fn every_texture_has_variety_and_stays_in_range() {
    let g = Gradient::new(3);
    for (k, name) in KINDS.iter().enumerate() {
        let vals: Vec<f32> = (0..400).map(|i| value(k, (i % 20) as f32 * 0.173, (i / 20) as f32 * 0.191, 0.4, 3.0, &g, 3)).collect();
        assert!(vals.iter().all(|v| (0.0..=1.0).contains(v)), "{name}");
        let (mn, mx) = vals.iter().fold((1.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(mx - mn > 0.3, "{name}: {mn}..{mx}");
    }
}

#[test]
fn it_fills_the_layer_and_evolves() {
    let a = run(&blank(), &[("kind", &[9.0])], 0.0);
    assert!(a.data.iter().all(|p| p[3] > 0.99), "Replace fills the buffer");
    let b = run(&blank(), &[("kind", &[9.0])], 2.0);
    assert_ne!(a, b);
    assert_eq!(run(&blank(), &[("kind", &[9.0]), ("speed", &[0.0])], 0.0), run(&blank(), &[("kind", &[9.0]), ("speed", &[0.0])], 5.0));
    assert_eq!(run(&blank(), &[("opacity", &[0.0])], 0.0), blank());
}

#[test]
fn worley_distances_are_ordered() {
    for i in 0..200 {
        let (f1, f2, _) = worley(i as f32 * 0.37, i as f32 * 0.21, 9);
        assert!(f1 <= f2 && f1 < 1.5);
    }
}
