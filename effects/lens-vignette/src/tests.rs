use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn grey(w: usize, h: usize, v: f32) -> Image {
    Image {
        width: w,
        height: h,
        data: vec![[v, v, v, 1.0]; w * h],
    }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LensVignette");
    assert_eq!(v["category"], "Majestic VFX");
    // 5 one-value parameters, a point and a colour, then 7 more values.
    assert_eq!(flat_len(PARAMS), 13 + 7);
}

#[test]
fn zero_amount_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[("amount", &[0.0])]), card);
}

#[test]
fn the_centre_stays_and_the_corners_darken_by_the_amount() {
    let img = grey(160, 90, 0.8);
    let out = run(&img, 1.0, &[]);
    assert!(
        (out.data[45 * 160 + 80][0] - 0.8).abs() < 1e-6,
        "centre untouched"
    );
    // Corners are at e ≈ 1, past Size + Feather/2 = 1.05? No: 0.75 + 0.3 = 1.05, so almost
    // fully vignetted: 50 % darker.
    let corner = out.data[0][0];
    assert!(corner < 0.8 * 0.56 && corner > 0.8 * 0.45, "{corner}");
    // Darker all the way out along a row.
    for x in 80..159 {
        assert!(out.data[45 * 160 + x + 1][0] <= out.data[45 * 160 + x][0] + 1e-6);
    }
    // Alpha untouched.
    assert!(out.data.iter().all(|p| p[3] == 1.0));
}

#[test]
fn roundness_picks_frame_shape_or_circle() {
    let (w, h) = (200, 100);
    let img = grey(w, h, 1.0);
    let set = |r: f64| {
        run(
            &img,
            1.0,
            &[("roundness", &[r]), ("size", &[50.0]), ("feather", &[40.0])],
        )
    };
    // Frame-shaped: the middle of the top edge and the middle of the left edge match.
    let frame = set(0.0);
    let (top, left) = (frame.data[100][0], frame.data[50 * w][0]);
    assert!((top - left).abs() < 0.02, "{top} vs {left}");
    // Circle: points at the same distance from the centre match.
    let circle = set(100.0);
    let (right40, down40) = (circle.data[50 * w + 139][0], circle.data[89 * w + 100][0]);
    assert!((right40 - down40).abs() < 0.02, "{right40} vs {down40}");
}

#[test]
fn natural_falloff_is_half_at_size_and_follows_cos4() {
    let f = Falloff::new(true, 0.6, 0.0);
    assert!((f.at(0.6) - 0.5).abs() < 1e-5);
    assert_eq!(f.at(0.0), 0.0);
    // 1 − cos⁴(atan(k·e)).
    let Falloff::Natural { k2 } = f else { panic!() };
    for e in [0.1f32, 0.4, 0.9, 1.3] {
        let theta = (k2.sqrt() * e).atan();
        assert!((f.at(e) - (1.0 - theta.cos().powi(4))).abs() < 1e-5);
    }
    let s = Falloff::new(false, 0.5, 0.2);
    assert_eq!(s.at(0.39), 0.0);
    assert_eq!(s.at(0.61), 1.0);
    assert!((s.at(0.5) - 0.5).abs() < 1e-6);
    // Feather 0 is a hard edge, without dividing by zero.
    let hard = Falloff::new(false, 0.5, 0.0);
    assert_eq!((hard.at(0.49), hard.at(0.51)), (0.0, 1.0));
}

#[test]
fn colour_tints_and_negative_amount_brightens() {
    let img = grey(80, 80, 0.5);
    let white = run(
        &img,
        1.0,
        &[
            ("amount", &[100.0]),
            ("color", &[1.0, 1.0, 1.0, 1.0]),
            ("size", &[20.0]),
            ("feather", &[10.0]),
        ],
    );
    assert!(
        (white.data[0][0] - 1.0).abs() < 1e-5,
        "fades to white at the corner"
    );
    let lift = run(
        &img,
        1.0,
        &[
            ("amount", &[-60.0]),
            ("size", &[20.0]),
            ("feather", &[10.0]),
        ],
    );
    assert!((lift.data[0][0] - 0.8).abs() < 1e-5, "0.5 × 1.6");
    assert!((lift.data[40 * 80 + 40][0] - 0.5).abs() < 1e-6);
}

#[test]
fn premultiplied_and_transparent_pixels_are_handled() {
    let card = test_card(false);
    let out = run(
        &card,
        1.0,
        &[("amount", &[100.0]), ("color", &[1.0, 0.5, 0.0, 1.0])],
    );
    for (o, i) in out.data.iter().zip(&card.data) {
        assert_eq!(o[3], i[3]);
        if i[3] == 0.0 {
            assert_eq!(*o, *i);
        }
        assert!(o[0] <= o[3] + 1e-6 && o[1] <= o[3] + 1e-6, "{o:?}");
    }
}

#[test]
fn resolution_does_not_change_the_look() {
    let full = run(&grey(200, 120, 0.9), 1.0, &[]);
    let half = run(&grey(100, 60, 0.9), 0.5, &[]);
    for y in 0..60 {
        for x in 0..100 {
            let f = (full.data[2 * y * 200 + 2 * x][0]
                + full.data[(2 * y + 1) * 200 + 2 * x + 1][0])
                / 2.0;
            assert!((half.data[y * 100 + x][0] - f).abs() < 0.01);
        }
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("amount", &[f64::NAN][..])][..],
        &[("size", &[1e300]), ("feather", &[f64::INFINITY])],
        &[("center", &[f64::NAN, 1.0])],
        &[("center", &[1e30, -1e30]), ("falloff", &[1.0])],
        &[("color", &[f64::NAN, 1e300, -1.0, 1.0])],
    ] {
        let out = run(&card, 1.0, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), 1.0, &[]);
    run(&Image::new(1, 1), 1.0, &[]);
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        ("defaults", summary(&run(&card, 1.0, &[]), 1.0)),
        (
            "natural_offcentre",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("falloff", &[1.0]),
                        ("size", &[40.0]),
                        ("center", &[14.0, 10.0]),
                        ("amount", &[90.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "tinted_frame_shape",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("roundness", &[0.0]),
                        ("color", &[0.3, 0.1, 0.0, 1.0]),
                        ("size", &[55.0]),
                        ("feather", &[20.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "brighten",
            summary(&run(&card, 1.0, &[("amount", &[-80.0])]), 1.0),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "defaults",
        "080614ff0c0717ff10081bff15091dff190a1fff1d0a20ff200a20ff220a1fff23091dff22081bff10040c80000000000a071bff0e0820ff9d9aa3ffa6a2abff1b0a27ff1e0a27ff210a27ff921219ff921219ff270924ff13041180000000000b0823ff47435afffbfbfbffffffffff544762ff1e0a2eff210a2effff1a0dffff190dff2a0a2dff15051580000000000b082aff100a31ffa6a3b3ffa8a3b4ff1b0a34ff1e0a34ff210a34ff921221ff931221ff2a0a34ff16051980000000000b082fff100a37ff140a3aff180a3aff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2a0a3aff16051c80000000000b0831ff173e3dff237b45ff257e46ff277e46ff287e46ff2a7e46ff284443ff270a41ff2a0a40ff15051e8000000000070525bf0e202dbf163f33bf184136bf1a4237bf1c4237bf1d4237bf1d2536bf1d0834bf1e0731bf0e03176000000000070528df0a062fdf0e0736df12083cdf16083fdf190941df1c0941df1e083fdf1e083cdf1e0736df0e03197000000000",
    ),
    (
        "natural_offcentre",
        "06040fff090612ff0d0715ff100716ff110715ff100612ff0f040fff0c040bff0b0309ff090207ff0401038000000000070515ff0c071bff908d95ff9a969eff160821ff15071bff120515ff3b070aff2d0508ff0a0209ff050104800000000008061aff3e3a4effeaeaeafffbfbfbff50445cff160822ff13061aff6c0b05ff500804ff0a020bff050105800000000007051cff0c0724ff908d99ff9a96a4ff16082bff150724ff12051cff3b070dff2d050aff0a020cff050105800000000006041aff090620ff0d0725ff100727ff110725ff100620ff0f041aff0c0414ff0b0310ff09020dff0401068000000000050316ff0a1a1bff0f341fff113621ff11341fff102f1cff0e2818ff0b1313ff09020fff08020dff040106800000000003020ebf050c10bf081712bf081812bf091712bf081511bf08130fbf07090cbf06020bbf060109bf030104600000000002020edf03020fdf040210df050210df050210df06020fdf06020edf06020ddf06010bdf06010adf0301057000000000",
    ),
    (
        "tinted_frame_shape",
        "2d1210ff2f1210ff301210ff321211ff321112ff321113ff331113ff371112ff3a1211ff3c1210ff1e090880000000002d1214ff2f1214ff8a746fffa09395ff1e0b25ff1f0b26ff220b26ff941317ff921413ff381018ff1e090a80000000002d1217ff533d42ffefebe9ffffffffff544762ff1e0a2eff210a2effff1a0dffff1a0dff2e0c2aff1b071080000000002c121bff1e0e29ffa6a3b3ffa8a3b4ff1b0a34ff1e0a34ff210a34ff921221ff931221ff2b0a34ff18061780000000002c121eff1e0e2eff150a3aff180a3aff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3aff18061a80000000002d1220ff2d3429ff266f3fff257e46ff277e46ff287e46ff2a7e46ff284443ff270a41ff2e0c3bff1b07168000000000220d1bbf251d1bbf253622bf1f412ebf1c4234bf1c4236bf1e4236bf1f2533bf22092cbf2a0c21bf17070d6000000000281022df291022df2a1022df2c1022df2c0f24df2c0f26df2e0f26df300f24df331022df341022df1b08117000000000",
    ),
    (
        "brighten",
        "171136ff190f31ff1b0d2bff1c0c27ff1d0b24ff200b23ff230b23ff280b24ff2f0c27ff380d2bff2007188000000000150f3bff160d33ffb6b2beffaba6b1ff1b0a27ff1e0a27ff210a27ff921219ff95121aff300b2cff1c06188000000000130e3fff544f6effffffffffffffffff544762ff1e0a2eff210a2effff1a0dffff1a0dff2c0a2fff1906198000000000120d45ff130b39ffa8a4b5ffa8a3b4ff1b0a34ff1e0a34ff210a34ff921221ff931221ff2b0a34ff18051c8000000000120d4dff130b40ff140a3bff180a3aff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3bff18051f8000000000130e5aff1d4e4eff258348ff257e46ff277e46ff287e46ff2a7e46ff284443ff270a41ff2c0a43ff1906248000000000100b4fbf152c45bf19463dbf194238bf1a4237bf1c4237bf1d4237bf1d2536bf1e0836bf23083bbf1505216000000000140f71df160d66df170c5adf180b51df1a0a4cdf1c0a49df1f0a49df230a4cdf290b51df310c5adf1d06317000000000",
    ),
];

#[test]
fn shape_blur_brightness_and_combine() {
    let go = |img: &majestic_core::Image, extra: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [img.width as f64, img.height as f64], extra);
        let mut out = img.clone();
        let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        out
    };
    let white = majestic_core::Image { width: 100, height: 60, data: vec![[1.0; 4]; 6000] };
    let base = go(&white, &[]);
    let at = |o: &majestic_core::Image, x: usize, y: usize| o.data[y * 100 + x][0];
    assert!(at(&go(&white, &[("width", &[50.0])]), 8, 30) < at(&base, 8, 30));
    assert!(at(&go(&white, &[("height", &[50.0])]), 50, 3) < at(&base, 50, 3));
    assert_ne!(go(&white, &[("width", &[50.0]), ("rotate", &[45.0])]), go(&white, &[("width", &[50.0])]));
    assert!(at(&go(&white, &[("squareness", &[100.0])]), 50, 0) < at(&base, 50, 0));
    let only = go(&white, &[("combine", &[1.0])]);
    let inv = go(&white, &[("combine", &[2.0])]);
    assert!((at(&only, 0, 0) + at(&inv, 0, 0) - 1.0).abs() < 1e-5 && at(&only, 50, 30) == 1.0);
    assert!((at(&go(&white, &[("sourceBright", &[50.0])]), 50, 30) - 0.5).abs() < 1e-5);
    let red: &[f64] = &[1.0, 0.0, 0.0, 1.0];
    let add = go(&white, &[("combine", &[3.0]), ("color", red)]);
    assert!(at(&add, 0, 0) > 1.2);
    assert_eq!(go(&white, &[("combine", &[5.0]), ("color", red)]).data[0][0], 1.0);
    // Edge blur softens a stripe at the edge and leaves the middle.
    let mut stripes = white.clone();
    for (i, p) in stripes.data.iter_mut().enumerate() {
        if i % 4 < 2 {
            *p = [0.0, 0.0, 0.0, 1.0];
        }
    }
    let soft = go(&stripes, &[("amount", &[0.0]), ("edgeBlur", &[5.0])]);
    assert!(soft.data[0][0] > 0.2, "corner is blurred");
    assert!((at(&soft, 50, 30) - at(&stripes, 50, 30)).abs() < 0.02);
}

#[test]
fn edge_blur_keeps_alpha_at_the_border() {
    let grey = majestic_core::Image { width: 120, height: 80, data: vec![[0.5, 0.5, 0.5, 1.0]; 9600] };
    for sigma in [1.5, 6.0, 20.0] {
        let flat = with(PARAMS, [120.0, 80.0], &[("amount", &[0.0]), ("edgeBlur", &[sigma])]);
        let mut out = grey.clone();
        let mut frame = Frame { width: 120, height: 80, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        assert!(out.data.iter().all(|p| (p[3] - 1.0).abs() < 0.01 && (p[0] - 0.5).abs() < 0.01), "{sigma}");
    }
}

#[test]
fn blur_inside_curve_and_subtract_act() {
    let card = test_card(false);
    let run = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut out = card.clone();
        let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        out
    };
    let blur: [(&str, &[f64]); 1] = [("edgeBlur", &[5.0])];
    assert_ne!(run(&[blur[0], ("blurInside", &[1.0])]), run(&blur));
    assert_ne!(run(&[("smoothCurve", &[0.0])]), run(&[]));
    assert_ne!(run(&[("combine", &[6.0])]), run(&[]));
}
