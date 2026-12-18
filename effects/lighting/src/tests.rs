use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn grey() -> Image {
    Image { width: 100, height: 80, data: vec![[0.5, 0.5, 0.5, 1.0]; 8000] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Lighting");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 1 + 2 + 2 + 4 + 4 + 6);
}

#[test]
fn the_spot_lights_the_target_and_leaves_the_rest_at_ambient() {
    assert!((spot([50.0, 40.0], [0.0, 0.0], [50.0, 40.0], 25.0, 0.4) - 1.0).abs() < 1e-5);
    assert_eq!(spot([99.0, 0.0], [0.0, 0.0], [50.0, 40.0], 10.0, 0.4), 0.0);
    let o = run(&grey(), &[("light", &[10.0, 5.0]), ("target", &[50.0, 40.0]), ("cone", &[20.0])]);
    assert!(o.data[40 * 100 + 50][0] > 0.55, "lit: {}", o.data[40 * 100 + 50][0]);
    assert!((o.data[79 * 100 + 99][0] - 0.125).abs() < 1e-4, "ambient 25 %");
}

#[test]
fn light_3d_lights_slopes_facing_the_light() {
    // A ramp rising to the right faces left (its normal tilts towards −x): light from the left
    // lights it more than light from the right.
    let mut ramp = Image::new(60, 20);
    for y in 0..20 {
        for x in 0..60 {
            let v = 0.2 + x as f32 / 100.0;
            ramp.data[y * 60 + x] = [v, v, v, 1.0];
        }
    }
    let right = run(&ramp, &[("mode", &[1.0]), ("azimuth", &[90.0]), ("depth", &[20.0]), ("shine", &[0.0])]);
    let left = run(&ramp, &[("mode", &[1.0]), ("azimuth", &[270.0]), ("depth", &[20.0]), ("shine", &[0.0])]);
    assert!(left.data[10 * 60 + 30][0] > right.data[10 * 60 + 30][0]);
    let card = test_card(false);
    let o = run(&card, &[("mode", &[1.0])]);
    assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
}
