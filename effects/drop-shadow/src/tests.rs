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

/// A white square on transparent.
fn square() -> Image {
    let mut img = Image::new(100, 100);
    for y in 30..60 {
        for x in 30..60 {
            img.data[y * 100 + x] = [1.0; 4];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_DropShadow");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 4 + 7);
}

#[test]
fn the_shadow_falls_down_right_and_the_layer_stays_on_top() {
    let o = run(&square(), &[("softness", &[0.0]), ("distance", &[10.0]), ("opacity", &[100.0])]);
    // Down-right of the square (135°: about 7 px each way): shadow.
    assert!(o.data[64 * 100 + 64][3] > 0.9 && o.data[64 * 100 + 64][0] < 0.05);
    // Up-left: nothing.
    assert_eq!(o.data[27 * 100 + 27][3], 0.0);
    // The square itself is unchanged.
    assert_eq!(o.data[40 * 100 + 40], [1.0; 4]);
}

#[test]
fn softness_spread_and_shadow_only() {
    // A short, faint shadow (the defaults throw it past this small picture).
    let near: &[(&str, &[f64])] = &[("distance", &[15.0]), ("opacity", &[60.0])];
    let run = |img: &Image, set: &[(&str, &[f64])]| run(img, &[near, set].concat());
    let soft = run(&square(), &[("softness", &[20.0])]);
    let edge = soft.data[70 * 100 + 50][3];
    assert!(edge > 0.0 && edge < 0.6, "soft edge {edge}");
    let only = run(&square(), &[("only", &[1.0]), ("softness", &[0.0]), ("opacity", &[100.0])]);
    assert!(only.data[40 * 100 + 40][0] < 1e-6, "no layer");
    let spread = run(&square(), &[("softness", &[20.0]), ("spread", &[200.0])]);
    assert!(spread.data[70 * 100 + 50][3] > edge);
    assert_eq!(run(&square(), &[("opacity", &[0.0])]), square());
}

#[test]
fn the_layer_can_fade_over_its_shadow() {
    let set: &[(&str, &[f64])] = &[("softness", &[0.0]), ("distance", &[10.0]), ("opacity", &[100.0])];
    let gone = run(&square(), &[set, &[("layerOpacity", &[0.0][..])]].concat());
    let only = run(&square(), &[set, &[("only", &[1.0][..])]].concat());
    assert_eq!(gone, only);
    let half = run(&square(), &[set, &[("layerOpacity", &[50.0][..])]].concat());
    assert!((half.data[32 * 100 + 32][0] - 0.5).abs() < 1e-5);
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
