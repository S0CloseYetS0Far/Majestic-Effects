use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn blank() -> Image {
    Image {
        width: 160,
        height: 90,
        data: vec![[0.0; 4]; 160 * 90],
    }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_CloudsFX");
    assert_eq!(v["category"], "Majestic VFX");
    // The original 28 values, then 19 newer controls, then a switch, a colour and two sliders.
    assert_eq!(flat_len(PARAMS), 28 + 19 + 7 + 2);
}

#[test]
fn every_style_varies_and_fills() {
    for (st, name) in STYLES.iter().enumerate() {
        let o = run(&blank(), &[("style", &[st as f64]), ("size", &[40.0])], 1.0);
        assert!(
            o.data
                .iter()
                .all(|p| p[3] > 0.99 && p.iter().all(|v| v.is_finite())),
            "{name}"
        );
        // Some channel varies across the frame (Psyko keeps the sum of R, G, B constant).
        let range = |c: usize| {
            let (mn, mx) = o
                .data
                .iter()
                .fold((9.0f32, 0.0f32), |(a, b), p| (a.min(p[c]), b.max(p[c])));
            mx - mn
        };
        assert!(range(0).max(range(1)).max(range(2)) > 0.2, "{name}");
    }
}

#[test]
fn perspective_is_flat_below_the_horizon_and_clouds_evolve() {
    let o = run(&blank(), &[("style", &[1.0]), ("horizon", &[50.0])], 0.0);
    let c1 = [0.05f32, 0.08, 0.2];
    assert!(
        (o.data[80 * 160 + 10][0] - c1[0]).abs() < 1e-4,
        "below the horizon: Color 1"
    );
    let a = run(&blank(), &[], 0.0);
    let b = run(&blank(), &[], 5.0);
    assert_ne!(a, b);
    assert_eq!(
        ramp(&[[0.0; 4], [0.0; 4], [0.0; 4], [1.0; 4]], 1.0),
        [1.0; 4]
    );
}

#[test]
fn the_new_controls_work() {
    let go = |style: f64, set: &[(&str, &[f64])], t: f64| {
        let st = [style];
        let mut all: Vec<(&str, &[f64])> = vec![("style", &st), ("size", &[40.0])];
        all.extend_from_slice(set);
        run(&blank(), &all, t)
    };
    let each: [(f64, &str, f64); 19] = [
        (0.0, "useColor5", 1.0),
        (1.0, "swing", 30.0),
        (1.0, "lens", 200.0),
        (0.0, "freqY", 3.0),
        (0.0, "rotate", 30.0),
        (0.0, "phase", 0.3),
        (0.0, "colorNoise", 100.0),
        (2.0, "bandFreq", 200.0),
        (2.0, "freqRed", 200.0),
        (2.0, "freqGreen", 200.0),
        (2.0, "freqBlue", 200.0),
        (3.0, "innerRadius", 60.0),
        (1.0, "distance", 250.0),
        (1.0, "rotate", 20.0),
        (0.0, "brightness", 50.0),
        (0.0, "offset", 50.0),
        (0.0, "saturation", 0.0),
        (0.0, "hue", 90.0),
        (2.0, "phase", 0.3),
    ];
    for (style, id, v) in each {
        assert_ne!(go(style, &[(id, &[v])], 0.0), go(style, &[], 0.0), "{id} in style {style}");
    }
    for (style, id) in [(0.0, "driftY"), (0.0, "phaseSpeed"), (3.0, "spin")] {
        let still: &[(&str, &[f64])] = &[("speed", &[0.0])];
        let moving = [still, &[(id, &[30.0][..])]].concat();
        assert_eq!(go(style, still, 0.0), go(style, still, 0.33), "{id}");
        assert_ne!(go(style, &moving, 0.0), go(style, &moving, 0.33), "{id}");
    }
}

#[test]
fn add_and_difference_modes() {
    let grey = Image { width: 160, height: 90, data: vec![[0.25, 0.25, 0.25, 1.0]; 160 * 90] };
    let white = [1.0, 1.0, 1.0, 1.0];
    let set: &[(&str, &[f64])] = &[("color1", &white), ("color2", &white), ("color3", &white), ("color4", &white)];
    let px = |m: f64| run(&grey, &[set, &[("composite", &[m][..])]].concat(), 0.0).data[0][0];
    assert!((px(5.0) - 1.25).abs() < 1e-5 && (px(6.0) - 0.75).abs() < 1e-5);
}

#[test]
fn hostile_values_do_not_panic() {
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            for st in [0.0, 1.0, 2.0, 3.0] {
                let small = Image { width: 9, height: 5, data: vec![[0.0; 4]; 45] };
                run(&small, &[("style", &[st]), (d.id, &[v, v, v, v][..n])], 1.0);
            }
        }
    }
}

/// At full detail the clouds are built row by row or (turned) octave by octave: a full turn
/// takes the second way and gives the same picture.
#[test]
fn detailed_clouds_agree_and_take_any_size() {
    let set: &[(&str, &[f64])] = &[("complexity", &[10.0]), ("size", &[120.0])];
    let a = run(&blank(), set, 0.0);
    let b = run(&blank(), &[set, &[("rotate", &[360.0][..])]].concat(), 0.0);
    let worst = a.data.iter().zip(&b.data).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.05, "{worst}");
    for (w, h) in [(0, 0), (1, 1), (3, 2), (17, 9)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        for st in [0.0, 1.0, 2.0, 3.0] {
            for roll in [0.0, 25.0] {
                run(&img, &[("style", &[st]), ("complexity", &[10.0]), ("rotate", &[roll])], 1.0);
            }
        }
    }
}

#[test]
fn boiling_has_its_own_clock() {
    for style in [0.0, 1.0, 2.0, 3.0] {
        let go = |set: &[(&str, &[f64])], t: f64| {
            let st = [style];
            let mut all: Vec<(&str, &[f64])> = vec![("style", &st), ("size", &[40.0]), ("speed", &[0.0])];
            all.extend_from_slice(set);
            run(&blank(), &all, t)
        };
        assert_eq!(go(&[("boilSpeed", &[3.0])], 1.0), go(&[], 1.0), "no amount, no change");
        let boil: &[(&str, &[f64])] = &[("boilAmount", &[100.0])];
        assert_ne!(go(boil, 0.0), go(&[], 0.0), "{style}");
        assert_ne!(go(boil, 0.0), go(boil, 1.0), "{style}");
        let still: &[(&str, &[f64])] = &[("boilAmount", &[100.0]), ("boilSpeed", &[0.0])];
        assert_eq!(go(still, 0.0), go(still, 1.0), "{style}");
    }
}
