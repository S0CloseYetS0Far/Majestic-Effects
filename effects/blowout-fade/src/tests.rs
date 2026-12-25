use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

fn run_s(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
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

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    run_s(img, 1.0, set)
}

fn leak(v: f64) -> &'static [f64] {
    Box::leak(Box::new([v]))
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
    assert_eq!(v["name"], "M_BlowoutFade");
    assert_eq!(v["category"], "Majestic VFX");
    // 12 one-value parameters and a colour; then 10 more and a second colour.
    assert_eq!(flat_len(PARAMS), 12 + 4 + 10 + 4 + 2 + 3);
}

#[test]
fn the_curves() {
    let (g, f, a) = curves(0.0, 0.7, 0.5);
    assert_eq!((g, f, a), (0.0, 0.0, 1.0));
    let (g, _, a) = curves(0.7, 0.7, 0.5);
    assert!((g - 1.0).abs() < 1e-6 && a < 1.0 && a > 0.0);
    assert_eq!(curves(0.4, 0.7, 0.5).2, 1.0);
    assert!(curves(1.0, 0.7, 0.5).2 < 1e-6);
    // Fade Start 100 %: full opacity until the very end.
    assert_eq!(curves(0.999, 0.7, 1.0).2, 1.0);
    // Monotonic.
    let mut last = (0.0, 0.0, 1.0);
    for k in 1..=100 {
        let c = curves(k as f32 / 100.0, 0.6, 0.3);
        assert!(c.0 >= last.0 && c.1 >= last.1 && c.2 <= last.2);
        last = c;
    }
}

#[test]
fn every_style_starts_untouched_and_ends_empty() {
    let card = test_card(true);
    for (style, name_style) in STYLES.iter().enumerate() {
        for fade in [0.0, 50.0, 100.0] {
            let set = |p: f64| {
                vec![
                    ("style", leak(style as f64)),
                    ("progress", leak(p)),
                    ("fadeStart", leak(fade)),
                ]
            };
            assert_eq!(run(&card, &set(0.0)), card);
            let tiny = run(&card, &set(1e-9));
            assert!(
                tiny.data
                    .iter()
                    .zip(&card.data)
                    .all(|(a, b)| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-3)),
                "{name_style} after 0"
            );
            assert!(run(&card, &set(100.0)).data.iter().all(|p| *p == [0.0; 4]));
            if fade < 100.0 {
                let almost = run(&card, &set(100.0 - 1e-3));
                assert!(
                    almost.data.iter().all(|p| p.iter().all(|v| v.abs() < 1e-3)),
                    "{name_style} before 100"
                );
            }
        }
    }
}

#[test]
fn the_flash_brightens_blooms_and_washes_out() {
    // A small mid-grey square on transparency.
    let mut img = Image::new(120, 120);
    for y in 50..70 {
        for x in 50..70 {
            img.data[y * 120 + x] = [0.5, 0.5, 0.5, 1.0];
        }
    }
    let at = |set: &[(&str, &[f64])]| run(&img, set);
    // Before the fade: 70 % (peak) with fade start 100 %: 2³ × 0.5 = 4 in the square.
    let lit = at(&[
        ("progress", &[70.0]),
        ("fadeStart", &[100.0]),
        ("washOut", &[0.0]),
        ("glowAmount", &[0.0]),
    ]);
    assert!((lit.data[60 * 120 + 60][0] - 4.0).abs() < 1e-4);
    assert_eq!(lit.data[10 * 120 + 10], [0.0; 4]);
    // With bloom, light spills past the square's edge.
    let bloom = at(&[
        ("progress", &[70.0]),
        ("fadeStart", &[100.0]),
        ("washOut", &[0.0]),
    ]);
    assert!(bloom.data[60 * 120 + 80][0] > 0.05 && bloom.data[60 * 120 + 80][3] > 0.05);
    // Wash out 100 %: the square is the flash colour (plus its own bloom spill).
    let washed = at(&[
        ("progress", &[70.0]),
        ("fadeStart", &[100.0]),
        ("washOut", &[100.0]),
        ("flashColor", &[0.0, 1.0, 0.0, 1.0]),
        ("glowAmount", &[0.0]),
    ]);
    assert_eq!(washed.data[60 * 120 + 60], [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn defocus_blurs_and_keeps_the_light() {
    let mut img = Image::new(100, 100);
    for y in 0..100 {
        for x in 0..50 {
            img.data[y * 100 + x] = [1.0; 4];
        }
    }
    let out = run(
        &img,
        &[
            ("style", &[1.0]),
            ("progress", &[40.0]),
            ("blurRadius", &[40.0]),
        ],
    );
    // A soft edge, symmetric about the cut, total coverage kept (no fade yet).
    let a = |x: usize| out.data[50 * 100 + x][3];
    assert!(a(45) < 1.0 && a(45) > 0.5 && a(54) > 0.0 && a(54) < 0.5);
    assert!((a(45) + a(54) - 1.0).abs() < 0.02);
    // Away from the frame's own edges (where light blurs off the frame), coverage is kept.
    let total: f32 = (25..75)
        .flat_map(|y| (25..75).map(move |x| (x, y)))
        .map(|(x, y)| out.data[y * 100 + x][3])
        .sum();
    assert!((total / 2500.0 - 0.5).abs() < 0.01, "{}", total / 2500.0);
    // Flash-only doesn't blur.
    let flash = run(
        &img,
        &[
            ("style", &[0.0]),
            ("progress", &[40.0]),
            ("glowAmount", &[0.0]),
            ("washOut", &[0.0]),
        ],
    );
    assert_eq!(flash.data[50 * 100 + 54], [0.0; 4]);
}

#[test]
fn the_fade() {
    let img = grey(40, 40, 0.5);
    let set = |p: f64| {
        run(
            &img,
            &[
                ("style", &[1.0]),
                ("progress", leak(p)),
                ("blurRadius", &[0.0]),
            ],
        )
    };
    assert_eq!(set(40.0), img);
    let mid = set(75.0);
    assert!(
        mid.data
            .iter()
            .all(|p| (p[3] - 0.5).abs() < 1e-5 && (p[0] - 0.25).abs() < 1e-5)
    );
}

#[test]
fn half_resolution_matches() {
    let card = test_card(false);
    let half_card = {
        let (w, h) = (card.width / 2, card.height / 2);
        let mut img = Image::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let mut s = [0.0f32; 4];
                for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = card.data[(2 * y + b) * card.width + 2 * x + a];
                    for c in 0..4 {
                        s[c] += p[c] * 0.25;
                    }
                }
                img.data[y * w + x] = s;
            }
        }
        img
    };
    for (style, name) in STYLES.iter().enumerate() {
        let set: [(&str, &[f64]); 3] = [
            ("progress", &[60.0]),
            ("style", leak(style as f64)),
            ("glowRadius", &[30.0]),
        ];
        let full = run_s(&card, 1.0, &set);
        let half = run_s(&half_card, 0.5, &set);
        let mut total = 0.0f32;
        for y in 0..half.height {
            for x in 0..half.width {
                for c in 0..4 {
                    let f = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .iter()
                        .map(|(a, b)| full.data[(2 * y + b) * full.width + 2 * x + a][c])
                        .sum::<f32>()
                        / 4.0;
                    total += (f - half.data[y * half.width + x][c]).abs();
                }
            }
        }
        let mean = total / (half.data.len() * 4) as f32;
        assert!(mean < 0.04, "{name}: {mean}");
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("progress", &[f64::NAN][..])][..],
        &[
            ("progress", &[50.0]),
            ("exposure", &[1e300]),
            ("glowRadius", &[1e300]),
            ("glowAmount", &[f64::NAN]),
        ],
        &[
            ("progress", &[50.0]),
            ("blurRadius", &[1e300]),
            ("peak", &[0.0]),
            ("fadeStart", &[-1e300]),
        ],
        &[
            ("progress", &[50.0]),
            ("flashColor", &[f64::NAN, 1e300, -1.0, 1.0]),
            ("washOut", &[1e300]),
        ],
    ] {
        for style in 0..STYLES.len() {
            let mut s: Vec<(&str, &[f64])> = set.to_vec();
            s.push(("style", leak(style as f64)));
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
        &[("progress", &[50.0]), ("style", &[2.0])],
    );
    run(
        &Image::new(3, 900),
        &[("progress", &[50.0]), ("style", &[2.0])],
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
            "flash",
            summary(
                &run(&card, &[("progress", &[60.0]), ("glowRadius", &[20.0])]),
                2.0,
            ),
        ),
        (
            "defocus",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[55.0]),
                        ("style", &[1.0]),
                        ("blurRadius", &[12.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "both",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[80.0]),
                        ("style", &[2.0]),
                        ("glowRadius", &[15.0]),
                        ("flashColor", &[0.6, 0.8, 1.0, 1.0]),
                    ],
                ),
                2.0,
            ),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "flash",
        "4c44657256496a72645273726952737266496a72674465726e426372784263727e426272804262724322323c020101024f47737271649172ffffff72ffffff72816591726b47747283436f72ff4e5772ff4e577295426e724622393d0201010251498572fef5ff72ffffff72ffffff72fff6ff726e49877295448172ff5b4572ff5a4572a7427e724723423d030102034f4896727166b572ffffff72ffffff728167b6726c49997284459472ff4f7072ff4e70729542927247234c3e030102034c47a572564faf72645cb872695eb8726655b0726750ab726e4da9727848a8727d44a7728042a67246245740020103034a47b47261e2c37276ffcb7278ffcc727affcb727cffca727effc97279e0c2727546ba727c42b97245256142020203043a388e5b488d975e55e29d6258e69e635be79e635de69d635fe29c625b8d985e5a39945d5f35925d341d4c3402010303423db1684740b6694c43b7695045b7695445b7695945b7695d43b7696140b769663db6696c3cb5683b205e3a01010202",
    ),
    (
        "defocus",
        "08061060161320922824309a2a24309b1c13219b1608189b1d07159b2908139b2b0713991e0612860e030b4d04010315110e1e92393448de6b6674ea6d6675eb42354aeb28122beb3d0c21eb660e1beb680e1be83f0a1ccb19051275060105201613279a4d4960ea928e9ef7958e9ef7564963f7301736f74e0e26f78a111df78c111cf5500c20d61c05157c06010622120f279b3a3655eb6c6881f76f6881f8433757f82a1539f83f0e2ef8681028f86a0f27f5410b27d71a05197c060107220c0c259a1e2241ea323c52f6353f52f7282f44f722243bf72a1f38f7371736f7390e35f42b0930d516051c7b060108220a0f2592152a3ade1d4540ea204d40ea214b3fea224a3eea24413dea252a3cea26123be8220933cb14051e7506010820090d227c112535bd173b39c7194239c71b4339c71d4239c71e3b39c71f2538c71f1037c51c082fad11041b640501081b0506164d090e22750c15247b0e17257b0f17257b1017257b1115257b120e247b1307247a12041f6b0b02123e03010511",
    ),
    (
        "both",
        "08080b0709090c080b0a0f090d0c110a0e0c120b0f0c120c0f0c120c0e0b100b0c090e0a0b080c0809060a070805080609090c080a0a0e080c0b100a0e0d120b0f0e140c100e140d100d130d0f0c120c0d0a100b0b090d0909070b07080609060a0a0e090c0b100a0e0d120b100f150d110f160e1210170f120f160e110e140e0f0c120c0d0a0f0a0b080c0809070b070b0b0f090c0c110a0f0e140c1110160e1311180f1311191013101810120f160f100d130d0e0b100b0b080d090a070b080b0b0f090c0c110a0f0e140c1110160e1311180f1311191013101810120f160f100d130d0e0b100b0b080d090a070b080a0a0e090b0b100a0e0d120b100f150d110f160e1210170f120f160e110e150e0f0c120c0d0a0f0a0b080c0809070b0709090c070a0a0e080c0b100a0e0d120b0f0d140c0f0e140d0f0d130d0e0c120c0d0a100b0b090d0909070b070806090608080b0709090c080b0a0f090c0c110a0d0c120b0e0c120c0e0c120b0d0b100b0c090e0a0a080c0808060a0707050906",
    ),
];

#[test]
fn iris_defocus_blooms_a_point_into_a_disc_and_ends_exact() {
    let (w, h) = (64usize, 64usize);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    img.data[32 * w + 32] = [1.0; 4];
    let go = |pr: f64| {
        let flat = with(PARAMS, [w as f64, h as f64], &[("style", &[3.0]), ("progress", &[pr]), ("blurRadius", &[10.0])]);
        let mut o = img.clone();
        let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    assert_eq!(go(0.0), img);
    let mid = go(50.0);
    assert!(mid.data[32 * w + 35][0] > 0.0, "spread into a disc");
    assert!(go(100.0).data.iter().all(|p| *p == [0.0; 4]));
}

#[test]
fn each_later_control_changes_the_transition() {
    let card = test_card(true);
    let go = |style: f64, set: &[(&str, &[f64])]| {
        let mut v = vec![("style", leak(style)), ("progress", leak(55.0))];
        v.extend_from_slice(set);
        run(&card, &v)
    };
    let sets: [(f64, &str, &[f64]); 11] = [
        (0.0, "glowThreshold", &[30.0]),
        (0.0, "glowColor", &[0.0, 0.0, 1.0, 1.0]),
        (0.0, "widthX", &[300.0]),
        (0.0, "widthY", &[20.0]),
        (0.0, "widthRed", &[300.0]),
        (0.0, "widthGreen", &[10.0]),
        (0.0, "widthBlue", &[300.0]),
        (1.0, "blurHeight", &[10.0]),
        (1.0, "defocusBright", &[200.0]),
        (3.0, "irisThreshold", &[10.0]),
        (0.0, "direction", &[1.0]),
    ];
    for (style, id, v) in sets {
        assert_ne!(go(style, &[(id, v)]), go(style, &[]), "{id} did nothing");
    }
    assert_eq!(run(&card, &[("direction", &[1.0]), ("progress", &[100.0])]), card);
    assert!(run(&card, &[("direction", &[1.0]), ("progress", &[0.0])]).data.iter().all(|p| *p == [0.0; 4]));
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("progress", &[60.0]), ("style", &[2.0]), ("widthX", &[0.0]), ("blurHeight", &[1000.0])]);
    }
}

#[test]
fn lens_noise_dirties_only_the_defocus() {
    let card = test_card(false);
    let go = |style: f64, noise: f64| run_s(&card, 1.0, &[("progress", &[40.0]), ("style", &[style]), ("lensNoise", &[noise])]);
    assert_ne!(go(1.0, 100.0), go(1.0, 0.0));
    assert_eq!(go(0.0, 100.0), go(0.0, 0.0));
}

#[test]
fn iris_roundness_rim_and_noise_seed() {
    let card = test_card(false);
    let go = |set: &[(&str, &[f64])]| run_s(&card, 1.0, &[&[("progress", &[60.0][..]), ("style", &[3.0][..])], set].concat());
    let hex: &[(&str, &[f64])] = &[("blades", &[5.0])];
    let plain = go(hex);
    assert_eq!(go(&[hex, &[("roundness", &[0.0]), ("rim", &[0.0])]].concat()), plain);
    for set in [("roundness", 100.0), ("rim", 100.0), ("rim", -100.0)] {
        assert_ne!(go(&[hex, &[(set.0, &[set.1])]].concat()), plain, "{set:?}");
    }
    // Fully round blades are a round iris (the weights leave a flat disc).
    let round = go(&[hex, &[("roundness", &[100.0])]].concat());
    assert!(max_diff(&round, &go(&[])) < 1e-4);
    assert_ne!(go(&[("lensNoise", &[100.0])]), go(&[("lensNoise", &[100.0]), ("noiseSeed", &[7.0])]));
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("progress", &[60.0]), ("style", &[3.0]), ("rim", &[100.0])]);
    }
}
