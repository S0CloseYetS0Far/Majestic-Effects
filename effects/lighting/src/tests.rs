use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let base: &[(&str, &[f64])] = &[("ambient", &[25.0]), ("intensity", &[130.0])];
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[base, set].concat());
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
    assert_eq!(flat_len(PARAMS), 1 + 2 + 2 + 4 + 4 + 6 + (1 + 2 + 2 + 4 + 3 + 4 + 2) + (1 + 4 + 2 + 2 + 3) + 2 * (1 + 1 + 1 + 4 + 1));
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

#[test]
fn second_light_ambient_colour_falloff_and_combine() {
    let base: &[(&str, &[f64])] = &[("light", &[10.0, 5.0]), ("target", &[25.0, 40.0]), ("cone", &[15.0])];
    let go = |set: &[(&str, &[f64])]| run(&grey(), &[base, set].concat());
    let one = go(&[]);
    let two = go(&[("light2On", &[1.0]), ("light2", &[90.0, 5.0]), ("target2", &[75.0, 40.0])]);
    let px = |i: &Image, x: usize| i.data[40 * 100 + x];
    assert!(px(&two, 75)[2] > px(&one, 75)[2] + 0.2);
    assert!(px(&go(&[("ambientColor", &[0.0, 0.0, 1.0, 1.0])]), 99)[0] < 0.01);
    assert!(px(&go(&[("falloff", &[2.0])]), 30)[0] != px(&one, 30)[0]);
    let only = go(&[("combine", &[1.0])]);
    assert!((px(&only, 99)[0] - 0.25).abs() < 1e-4, "the light alone: ambient");
    for m in 2..5 {
        assert_ne!(go(&[("combine", &[f64::from(m)])]), one, "{m}");
    }
    let relief = run(&grey(), &[("mode", &[1.0])]);
    assert_ne!(run(&grey(), &[("mode", &[1.0]), ("light2On", &[1.0])]), relief);
    for (w, h) in [(0, 0), (1, 1)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        for mode in [0.0, 1.0] {
            run(&img, &[("mode", &[mode]), ("light2On", &[1.0]), ("falloff", &[f64::NAN]), ("elevation2", &[1e30])]);
        }
    }
}

#[test]
fn all_lights_controls_and_more_lamps() {
    let spot: &[(&str, &[f64])] = &[("light", &[10.0, 5.0]), ("target", &[50.0, 40.0]), ("cone", &[20.0])];
    let go = |set: &[(&str, &[f64])]| run(&grey(), &[spot, set].concat());
    let plain = go(&[]);
    for (id, v) in [("allBright", &[50.0][..]), ("allColor", &[1.0, 0.0, 0.0, 1.0]), ("allShift", &[70.0, 40.0]), ("aimShift", &[70.0, 40.0])] {
        assert!(go(&[(id, v)]) != plain, "{id}");
    }
    let relief: &[(&str, &[f64])] = &[("mode", &[1.0])];
    let a = run(&grey(), relief);
    for (id, v) in [("diffuse", 30.0), ("shine1", 300.0), ("light3On", 1.0), ("light4On", 1.0), ("allBright", 50.0)] {
        assert!(run(&grey(), &[relief, &[(id, &[v])]].concat()) != a, "{id}");
    }
}
