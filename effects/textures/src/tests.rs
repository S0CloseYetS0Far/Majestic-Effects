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
    // 11 original parameters (18 values), 22 newer ones (one of them a colour), then two
    // switches, two colours and two sliders, then eight sliders.
    assert_eq!(flat_len(PARAMS), 18 + 22 + 3 + 12 + 8);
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

/// Every new control changes the picture of the textures it applies to.
#[test]
fn the_new_controls_work() {
    let base = |kind: f64, set: &[(&str, &[f64])], t: f64| {
        let k = [kind];
        let mut all: Vec<(&str, &[f64])> = vec![("size", &[30.0]), ("kind", &k)];
        all.extend_from_slice(set);
        run(&blank(), &all, t)
    };
    for (id, v) in [
        ("freqY", 3.0),
        ("rotate", 30.0),
        ("phase", 0.3),
        ("split", 30.0),
        ("warp", 100.0),
        ("thickness", 200.0),
        ("softness", 30.0),
        ("bands", 200.0),
        ("invert", 1.0),
        ("useMiddle", 1.0),
        ("brightness", 50.0),
        ("offset", 40.0),
        ("saturation", 0.0),
        ("hue", 90.0),
        ("glow", 100.0),
    ] {
        assert_ne!(base(9.0, &[(id, &[v])], 0.0), base(9.0, &[], 0.0), "{id}");
    }
    for kind in [3.0, 4.0, 8.0] {
        for (id, v) in [("thickness", 200.0), ("softness", 500.0)] {
            assert_ne!(base(kind, &[(id, &[v])], 0.0), base(kind, &[], 0.0), "{id} {kind}");
        }
    }
    assert_ne!(base(11.0, &[("lightAngle", &[90.0])], 0.0), base(11.0, &[], 0.0));
    assert_ne!(base(1.0, &[("moireX", &[1.0])], 0.0), base(1.0, &[], 0.0));
    assert_ne!(base(9.0, &[("useMiddle2", &[1.0])], 0.0), base(9.0, &[], 0.0));
    assert_ne!(base(9.0, &[("useMiddle3", &[1.0])], 0.0), base(9.0, &[], 0.0));
    for id in ["shiftX", "shiftY", "phaseSpeed"] {
        let still: &[(&str, &[f64])] = &[("speed", &[0.0])];
        let moving = [still, &[(id, &[1.0][..])]].concat();
        assert_eq!(base(9.0, still, 0.0), base(9.0, still, 0.4), "{id}");
        assert_ne!(base(9.0, &moving, 0.0), base(9.0, &moving, 0.4), "{id}");
    }
}

#[test]
fn add_difference_and_background_brightness() {
    let grey = Image { width: 40, height: 30, data: vec![[0.25, 0.25, 0.25, 1.0]; 1200] };
    let white: &[(&str, &[f64])] = &[("low", &[1.0, 1.0, 1.0, 1.0]), ("high", &[1.0, 1.0, 1.0, 1.0])];
    let px = |extra: &[(&str, &[f64])]| run(&grey, &[white, extra].concat(), 0.0).data[0][0];
    assert!((px(&[("composite", &[5.0])]) - 1.25).abs() < 1e-5);
    assert!((px(&[("composite", &[6.0])]) - 0.75).abs() < 1e-5);
    assert!((px(&[("composite", &[5.0]), ("bgBrightness", &[0.0])]) - 1.0).abs() < 1e-5);
}

#[test]
fn hostile_values_and_tiny_frames() {
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            let o = run(&blank(), &[(d.id, &[v, v, v, v][..n])], 1.0);
            assert_eq!(o.data.len(), 9600, "{}", d.id);
        }
    }
    let one = Image { width: 1, height: 1, data: vec![[0.0; 4]] };
    run(&one, &[("glow", &[100.0])], 0.0);
}

/// Full detail is built row by row or octave by octave: the same noise as one point at a time,
/// and safe on frames of any size.
#[test]
fn detailed_noise_matches_the_plain_formula() {
    let o = run(&blank(), &[("kind", &[10.0]), ("complexity", &[8.0])], 0.0);
    let g = Gradient::new(0);
    // `value` asks the noise one point at a time, which rounds negative coordinates more
    // coarsely: close, not equal.
    let mut sum = 0.0;
    let mut n = 0.0;
    for i in (0..9600).step_by(37) {
        let (u, v) = (((i % 120) as f32 + 0.5 - 60.0) / 120.0, ((i / 120) as f32 + 0.5 - 40.0) / 120.0);
        let want = 0.04 + 0.96 * value(10, u, v, 0.0, 8.0, &g, 0);
        assert!((o.data[i][0] - want).abs() < 0.05, "{i}: {} {want}", o.data[i][0]);
        sum += (o.data[i][0] - want).abs();
        n += 1.0;
    }
    assert!(sum / n < 0.008, "{}", sum / n);
    for (w, h) in [(0, 0), (1, 1), (3, 2), (17, 9)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        for kind in 0..KINDS.len() {
            run(&img, &[("kind", &[kind as f64]), ("complexity", &[8.0]), ("rotate", &[20.0]), ("warp", &[200.0])], 1.0);
            run(&img, &[("kind", &[kind as f64]), ("complexity", &[8.0])], 1.0);
        }
    }
}

#[test]
fn softness_and_glow_width_per_colour_and_weave_octaves() {
    let go = |kind: f64, set: &[(&str, &[f64])]| {
        let k = [kind];
        let mut all: Vec<(&str, &[f64])> = vec![("size", &[30.0]), ("kind", &k), ("low", &[0.0, 0.0, 0.0, 1.0]), ("high", &[1.0, 1.0, 1.0, 1.0])];
        all.extend_from_slice(set);
        run(&blank(), &all, 0.0)
    };
    for kind in [3.0, 4.0, 8.0] {
        // All three together are the same as Softness.
        let all = go(kind, &[("softnessR", &[300.0]), ("softnessG", &[300.0]), ("softnessB", &[300.0])]);
        assert_eq!(all, go(kind, &[("softness", &[300.0])]), "{kind}");
        // Only red softer: red changes, green and blue stay.
        let (plain, red) = (go(kind, &[]), go(kind, &[("softnessR", &[500.0])]));
        assert!(plain.data.iter().zip(&red.data).any(|(a, b)| (a[0] - b[0]).abs() > 0.05), "{kind}");
        assert!(plain.data.iter().zip(&red.data).all(|(a, b)| (a[1] - b[1]).abs() < 1e-5 && (a[2] - b[2]).abs() < 1e-5), "{kind}");
    }
    let (even, wide) = (go(8.0, &[("glow", &[100.0])]), go(8.0, &[("glow", &[100.0]), ("glowBlue", &[300.0])]));
    assert!(even.data.iter().zip(&wide.data).all(|(a, b)| a[0] == b[0] && a[1] == b[1]));
    assert!(even.data.iter().zip(&wide.data).any(|(a, b)| (a[2] - b[2]).abs() > 0.02));
    for id in ["weaveOctH", "weaveOctV"] {
        assert_ne!(go(5.0, &[(id, &[4.0])]), go(5.0, &[]), "{id}");
    }
    assert_eq!(go(0.0, &[("softnessR", &[500.0]), ("weaveOctH", &[4.0])]), go(0.0, &[]));
}
