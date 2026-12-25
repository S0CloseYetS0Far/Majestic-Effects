use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn grey() -> Image {
    Image { width: 160, height: 90, data: vec![[0.2, 0.2, 0.2, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LightLeak");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), (9 + 28 + 11 + 3) + 4 * (3 + 1 + 1) + 2 + 3 * 2);
}

#[test]
fn it_adds_warm_light_that_drifts() {
    let a = run(&grey(), &[], 1.0);
    let gain = a.data.iter().map(|p| p[0] - 0.2).sum::<f32>() / a.data.len() as f32;
    assert!(gain > 0.02, "{gain}");
    // Warm: more red than blue was added.
    let blue = a.data.iter().map(|p| p[2] - 0.2).sum::<f32>() / a.data.len() as f32;
    assert!(gain > blue);
    let b = run(&grey(), &[], 4.0);
    assert_ne!(a, b, "it drifts");
    assert_eq!(run(&grey(), &[("intensity", &[0.0])], 1.0), grey());
}

#[test]
fn light_is_smooth_and_finite() {
    let o = run(&grey(), &[("output", &[1.0])], 2.0);
    assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)));
    let w = 160;
    let worst = (1..w).map(|x| (o.data[45 * w + x][0] - o.data[45 * w + x - 1][0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.05, "no steps: {worst}");
}

fn light(set: &[(&str, &[f64])], t: f64) -> Image {
    let mut v = set.to_vec();
    v.push(("output", &[1.0]));
    let black = Image { width: 160, height: 90, data: vec![[0.0, 0.0, 0.0, 1.0]; 160 * 90] };
    run(&black, &v, t)
}

fn sum(i: &Image, c: usize) -> f32 {
    i.data.iter().map(|p| p[c]).sum()
}

#[test]
fn each_later_control_changes_the_light() {
    let base = light(&[], 1.3);
    let sets: [(&str, &[f64]); 13] = [
        ("leakColor", &[0.0, 1.0, 1.0, 1.0]),
        ("leakGamma", &[2.0]),
        ("leakGain", &[50.0]),
        ("leakLift", &[20.0]),
        ("coloring", &[1.0]),
        ("softness", &[30.0]),
        ("blobHeight", &[30.0]),
        ("blobAngle", &[90.0]),
        ("noiseAmp", &[100.0]),
        ("flickerRate", &[3.0]),
        ("jitter", &[20.0]),
        ("shift", &[120.0, 45.0]),
        ("glow", &[200.0]),
    ];
    for (id, v) in sets {
        let out = light(&[(id, v)], 1.3);
        assert!(out.data.iter().zip(&base.data).any(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 0.01), "{id} did nothing");
    }
    assert_eq!(sum(&light(&[("leakColor", &[0.0, 1.0, 1.0, 1.0])], 1.3), 0), 0.0);
    assert!(sum(&light(&[("glow", &[200.0])], 1.3), 0) > sum(&base, 0));
    assert!(sum(&light(&[("leakGamma", &[2.0])], 1.3), 2) > sum(&base, 2));
    assert!(sum(&light(&[("blobHeight", &[30.0])], 1.3), 0) < sum(&base, 0));
}

#[test]
fn noise_boils_on_its_own_and_tiny_frames_are_fine() {
    let still: [(&str, &[f64]); 4] = [("speed", &[0.0]), ("flicker", &[0.0]), ("noiseAmp", &[100.0]), ("noiseBoil", &[1.0])];
    assert_ne!(light(&still, 0.0), light(&still, 2.0));
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("noiseAmp", &[100.0]), ("glow", &[100.0]), ("softness", &[5.0])], 1.0);
    }
}

#[test]
fn each_colour_has_its_own_size_brightness_and_speed() {
    let base = run(&grey(), &[], 1.3);
    for id in ["size1", "size2", "size3", "bright1", "bright2", "bright3", "speed1", "speed2", "speed3"] {
        assert_ne!(run(&grey(), &[(id, &[250.0])], 1.3), base, "{id}");
    }
    let noisy: [(&str, &[f64]); 1] = [("noiseAmp", &[100.0])];
    assert_ne!(run(&grey(), &[noisy[0], ("noiseHeight", &[20.0])], 1.3), run(&grey(), &noisy, 1.3));
}

#[test]
fn each_colour_group_turns_and_moves_on_its_own() {
    let flat = |set: &[(&str, &[f64])]| with(PARAMS, [200.0, 100.0], set);
    let at = |set: &[(&str, &[f64])]| blobs(&Params::new(PARAMS, &flat(set)), 200.0, 100.0, 1.0);
    let plain = at(&[]);
    let moved = at(&[("shift2", &[150.0, 50.0]), ("angle2", &[90.0])]);
    assert_eq!(moved[0].c, plain[0].c);
    assert_eq!(moved[1].c, [plain[1].c[0] + 50.0, plain[1].c[1]]);
    assert_eq!(moved[0].cos, plain[0].cos);
    assert!((moved[1].cos - plain[1].cos).abs() > 1e-3 || (moved[1].sin - plain[1].sin).abs() > 1e-3);
}
