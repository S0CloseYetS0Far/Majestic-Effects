use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run_s(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    // The tests describe an un-eased transition; the default eases a little.
    let mut all: Vec<(&str, &[f64])> = vec![("slow", &[0.0])];
    all.extend_from_slice(set);
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &all);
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

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    run_s(img, 1.0, set)
}

fn white(w: usize, h: usize) -> Image {
    Image {
        width: w,
        height: h,
        data: vec![[1.0; 4]; w * h],
    }
}

fn leak(v: f64) -> &'static [f64] {
    Box::leak(Box::new([v]))
}

fn coverage(img: &Image, x0: usize, x1: usize, y0: usize, y1: usize) -> f32 {
    let mut sum = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            sum += img.data[y * img.width + x][3];
        }
    }
    sum / ((x1 - x0) * (y1 - y0)) as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_TileScatter");
    assert_eq!(v["category"], "Majestic VFX");
    // 9 one-value parameters and a point, then the later ones and a colour.
    assert_eq!(flat_len(PARAMS), 9 + 2 + 3 + 4 + 4 + 6);
}

#[test]
fn every_motion_and_order_starts_untouched_and_ends_empty() {
    let card = test_card(false);
    for (style, name_style) in STYLES.iter().enumerate() {
        for (order, name_order) in ORDERS.iter().enumerate() {
            let set = |p: f64| {
                vec![
                    ("style", leak(style as f64)),
                    ("order", leak(order as f64)),
                    ("progress", leak(p)),
                    ("columns", leak(7.0)),
                ]
            };
            assert_eq!(run(&card, &set(0.0)), card);
            let tiny = run(&card, &set(1e-9));
            assert!(
                tiny.data
                    .iter()
                    .zip(&card.data)
                    .all(|(a, b)| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-3)),
                "{} {} after 0",
                name_style,
                name_order
            );
            assert!(run(&card, &set(100.0)).data.iter().all(|p| *p == [0.0; 4]));
            let almost = run(&card, &set(100.0 - 1e-5));
            assert!(
                almost.data.iter().all(|p| p[3] < 1e-3),
                "{} {} before 100",
                name_style,
                name_order
            );
        }
    }
}

#[test]
fn tiles_go_in_order_and_resting_tiles_are_exact() {
    let card = test_card(false);
    let (w, h) = (card.width, card.height);
    // Direction 90°, no randomness: the left goes first, the right is still an exact copy.
    let out = run(
        &card,
        &[
            ("progress", &[30.0]),
            ("randomness", &[0.0]),
            ("columns", &[8.0]),
        ],
    );
    for y in 0..h {
        for x in w * 7 / 8..w {
            assert_eq!(out.data[y * w + x], card.data[y * w + x]);
        }
    }
    let white = white(160, 80);
    let out = run(
        &white,
        &[
            ("progress", &[40.0]),
            ("randomness", &[0.0]),
            ("columns", &[8.0]),
        ],
    );
    assert!(coverage(&out, 0, 40, 0, 80) < coverage(&out, 120, 160, 0, 80) - 0.3);
    // From Center: the middle goes first; To Center: the corners do.
    let mid = |o: &Image| coverage(o, 70, 90, 30, 50);
    let corner = |o: &Image| coverage(o, 0, 20, 0, 20);
    let from = run(
        &white,
        &[
            ("progress", &[30.0]),
            ("randomness", &[0.0]),
            ("order", &[2.0]),
        ],
    );
    assert!(
        mid(&from) < 0.5 && corner(&from) == 1.0,
        "{} {}",
        mid(&from),
        corner(&from)
    );
    let to = run(
        &white,
        &[
            ("progress", &[30.0]),
            ("randomness", &[0.0]),
            ("order", &[3.0]),
        ],
    );
    assert!(mid(&to) == 1.0 && corner(&to) < 0.5);
}

#[test]
fn each_motion_does_what_it_says() {
    let img = white(100, 100);
    // One tile covering the frame, half way through its motion.
    let one = |style: f64, extra: (&'static str, &'static [f64])| {
        run(
            &img,
            &[
                ("columns", &[1.0]),
                ("duration", &[100.0]),
                ("progress", &[50.0]),
                ("rotation", &[0.0]),
                ("style", leak(style)),
                extra,
            ],
        )
    };
    // Shrink: e = 0.5, a 50 px square in the middle.
    let shrink = one(0.0, ("seed", &[1.0]));
    assert!((coverage(&shrink, 0, 100, 0, 100) - 0.25).abs() < 0.01);
    assert_eq!(shrink.data[50 * 100 + 50][3], 1.0);
    assert_eq!(shrink.data[10 * 100 + 10][3], 0.0);
    // Fade: half opacity everywhere.
    assert!(
        one(1.0, ("seed", &[1.0]))
            .data
            .iter()
            .all(|p| (p[3] - 0.5).abs() < 1e-5 && (p[0] - 0.5).abs() < 1e-5)
    );
    // Fall: t² = 0.25 of (100 + 2·141.4): the tile has dropped 95.7 px.
    let fall = one(2.0, ("seed", &[1.0]));
    assert_eq!(coverage(&fall, 0, 100, 0, 90), 0.0);
    assert!(coverage(&fall, 30, 70, 97, 100) > 0.99);
    // Flip (Direction 90°: squashed across): 70.7 px wide, darker.
    let flip = one(3.0, ("seed", &[1.0]));
    assert!((coverage(&flip, 0, 100, 0, 100) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
    assert_eq!(flip.data[50 * 100 + 5][3], 0.0);
    assert!(
        (flip.data[50 * 100 + 50][0] - (0.35 + 0.65 * std::f32::consts::FRAC_1_SQRT_2)).abs()
            < 1e-3
    );
    // Scatter: four tiles fly away from the centre.
    let scatter = run(
        &img,
        &[
            ("columns", &[2.0]),
            ("duration", &[100.0]),
            ("randomness", &[0.0]),
            ("progress", &[30.0]),
            ("style", &[4.0]),
            ("order", &[1.0]),
        ],
    );
    assert_eq!(scatter.data[50 * 100 + 50][3], 0.0);
    // Rotation turns the tiles.
    assert_ne!(shrink, one(0.0, ("rotation", &[45.0])));
}

#[test]
fn moving_tiles_do_not_pick_up_their_neighbours() {
    // Two colours, one per tile: the shrinking white tile shows no blue from its neighbour.
    let mut img = white(100, 50);
    for y in 0..50 {
        for x in 50..100 {
            img.data[y * 100 + x] = [0.0, 0.0, 1.0, 1.0];
        }
    }
    let out = run(
        &img,
        &[
            ("columns", &[2.0]),
            ("progress", &[50.0]),
            ("duration", &[100.0]),
            ("randomness", &[0.0]),
            ("order", &[1.0]),
            ("rotation", &[30.0]),
        ],
    );
    for y in 0..50 {
        for x in 0..50 {
            let px = out.data[y * 100 + x];
            assert!((px[2] - px[0]).abs() < 1e-5, "{x} {y} {px:?}");
        }
    }
}

#[test]
fn half_resolution_matches() {
    for (style, name_style) in STYLES.iter().enumerate() {
        let set: [(&str, &[f64]); 3] = [
            ("progress", &[40.0]),
            ("style", leak(style as f64)),
            ("columns", &[5.0]),
        ];
        let full = run_s(&white(200, 100), 1.0, &set);
        let half = run_s(&white(100, 50), 0.5, &set);
        let mut total = 0.0f32;
        for y in 0..50 {
            for x in 0..100 {
                let f = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(a, b)| full.data[(2 * y + b) * 200 + 2 * x + a][3])
                    .sum::<f32>()
                    / 4.0;
                total += (f - half.data[y * 100 + x][3]).abs();
            }
        }
        assert!(total / 5000.0 < 0.03, "{}: {}", name_style, total / 5000.0);
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("progress", &[f64::NAN][..])][..],
        &[
            ("progress", &[50.0]),
            ("center", &[1e300, -1e300]),
            ("direction", &[f64::INFINITY]),
            ("rotation", &[1e300]),
        ],
        &[
            ("progress", &[50.0]),
            ("columns", &[1e300]),
            ("duration", &[f64::NAN]),
            ("randomness", &[-1e300]),
        ],
        &[
            ("progress", &[50.0]),
            ("center", &[f64::NAN, 0.0]),
            ("columns", &[0.0]),
            ("seed", &[1e300]),
        ],
    ] {
        for style in 0..STYLES.len() {
            let mut s: Vec<(&str, &[f64])> = set.to_vec();
            s.push(("style", leak(style as f64)));
            s.push(("order", leak((style % 4) as f64)));
            let out = run(&card, &s);
            assert!(
                out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
                "{set:?} {style}"
            );
        }
    }
    run(&Image::new(0, 0), &[("progress", &[50.0])]);
    run(
        &Image::new(1, 1),
        &[("progress", &[50.0]), ("columns", &[200.0])],
    );
    run(
        &Image::new(1, 3000),
        &[("progress", &[50.0]), ("columns", &[200.0])],
    );
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(
        run(&card, &[("progress", &[40.0])]),
        run(&card, &[("progress", &[40.0])])
    );
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "shrink",
            summary(
                &run(&card, &[("progress", &[45.0]), ("columns", &[6.0])]),
                1.0,
            ),
        ),
        (
            "fall_random",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[50.0]),
                        ("style", &[2.0]),
                        ("order", &[1.0]),
                        ("columns", &[8.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "flip",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[40.0]),
                        ("style", &[3.0]),
                        ("direction", &[30.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "scatter",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[35.0]),
                        ("style", &[4.0]),
                        ("order", &[2.0]),
                        ("columns", &[5.0]),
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
        "shrink",
        "00000000000000000502083e0703093e0f06128e1106138e13061290150613901606149218061292170510800000000000000000000000001210153e3d3d3d3e0f06168e1106179213061690520a0f90580b0f9519061692170514800000000000000000000000004646474e525252522e2439b8160722b80d0413684c080968d9160bd9320a25d9170517800000000000000000000000003231364e4544464e201530b8150726b81305156b52090a6a710e1fd924092cd917051a8000000000000000000000000000000002000201020302071b030105180f04196e10041b6e170621921906229417051d80000000000000000000000000000000020001000205150718030506180f121b6e14431f6e1606259219062695170520800000000000000104000001030104010400000104113321710c121a5a18392b961512278c19062c9f1706278c11041b6000000000000001040102010401040104000001040a041e620f0527801406309e190736af190732a31f0739bb1404227000000000",
    ),
    (
        "fall_random",
        "0000000009051080130a1ff1170a1ff40c050f750000000000000000000000000100010726091de111040c6200000000000000000905137fa09ca7ff9e99a4ff0d05147f00000000000000000602052a12050f791d0719aa0c030a46000000000000000044424b80ffffffffffffffff46424b80000000000000000014051488250920ec220823d01a0619970000000000000000000000000000000000000000000000000000000000000000040000045609097424092ad91e0720ab000000000000000000000000000000000100030b0301061f0602062d000000006d0b056dff1a0dff560d2beb17051c82000000000000000000000000010002081e4440f71d2b2cee1d0a22f60301041a2b04022c710b0671010001030200030c000000000201092407051f780a0524801565206a1a3830c2246539f301060206220828c07e101ee20400000400000000000000000b0835ca0f0a3ff5120944df00000000133a267d26684efe160c20aa2d0b28f10e031356040107180000000100000000",
    ),
    (
        "flip",
        "0a0718d0110a21fe140a21ff170a20f817091ce71e0a21ff210a21ff240a21fe270a21ff2b0a21ff170510800000000009071ac3110a27fda7a3adff8d8992e3190a25f41e0a27fd210a27ff921219ff921219fd290a25f717051480000000000a071fc92a2736b09f9f9fbec1c1c1d7393143c91c0a2cf7210a2effff190dfff1180cf62b0a2eff1605167d000000000a0724cb09051ba99591a0ed928d9bea140827d51a092de91d092de9911221fe8d1120f82b0a34ff1405177700000000040311720f0932e90e0728c9160936f20d051c9f16082bd31e0935ef220a37f5210931e423082fe015051c7c000000000a072ecd0d2523a9144727b211391f991e6337db267742f5226739e11e3233d61a072bc52a0a41fe15051e7a00000000050419760a15208908181465091714630d201c7e152f29a0142a2596191f2eae170629a41605249711041b6000000000010105250805259b0502125c0a04218f0d05279d0e05259913062dac180733ba1d0739c919062eaf12041f6a00000000",
    ),
    (
        "scatter",
        "0e0a21ff110a21ff140a21ff180a21ff140819bf000000000000000000000000000000000000000000000000000000000e0a27ff110a27ffa7a3adffa8a3adff14081ebf000000000000000000000000000000000000000000000000000000000705168026243080808080808080808027222b6000000000000000000000000000000000000000001605177d0200020a000000000000000000000000000000000000000000000000000000000000000000000000000000002a0a31f00301030f000000000000000000000000000000000000000000000000000000000000000000000000000000002a0a38f50200020a0a0831bf154234bf081f0e300000000000000000000000000000000000000000000000000000000009020d37000000020a0835bf112536bf06100e300000000000000000000000000000000000000000000000000000000000000000000000000c0944df0f0944df04021138000000000000000000000000000000000000000000000000000000000000000000000000",
    ),
];

#[test]
fn spiral_and_snake_orders_keep_the_ends_exact() {
    let card = majestic_core::testing::test_card(false);
    for order in [4.0, 5.0] {
        let go = |pr: f64| {
            let flat = with(PARAMS, [card.width as f64, card.height as f64], &[("order", &[order]), ("progress", &[pr]), ("columns", &[6.0])]);
            let mut o = card.clone();
            let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
            o
        };
        assert_eq!(go(0.0), card);
        assert!(go(100.0).data.iter().all(|p| *p == [0.0; 4]));
        assert_ne!(go(40.0), card);
    }
}

#[test]
fn arriving_is_leaving_backwards_and_shape_and_easing_work() {
    let card = test_card(false);
    let at = |progress: f64, extra: &[(&str, &[f64])]| {
        let p = [progress];
        let mut set: Vec<(&str, &[f64])> = vec![("progress", &p)];
        set.extend_from_slice(extra);
        run(&card, &set)
    };
    let arrive: &[(&str, &[f64])] = &[("transition", &[1.0])];
    assert_eq!(at(100.0, arrive), card, "all tiles have arrived");
    assert!(at(0.0, arrive).data.iter().all(|p| p[3] == 0.0), "none yet");
    assert_eq!(at(30.0, arrive), at(70.0, &[]));
    assert_ne!(at(30.0, &[("tileHeight", &[300.0])]), at(30.0, &[]));
    assert_ne!(at(20.0, &[("slow", &[100.0])]), at(20.0, &[]));
    assert_eq!(at(50.0, &[("slow", &[100.0])]), at(50.0, &[]), "easing keeps the middle");
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = flat_len(std::slice::from_ref(d));
            run(&card, &[(d.id, &[v, v, v, v][..n])]);
        }
    }
}

#[test]
fn shaped_tiles_open_in_order_and_end_exact() {
    let img = white(160, 90);
    let mut seen = Vec::new();
    for shape in 1..SHAPES.len() {
        let go = |p: f64, id: &'static str, v: f64| run(&img, &[("tileShape", leak(shape as f64)), ("progress", leak(p)), (id, leak(v))]);
        assert_eq!(go(0.0, "seed", 1.0), img);
        assert!(go(100.0, "seed", 1.0).data.iter().all(|p| *p == [0.0; 4]), "{shape}");
        let half = go(50.0, "seed", 1.0);
        let c = coverage(&half, 0, 160, 0, 90);
        assert!(c > 0.1 && c < 0.9, "{shape}: {c}");
        // The left goes first, as the squares do.
        assert!(coverage(&half, 0, 40, 0, 90) < coverage(&half, 120, 160, 0, 90), "{shape}");
        for (id, v) in [("shapeAngle", 20.0), ("shapeSoftness", 60.0), ("borderWidth", 4.0)] {
            assert!(go(50.0, id, v) != half, "{shape} {id}");
        }
        assert!(!seen.contains(&half.data), "{shape}");
        seen.push(half.data);
    }
}

#[test]
fn shape_glow_lights_the_hole_edges() {
    let img = Image { width: 96, height: 64, data: vec![[0.2, 0.2, 0.2, 1.0]; 96 * 64] };
    let go = |glow: f64| {
        let flat = majestic_core::params::with(PARAMS, [96.0, 64.0], &[("tileShape", &[1.0]), ("columns", &[6.0]), ("progress", &[50.0]), ("shapeGlow", &[glow])]);
        let mut o = img.clone();
        let mut f = Frame { width: 96, height: 64, pixels: &mut o.data, scale: 1.0 };
        render(&mut f, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let (a, b) = (go(0.0), go(100.0));
    let top = |i: &Image| i.data.iter().fold(0.0f32, |m, p| m.max(p[0]));
    assert!(top(&a) <= 0.2001 && top(&b) > 0.5);
}
