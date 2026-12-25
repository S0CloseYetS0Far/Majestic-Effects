use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// Black to white, no dither, on a transparent frame.
fn bw(w: usize, h: usize, set: &[(&str, &[f64])]) -> Image {
    let mut all: Vec<(&str, &[f64])> = vec![
        ("startColor", &[0.0, 0.0, 0.0, 1.0]),
        ("endColor", &[1.0, 1.0, 1.0, 1.0]),
        ("dither", &[0.0]),
    ];
    all.extend_from_slice(set);
    run(&Image::new(w, h), &all)
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_ColorRamp");
    assert_eq!(v["category"], "Majestic VFX");
    // 9 one-value parameters, 2 points and 3 colours.
    // The original 25 values, then 9 newer controls.
    assert_eq!(flat_len(PARAMS), 25 + 9);
}

#[test]
fn linear_runs_from_start_to_end() {
    let out = bw(10, 101, &[]);
    // Default: top centre to bottom centre; t = (y + 0.5)/101.
    for y in [0usize, 25, 50, 100] {
        let want = (y as f32 + 0.5) / 101.0;
        let p = out.data[y * 10 + 3];
        assert!((p[0] - want).abs() < 1e-5 && p[3] == 1.0, "{y}: {p:?}");
        assert_eq!(out.data[y * 10], out.data[y * 10 + 9], "constant across");
    }
    // Clamped past the ends.
    let short = bw(4, 100, &[("start", &[2.0, 20.0]), ("end", &[2.0, 40.0])]);
    assert_eq!(short.data[4][0], 0.0);
    assert_eq!(short.data[99 * 4][0], 1.0);
}

#[test]
fn shapes() {
    let set = |shape: f64| {
        let s: &'static [f64] = Box::leak(Box::new([shape]));
        bw(
            101,
            101,
            &[
                ("shape", s),
                ("start", &[50.5, 50.5]),
                ("end", &[90.5, 50.5]),
            ],
        )
    };
    let at = |img: &Image, x: usize, y: usize| img.data[y * 101 + x][0];
    // Radial: equal at equal distances, 1 at the end point's distance.
    let radial = set(1.0);
    assert!((at(&radial, 70, 50) - at(&radial, 50, 30)).abs() < 1e-5);
    assert!((at(&radial, 70, 50) - 0.5).abs() < 1e-5);
    assert_eq!(at(&radial, 50, 95), 1.0);
    // Conical: 0 towards the end point, a quarter turn further on (clockwise in y-down) is ¼.
    let conical = set(2.0);
    assert!(at(&conical, 80, 50) < 1e-4);
    assert!((at(&conical, 50, 80) - 0.25).abs() < 1e-4);
    assert!((at(&conical, 20, 50) - 0.5).abs() < 1e-4);
    // Diamond: |u| + |v|, so (60, 60) and (70, 50) both read 0.5.
    let diamond = set(3.0);
    assert!((at(&diamond, 60, 60) - 0.5).abs() < 1e-5 && (at(&diamond, 70, 50) - 0.5).abs() < 1e-5);
    // Reflected: symmetric around the start.
    let refl = set(4.0);
    assert!((at(&refl, 30, 10) - at(&refl, 70, 10)).abs() < 1e-5 && at(&refl, 30, 10) > 0.4);
}

#[test]
fn repeat_mirror_and_offset() {
    assert_eq!(wrap(1.25, Repeat::None), 1.0);
    assert!((wrap(1.25, Repeat::Repeat) - 0.25).abs() < 1e-6);
    assert!((wrap(-0.25, Repeat::Repeat) - 0.75).abs() < 1e-6);
    assert!((wrap(1.25, Repeat::Mirror) - 0.75).abs() < 1e-6);
    assert!((wrap(-0.25, Repeat::Mirror) - 0.25).abs() < 1e-6);
    assert!((wrap(2.25, Repeat::Mirror) - 0.25).abs() < 1e-6);
    // Offset scrolls: 25 % shifts t by a quarter.
    let a = bw(2, 100, &[]);
    let b = bw(2, 100, &[("offset", &[25.0])]);
    assert!((b.data[60 * 2][0] - (a.data[60 * 2][0] - 0.25)).abs() < 1e-5);
}

#[test]
fn middle_stop_and_smooth() {
    let r = Ramp::new(
        [0.0, 0.0, 0.0, 1.0],
        Some(([1.0, 0.0, 0.0, 1.0], 0.25)),
        [0.0, 0.0, 1.0, 1.0],
        false,
    );
    assert_eq!(r.at(0.25), [1.0, 0.0, 0.0, 1.0]);
    assert!((r.at(0.125)[0] - 0.5).abs() < 1e-6);
    assert!((r.at(0.625)[2] - 0.5).abs() < 1e-6);
    let s = Ramp::new([0.0; 4], None, [1.0; 4], true);
    assert!((s.at(0.25)[0] - 0.15625).abs() < 1e-6, "3s² − 2s³");
    assert!((s.at(0.5)[0] - 0.5).abs() < 1e-6);
}

#[test]
fn fades_to_transparent_without_darkening() {
    let out = run(
        &Image::new(1, 100),
        &[
            ("startColor", &[1.0, 0.0, 0.0, 1.0]),
            ("endColor", &[0.0, 0.0, 0.0, 0.0]),
            ("dither", &[0.0]),
        ],
    );
    for p in &out.data {
        // Premultiplied red equals the alpha all the way: straight colour stays pure red.
        assert!((p[0] - p[3]).abs() < 1e-5, "{p:?}");
    }
}

#[test]
fn dither_is_about_one_step_and_unbiased() {
    let plain = bw(64, 64, &[]);
    let dithered = bw(64, 64, &[("dither", &[100.0])]);
    let mut sum = 0.0f64;
    for (a, b) in plain.data.iter().zip(&dithered.data) {
        let d = b[0] - a[0];
        assert!(d.abs() <= 1.0 / 255.0 + 1e-6);
        sum += d as f64;
    }
    assert!((sum / 4096.0).abs() < 2e-4, "{}", sum / 4096.0);
}

#[test]
fn fill_layer_shape_keeps_the_layer_alpha() {
    let card = test_card(false);
    let out = run(&card, &[("composite", &[1.0])]);
    for (a, b) in out.data.iter().zip(&card.data) {
        assert!((a[3] - b[3]).abs() < 1e-6);
    }
    // Replace fills everything; Opacity 0 changes nothing.
    assert!(run(&card, &[]).data.iter().all(|p| p[3] == 1.0));
    assert_eq!(run(&card, &[("opacity", &[0.0])]), card);
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("start", &[f64::NAN, 3.0][..])][..],
        &[("start", &[1e300, -1e300]), ("end", &[-1e300, 1e300])],
        &[
            ("start", &[5.0, 5.0]),
            ("end", &[5.0, 5.0]),
            ("shape", &[2.0]),
        ],
        &[
            ("offset", &[f64::INFINITY]),
            ("repeat", &[2.0]),
            ("shape", &[3.0]),
        ],
        &[
            ("startColor", &[f64::NAN, 1e300, -1.0, 1.0]),
            ("useMiddle", &[1.0]),
            ("middle", &[f64::NAN]),
        ],
    ] {
        for shape in 0..5 {
            let mut s: Vec<(&str, &[f64])> = set.to_vec();
            let sh: &'static [f64] = Box::leak(Box::new([shape as f64]));
            s.push(("shape", sh));
            let out = run(&card, &s);
            assert!(
                out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
                "{set:?} shape {shape}"
            );
        }
    }
    run(&Image::new(0, 0), &[]);
    run(&Image::new(1, 1), &[]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run(&card, &[]), run(&card, &[]));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        ("defaults", summary(&run(&card, &[]), 1.0)),
        (
            "radial_three_mirror_fill",
            summary(
                &run(
                    &card,
                    &[
                        ("shape", &[1.0]),
                        ("start", &[24.0, 16.0]),
                        ("end", &[34.0, 16.0]),
                        ("useMiddle", &[1.0]),
                        ("repeat", &[2.0]),
                        ("composite", &[1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "conical_overlay",
            summary(
                &run(
                    &card,
                    &[
                        ("shape", &[2.0]),
                        ("start", &[24.0, 16.0]),
                        ("composite", &[4.0]),
                        ("opacity", &[80.0]),
                    ],
                ),
                1.0,
            ),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "defaults",
        "1e214bff1f214bff1e214bff1e204bff1e214bff1e214bff1e214bff1e214bff1e214bff1e214bff1e214bff1e214bff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff3c2f48ff5a3d45ff5a3d45ff5a3d45ff5a3e45ff5a3d44ff5a3d45ff5a3d45ff5a3d44ff5a3d44ff5a3d45ff5a3d44ff5a3d45ff784c41ff784c41ff784c41ff784c41ff784c41ff784c41ff784c41ff784c42ff784c41ff784c41ff784c42ff784c41ff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3eff965a3effb4683bffb4693bffb4683bffb4693bffb4683bffb4683bffb4683bffb4693bffb4693bffb4683bffb4693bffb4683bffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738ffd27738fff08535fff08535fff08535fff08535fff08535fff08535fff08535fff08534fff08534fff08535fff08535fff08535ff",
    ),
    (
        "radial_three_mirror_fill",
        "cb4863ff732862ff301e54ff702761ffae366affc64465ffc64465ffae366aff702761ff2f1e53ff2c122e80000000009f3169ff341f55ff702761ffc64465ffe96d49fff27b40fff27b40ffe96d4affc64365ff702862ff120e298000000000732862ff3a2056ffae366affe96d4affec7146ffd04d60ffd04d60ffec7146ffe86d49ffae366aff2a122e80000000005a245dff51235bffc64465fff27a40ffd04d60ff7a2964ff7a2964ffd14d60fff27b40ffc64465ff3a143180000000005a245dff51235bffc64465fff27a40ffd04d60ff7a2964ff7a2964ffd04d60fff27b40ffc64465ff3a14318000000000732862ff3a2056ffae366affe96d4affec7146ffd04d60ffd04d60ffec7146ffe96d4affae3669ff2a122e800000000074244fbf26173fbf591e4abf98354bbfb15534bfb75d2fbfb75d2fbfb15534bf98354abf591e4abf0f0b1f6000000000b34056df692457df281a49df5d2254df942d5ddfaa385adfaa385adf942d5ddf5d2254df281a49df2810297000000000",
    ),
    (
        "conical_overlay",
        "0b0615ff0e0615ff110614ff150714ff190714ff1e0714ff240814ff2a0813ff2f0813ff350813ff1c040a80000000000b0619ff0e0619ffa6a2a8ffa7a2a8ff190718ff1e0718ff240817ff950e0fff980f0fff360817ff1d040b80000000000a061dff494455ffffffffffffffffff514555ff1d071cff25081bffff1507ffff1507ff39091aff1e040d80000000000a0621ff0c0621ffa5a1acffa6a1acff140621ff1a0620ff29081eff990f13ff9b1013ff3b091dff1f050f8000000000090526ff0b0526ff0d0526ff0f0526ff100526ff0e0527ff350a20ff360a20ff3a0920ff3e0921ff210510800000000008052aff0f3f2cff14782dff14782eff13782eff0f772fff497f25ff414424ff3d0a23ff410a24ff2205128000000000060422bf092123bf0c3d24bf0c3d24bf0b3d25bf0a3d25bf33421dbf31251dbf30081dbf32071dbf1a040f600000000007042ddf08042ddf09042ddf09042ddf09042edf09032edf330924df360924df390924df3c0925df1f04137000000000",
    ),
];

#[test]
fn the_new_controls_work() {
    let img = Image::new(64, 48);
    let radial: &[(&str, &[f64])] = &[("shape", &[1.0]), ("start", &[32.0, 24.0]), ("end", &[32.0, 48.0]), ("dither", &[0.0])];
    let go = |extra: &[(&str, &[f64])]| run(&img, &[radial, extra].concat());
    let at = |o: &Image, x: usize, y: usize| o.data[y * 64 + x];
    let plain = go(&[]);
    let inner = go(&[("inner", &[50.0])]);
    assert!((at(&inner, 32, 34)[0] - 0.06).abs() < 1e-5, "inside the inner radius: the start colour");
    let wide = go(&[("relWidth", &[200.0])]);
    assert!(at(&wide, 52, 24)[0] < at(&plain, 52, 24)[0] - 0.1);
    assert!((at(&wide, 32, 40)[0] - at(&plain, 32, 40)[0]).abs() < 1e-3, "along the axis (half a pixel off it) unchanged");
    let swapped = go(&[("swapColors", &[1.0])]);
    assert!((at(&swapped, 32, 24)[0] - at(&plain, 32, 47)[0]).abs() < 0.03);
    for (id, v) in [("brightness", 50.0), ("darks", 50.0), ("saturation", 0.0), ("hue", 90.0), ("noise", 50.0)] {
        assert_ne!(go(&[(id, &[v])]), plain, "{id}");
    }
    let grey = Image { width: 4, height: 4, data: vec![[0.25, 0.25, 0.25, 1.0]; 16] };
    let white = [1.0, 1.0, 1.0, 1.0];
    let px = |m: f64, bg: f64| {
        run(&grey, &[("startColor", &white), ("endColor", &white), ("dither", &[0.0]), ("composite", &[m]), ("bgBrightness", &[bg])]).data[0][0]
    };
    assert!((px(5.0, 100.0) - 1.25).abs() < 1e-5 && (px(6.0, 100.0) - 0.75).abs() < 1e-5 && (px(5.0, 0.0) - 1.0).abs() < 1e-5);
}


#[test]
fn every_control_survives_hostile_values() {
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            let small = Image { width: 7, height: 5, data: vec![[0.5, 0.5, 0.5, 1.0]; 35] };
            run(&small, &[(d.id, &[v, v, v, v][..n])]);
        }
    }
}
