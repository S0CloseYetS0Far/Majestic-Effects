use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run_s(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    // The tests describe a feathered wipe with a white edge line; the defaults are hard and red.
    let mut all: Vec<(&str, &[f64])> = vec![("feather", &[20.0]), ("edgeColor", &[1.0, 1.0, 1.0, 1.0])];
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

fn coverage(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_ShapeReveal");
    assert_eq!(v["category"], "Majestic VFX");
    // 7 one-value parameters, a point and a colour.
    assert_eq!(flat_len(PARAMS), 7 + 2 + 4 + 1 + 13 + 4 + 7 + 2);
}

#[test]
fn every_shape_starts_untouched_ends_empty_and_shrinks_steadily() {
    let card = test_card(false);
    for (shape, name_shape) in SHAPES.iter().enumerate() {
        for edge in [0.0, 6.0] {
            let set = |p: f64| {
                vec![
                    ("shape", leak(shape as f64)),
                    ("progress", leak(p)),
                    ("edgeWidth", leak(edge)),
                    ("feather", leak(4.0)),
                ]
            };
            assert_eq!(run(&card, &set(0.0)), card, "{} at 0", name_shape);
            // Just inside the ends: still (nearly) exact.
            let tiny = run(&card, &set(1e-9));
            assert!(
                tiny.data
                    .iter()
                    .zip(&card.data)
                    .all(|(a, b)| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-3)),
                "{} just after 0",
                name_shape
            );
            assert!(run(&card, &set(100.0)).data.iter().all(|p| *p == [0.0; 4]));
            let almost = run(&card, &set(100.0 - 1e-6));
            assert!(
                almost.data.iter().all(|p| p[3] < 1e-3),
                "{} just before 100",
                name_shape
            );
            if edge == 0.0 {
                // Coverage of a white frame goes down steadily.
                let img = white(96, 54);
                let mut last = 1.0f32;
                for k in 1..10 {
                    let c = coverage(&run(&img, &set(k as f64 * 10.0)));
                    assert!(c <= last + 1e-4, "{} grows at {k}0 %", name_shape);
                    last = c;
                }
                let half = coverage(&run(&img, &set(50.0)));
                assert!(
                    (0.15..0.85).contains(&half),
                    "{}: {half} left at 50 %",
                    name_shape
                );
            }
        }
    }
}

#[test]
fn linear_wipes_along_the_direction_with_a_feathered_edge() {
    let img = white(200, 20);
    // 90°: the edge travels left to right, the left side goes first.
    let out = run(&img, &[("progress", &[50.0]), ("feather", &[20.0])]);
    let a = |x: usize| out.data[10 * 200 + x][3];
    assert!(a(10) == 0.0 && a(190) == 1.0);
    assert!((a(100) - 0.5).abs() < 0.06, "{}", a(100));
    assert!(
        a(92) > 0.0 && a(92) < 0.5 && a(108) < 1.0 && a(108) > 0.5,
        "soft over the feather"
    );
    // 270°: the other way. Reverse: the same.
    let back = run(&img, &[("progress", &[30.0]), ("direction", &[270.0])]);
    let rev = run(&img, &[("progress", &[30.0]), ("reverse", &[1.0])]);
    assert!(back.data[10 * 200 + 190][3] == 0.0 && back.data[10 * 200 + 10][3] == 1.0);
    for (a, b) in back.data.iter().zip(&rev.data) {
        assert!((a[3] - b[3]).abs() < 1e-4);
    }
}

#[test]
fn iris_and_clock() {
    let img = white(101, 101);
    let at = |img: &Image, x: usize, y: usize| img.data[y * 101 + x][3];
    // Circle: a hole grows from the centre; Reverse closes in from outside.
    let open = run(
        &img,
        &[
            ("shape", &[2.0]),
            ("progress", &[40.0]),
            ("feather", &[0.0]),
        ],
    );
    assert_eq!(at(&open, 50, 50), 0.0);
    assert_eq!(open.data[0][3], 1.0);
    assert_eq!(at(&open, 80, 50), at(&open, 50, 80), "round");
    let close = run(
        &img,
        &[
            ("shape", &[2.0]),
            ("progress", &[40.0]),
            ("reverse", &[1.0]),
        ],
    );
    assert_eq!(at(&close, 50, 50), 1.0);
    assert_eq!(close.data[0][3], 0.0);
    // Clock from 12 o'clock (Direction 0°), clockwise: at 30 % the upper right is gone.
    let clock = run(
        &img,
        &[
            ("shape", &[1.0]),
            ("progress", &[30.0]),
            ("direction", &[0.0]),
            ("feather", &[0.0]),
        ],
    );
    assert_eq!(at(&clock, 80, 20), 0.0);
    assert_eq!(at(&clock, 20, 20), 1.0);
    assert_eq!(at(&clock, 80, 80), 1.0);
}

#[test]
fn every_iris_feather_is_about_the_pixels_asked_for() {
    let img = white(300, 150);
    for shape in [2.0, 3.0, 4.0, 5.0] {
        let out = run(
            &img,
            &[
                ("shape", leak(shape)),
                ("progress", &[40.0]),
                ("feather", &[20.0]),
            ],
        );
        // Along the middle row, from the centre out: the soft band is about 20 px wide.
        let soft = (150..300)
            .filter(|x| (0.02..0.98).contains(&out.data[75 * 300 + x][3]))
            .count();
        assert!((12..=28).contains(&soft), "shape {shape}: {soft} px");
    }
}

#[test]
fn blinds_and_checkerboard_wipe_in_parallel() {
    let img = white(160, 40);
    let blinds = run(
        &img,
        &[
            ("shape", &[6.0]),
            ("count", &[4.0]),
            ("progress", &[50.0]),
            ("feather", &[0.0]),
        ],
    );
    // Four slats of 40 px, each with its left half gone.
    for slat in 0..4 {
        assert_eq!(blinds.data[20 * 160 + slat * 40 + 10][3], 0.0);
        assert_eq!(blinds.data[20 * 160 + slat * 40 + 30][3], 1.0);
    }
    let checker = run(
        &img,
        &[
            ("shape", &[7.0]),
            ("count", &[4.0]),
            ("progress", &[50.0]),
            ("feather", &[0.0]),
        ],
    );
    // At 50 % one colour of squares is gone and the other still whole.
    let (a, b) = (
        checker.data[20 * 160 + 20][3],
        checker.data[20 * 160 + 60][3],
    );
    assert!(
        a != b && (a == 0.0 || b == 0.0) && (a == 1.0 || b == 1.0),
        "{a} {b}"
    );
}

#[test]
fn the_edge_line_is_drawn_over_the_cut() {
    let blue = Image {
        width: 200,
        height: 10,
        data: vec![[0.0, 0.0, 1.0, 1.0]; 2000],
    };
    let out = run(
        &blue,
        &[
            ("progress", &[50.0]),
            ("feather", &[0.0]),
            ("edgeWidth", &[10.0]),
            ("edgeColor", &[1.0, 0.0, 0.0, 1.0]),
        ],
    );
    let line: Vec<usize> = (0..200)
        .filter(|x| out.data[5 * 200 + x][0] > 0.5)
        .collect();
    assert!((9..=11).contains(&line.len()), "{} px wide", line.len());
    let mid = (line[0] + line[line.len() - 1]) as f32 / 2.0;
    assert!((mid - 99.5).abs() < 2.0, "{mid}");
    // Left of the line: gone. Right: the blue layer.
    assert_eq!(out.data[5 * 200 + 50][3], 0.0);
    assert_eq!(out.data[5 * 200 + 150], [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn half_resolution_matches() {
    let set: [(&str, &[f64]); 3] = [
        ("progress", &[40.0]),
        ("shape", &[2.0]),
        ("feather", &[30.0]),
    ];
    let full = run_s(&white(200, 100), 1.0, &set);
    let half = run_s(&white(100, 50), 0.5, &set);
    let mut worst = 0.0f32;
    for y in 0..50 {
        for x in 0..100 {
            let f = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|(a, b)| full.data[(2 * y + b) * 200 + 2 * x + a][3])
                .sum::<f32>()
                / 4.0;
            worst = worst.max((f - half.data[y * 100 + x][3]).abs());
        }
    }
    assert!(worst < 0.05, "{worst}");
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
        ],
        &[
            ("progress", &[50.0]),
            ("feather", &[1e300]),
            ("count", &[1e300]),
            ("edgeWidth", &[1e300]),
        ],
        &[
            ("progress", &[50.0]),
            ("center", &[f64::NAN, 0.0]),
            ("edgeColor", &[f64::NAN, 1e300, -1.0, 1.0]),
        ],
    ] {
        for shape in 0..SHAPES.len() {
            let mut s: Vec<(&str, &[f64])> = set.to_vec();
            s.push(("shape", leak(shape as f64)));
            let out = run(&card, &s);
            assert!(
                out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
                "{set:?} {shape}"
            );
        }
    }
    run(&Image::new(0, 0), &[("progress", &[50.0])]);
    run(
        &Image::new(1, 1),
        &[("progress", &[50.0]), ("shape", &[1.0])],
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
            "linear_45",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[45.0]),
                        ("direction", &[30.0]),
                        ("feather", &[6.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "clock_edge",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[60.0]),
                        ("shape", &[1.0]),
                        ("edgeWidth", &[3.0]),
                        ("edgeColor", &[1.0, 0.6, 0.1, 1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "star_reverse",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[35.0]),
                        ("shape", &[5.0]),
                        ("count", &[5.0]),
                        ("reverse", &[1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "checker",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[30.0]),
                        ("shape", &[7.0]),
                        ("count", &[3.0]),
                        ("feather", &[2.0]),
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
        "linear_45",
        "0e0a21fd110a21ff140a21ff180a21ff1b0a21ff1e0a21ff210a21ff240a21ff270a21ff2b0a21ff17051080000000000906189d100924eba7a3adffa8a3adff1b0a27ff1e0a27ff210a27ff921219ff931219ff2b0a27ff17051480000000000100020c211f264fb8b8b8b8f5f5f5f5544762ff1e0a2eff210a2effff1a0dffff1a0dff2b0a2eff17051780000000000000000000000001181818185755596b16082acf1d0a33fb210a34ff921221ff931221ff2b0a34ff17051a8000000000000000000000000000000000000001020402092810051f881d0933e1240a3afe270a3aff2b0a3aff17051d8000000000000000000000000000000000000000000000000001000207090c103d191a2aa5250a3dee2b0a41ff1705208000000000000000000000000000000000000000000000000000000000000000000203040f0c03154c1a062a9910041a5c000000000000000000000000000000000000000000000000000000000000000000000000000000000301051206010a2100000000",
    ),
    (
        "clock_edge",
        "03020738764711a0bb6f18e5281518c318091de01d0a20fa210a21ff240a21ff270a21ff2b0a21ff17051080000000000101020f0302062a5c47306ed48423e047271cc91c0925ed210a27ff921219ff931219ff2b0a27ff170514800000000000000000040404081e1e1e1e4a433a4acd7e1ed94b2825e7210a2effff1a0dffff1a0dff2b0a2eff17051780000000000000000000000000030303030a0a0a0a140b0625c17316cf381931ff921221ff931221ff2b0a34ff17051a8000000000000000000000000000000000000000000000000001010001000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ),
    (
        "star_reverse",
        "0e0a21fe110a21ff140a21ff180a21ff1b0a21ff1e0a21ff210a21ff240a21ff270a21ff200819c204010314000000000d0924e7110a27ffa7a3adffa8a3adff1b0a27ff1e0a27ff210a27ff921219ff931219ff270924e80f030d530000000009061c9c4c4762fdffffffffffffffff544762ff1e0a2eff210a2effff1a0dffff1a0dff2b0a2eff1605177f0000000004020c3d0f092ee1a7a3b4ffa8a3b4ff1b0a34ff1e0a34ff210a34ff921221ff931221ff2b0a34ff17051a800000000004020e3d0f0934e1140a3aff180a3aff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3aff17051d80000000000906289c194443fd247e46ff257e46ff277e46ff287e46ff2a7e46ff284443ff270a41ff2b0a41ff1605207f0000000009072faa112536bf174237bf194237bf1a4237bf1c4237bf1d4237bf1d2536bf1e0835bf1e0731b20c031344000000000c0944de0f0944df120944df150944df170944df1a0944df1d0944df200944df230944df1c0734a90301051100000000",
    ),
    (
        "checker",
        "0e0a21ff110a21ff140a21ff180a21ff0000000000000000170717b1240a21ff270a21ff2b0a21ff17051080000000000e0a27ff110a27ffa7a3adffa8a3adff000000000000000017071bb1921219ff931219ff2b0a27ff17051480000000000e0a2eff4c4762ffffffffffffffffff0000000000000000170720b1ff1a0dffff1a0dff2b0a2eff17051780000000000e0a34ff110a34ffa7a3b4ffa8a3b4ff0000000000000000170724b1921221ff931221ff2b0a34ff17051a800000000000000000000000000e0729b1180a3aff1b0a3aff1e0a3aff210a3aff240a3aff000000000000000009020b32000000000000000000000000195831b1257e46ff277e46ff287e46ff2a7e46ff284443ff000000000000000009020d32000000000000000000000000102e2685194237bf1a4237bf1c4237bf1d4237bf1d2536bf000000000000000007010a250000000000000000000000000d062f9b150944df170944df1a0944df1d0944df200944df000000000000000008020d2c00000000",
    ),
];

#[test]
fn diffuse_scatters_the_edge_into_loose_pixels() {
    let white = Image { width: 100, height: 20, data: vec![[1.0; 4]; 2000] };
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [100.0, 20.0], set);
        let mut o = white.clone();
        let mut frame = Frame { width: 100, height: 20, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let base: &[(&str, &[f64])] = &[("progress", &[50.0]), ("feather", &[0.0])];
    let d = go(&[base, &[("diffuse", &[15.0])]].concat());
    // In the band some pixels are gone and some kept, scattered (not a clean column edge).
    let band: Vec<f32> = (40..60).map(|x| d.data[10 * 100 + x][3]).collect();
    let partial = band.iter().filter(|a| **a < 0.5).count();
    assert!(partial > 2 && partial < 18, "{band:?}");
    assert_eq!(go(&[base, &[("diffuse", &[0.0])]].concat()), go(base));
}

#[test]
fn every_extra_setting_changes_the_wipe_and_keeps_the_ends() {
    let img = test_card(false);
    let cases: &[(f64, &str, f64)] = &[
        (2.0, "aspect", 250.0),
        (4.0, "aspect", 50.0),
        (5.0, "starInner", 90.0),
        (6.0, "gradient", 100.0),
        (6.0, "grunge", 6.0),
        (0.0, "edgeOpacity", 30.0),
        (0.0, "edgeSoftness", 6.0),
        (0.0, "edgeShift", 6.0),
        (0.0, "glow", 100.0),
    ];
    for &(shape, id, v) in cases {
        let base: &[(&str, &[f64])] = &[("shape", leak(shape)), ("edgeWidth", &[3.0]), ("progress", &[50.0])];
        let set = [base, &[(id, leak(v))]].concat();
        assert!(run(&img, &set) != run(&img, base), "{id}");
        let at = |p: f64| run(&img, &[&set[..], &[("progress", leak(p))]].concat());
        assert_eq!(at(0.0), img, "{id}");
        assert!(at(100.0).data.iter().all(|p| *p == [0.0; 4]), "{id}");
    }
    let busy: &[(&str, &[f64])] = &[("grunge", &[8.0]), ("glow", &[100.0]), ("edgeShift", &[-5.0]), ("edgeWidth", &[4.0])];
    let tiny = run(&img, &[busy, &[("progress", &[1e-9])]].concat());
    assert!(tiny.data.iter().zip(&img.data).all(|(a, b)| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-3)));
    let on: &[(&str, &[f64])] = &[("transition", &[1.0])];
    assert!(run(&img, &[on, &[("progress", &[0.0])]].concat()).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(run(&img, &[on, &[("progress", &[100.0])]].concat()), img);
}

#[test]
fn rectangle_turn_checker_squares_and_glow_colours() {
    let img = white(160, 90);
    for (shape, id, v) in [(4.0, "rectAngle", 30.0), (7.0, "checkerStyle", 1.0)] {
        let go = |p: f64, set: f64| run(&img, &[("shape", &[shape]), ("progress", &[p]), (id, &[set])]);
        assert!(go(40.0, v) != go(40.0, 0.0), "{id}");
        assert!(go(100.0, v).data.iter().all(|p| *p == [0.0; 4]), "{id}");
        assert!(go(0.0, v) == img, "{id}");
    }
    let glow = |id: &str, v: f64| run(&img, &[("progress", &[50.0]), ("glow", &[100.0]), ("glowColor", &[1.0, 1.0, 1.0, 1.0]), (id, &[v])]);
    let plain = glow("glowNoise", 0.0);
    assert!(glow("glowNoise", 100.0) != plain);
    let red = glow("glowRed", 0.0);
    assert!(red != plain && red.data.iter().zip(&plain.data).all(|(a, b)| a[1] == b[1]));
}

#[test]
fn clock_wedge_opens_both_ways_and_diffuse_picture_scatters_the_edge() {
    let (w, h) = (64usize, 64usize);
    let data = (0..w * h).map(|i| [((i % w) % 2) as f32, ((i / w) % 2) as f32, 0.5, 1.0]).collect();
    let img = Image { width: w, height: h, data };
    let go = |set: &[(&str, &[f64])]| {
        let flat = majestic_core::params::with(PARAMS, [w as f64, h as f64], set);
        let mut o = img.clone();
        let mut f = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut f, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let clock: &[(&str, &[f64])] = &[("shape", &[1.0]), ("direction", &[0.0]), ("progress", &[30.0])];
    let mut set = clock.to_vec();
    set.push(("clockOpen", &[100.0]));
    let fan = go(&set);
    let left_of_up = 10 * w + 27;
    assert!(go(clock).data[left_of_up][3] > 0.9 && fan.data[left_of_up][3] < 0.1);
    let line: &[(&str, &[f64])] = &[("shape", &[0.0]), ("progress", &[50.0])];
    let mut set = line.to_vec();
    set.push(("diffusePicture", &[10.0]));
    let (a, b) = (go(line), go(&set));
    assert!(a.data.iter().zip(&b.data).filter(|(a, b)| a != b).count() > 100);
    assert_eq!(a.data[0], b.data[0]);
}
