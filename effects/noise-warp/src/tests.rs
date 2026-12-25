use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

fn run_at(img: &Image, scale: f64, time: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), time).unwrap();
    out
}

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    run_at(img, 1.0, 0.0, set)
}

fn std_of(d: &[[f32; 2]], ch: usize) -> f64 {
    let n = d.len() as f64;
    let m = d.iter().map(|v| v[ch] as f64).sum::<f64>() / n;
    (d.iter().map(|v| (v[ch] as f64 - m).powi(2)).sum::<f64>() / n).sqrt()
}

fn field_with(swirl: bool, size: f64, octaves: f64, roughness: f64) -> Field {
    Field {
        swirl,
        size,
        octaves,
        roughness,
        z: 0.37,
        offset: [0.0, 0.0],
    }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_NoiseWarp");
    assert_eq!(v["category"], "Majestic VFX");
    // 9 one-value parameters and one point.
    assert_eq!(flat_len(PARAMS), 14);
}

#[test]
fn zero_amount_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])]), card);
}

#[test]
fn amount_is_about_two_standard_deviations_whatever_the_detail() {
    for swirl in [false, true] {
        for (octaves, roughness) in [(1.0, 0.5), (4.0, 0.5), (6.0, 0.8), (2.5, 0.3)] {
            let d = displacement(&field_with(swirl, 40.0, octaves, roughness), 400, 400, 1);
            for ch in 0..2 {
                let s = std_of(&d, ch);
                assert!(
                    (s - 0.5).abs() < 0.15,
                    "swirl {swirl}, {octaves} octaves, roughness {roughness}: std {s}"
                );
            }
        }
    }
}

#[test]
fn grids_match_computing_every_pixel() {
    // Octaves are computed on grids and interpolated; against computing the noise at every
    // pixel, the difference stays around 2 % of the spread.
    for (swirl, limit) in [(false, 0.015), (true, 0.03)] {
        let f = field_with(swirl, 150.0, 4.0, 0.5);
        let exact = displacement_with(&f, 300, 200, 9, 1000.0);
        let d = displacement(&f, 300, 200, 9);
        let rms = (d
            .iter()
            .zip(&exact)
            .map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)) as f64)
            .sum::<f64>()
            / (2.0 * d.len() as f64))
            .sqrt();
        assert!(rms < limit, "swirl {swirl}: rms difference {rms}");
    }
}

#[test]
fn swirling_has_no_divergence() {
    // The curl of a field neither bunches nor stretches: its divergence is ~0, while a
    // turbulent field's isn't.
    let div = |swirl: bool| {
        let (w, h) = (200, 200);
        let d = displacement(&field_with(swirl, 80.0, 1.0, 0.5), w, h, 4);
        let mut sum = 0.0f64;
        let mut mag = 0.0f64;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let ddx = (d[y * w + x + 1][0] - d[y * w + x - 1][0]) as f64 / 2.0;
                let ddy = (d[(y + 1) * w + x][1] - d[(y - 1) * w + x][1]) as f64 / 2.0;
                sum += (ddx + ddy).abs();
                mag += ddx.abs() + ddy.abs();
            }
        }
        sum / mag
    };
    assert!(div(true) < 0.05, "swirl divergence ratio {}", div(true));
    assert!(
        div(false) > 0.4,
        "turbulent divergence ratio {}",
        div(false)
    );
}

#[test]
fn half_resolution_matches_full_resolution() {
    let full = displacement(&field_with(false, 60.0, 3.0, 0.5), 128, 128, 2);
    let half = displacement(&field_with(false, 30.0, 3.0, 0.5), 64, 64, 2);
    // Half-resolution pixel (x, y) covers full-resolution pixels 2x … 2x + 1.
    let mut worst = 0.0f32;
    for y in 0..64 {
        for x in 0..64 {
            for ch in 0..2 {
                let f = (full[2 * y * 128 + 2 * x][ch]
                    + full[2 * y * 128 + 2 * x + 1][ch]
                    + full[(2 * y + 1) * 128 + 2 * x][ch]
                    + full[(2 * y + 1) * 128 + 2 * x + 1][ch])
                    / 4.0;
                worst = worst.max((half[y * 64 + x][ch] - f).abs());
            }
        }
    }
    assert!(worst < 0.06, "{worst}");
}

#[test]
fn the_warp_moves_pixels_by_about_the_amount() {
    // A fine vertical stripe pattern: displaced stripes differ from the original by a lot,
    // and more with more Amount.
    let (w, h) = (120, 80);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if (x / 3) % 2 == 0 { 1.0 } else { 0.0 };
            img.data[y * w + x] = [v, v, v, 1.0];
        }
    }
    let change = |amount: f64| {
        let out = run(
            &img,
            &[("amount", &[amount]), ("edges", &[1.0]), ("size", &[40.0])],
        );
        out.data
            .iter()
            .zip(&img.data)
            .map(|(a, b)| (a[0] - b[0]).abs() as f64)
            .sum::<f64>()
            / (w * h) as f64
    };
    assert!(
        change(0.3) < 0.1,
        "a third of a pixel barely moves 3 px stripes"
    );
    assert!(change(6.0) > 0.25, "6 px scrambles them");
}

#[test]
fn evolution_animates_with_time_and_holds_when_speed_is_zero() {
    let card = test_card(false);
    let a = run_at(&card, 1.0, 0.0, &[]);
    let b = run_at(&card, 1.0, 1.0, &[]);
    assert!(max_diff(&a, &b) > 0.05, "default speed animates");
    let s0 = [("speed", &[0.0][..])];
    assert_eq!(run_at(&card, 1.0, 0.0, &s0), run_at(&card, 1.0, 3.0, &s0));
    // Evolution moves through the field like time does: 0.3 turns/s for 1 s = 108°.
    let c = run_at(
        &card,
        1.0,
        0.0,
        &[("speed", &[0.0]), ("evolution", &[108.0])],
    );
    assert!(max_diff(&b, &c) < 1e-3);
    // Different seeds, different warps.
    assert!(max_diff(&a, &run(&card, &[("seed", &[5.0])])) > 0.05);
}

#[test]
fn repeat_edges_keep_full_frame_footage_opaque() {
    let full = Image {
        width: 40,
        height: 30,
        data: vec![[0.5, 0.4, 0.3, 1.0]; 1200],
    };
    let out = run(&full, &[("amount", &[30.0]), ("edges", &[1.0])]);
    assert!(max_diff(&out, &full) < 1e-5);
    let out = run(&full, &[("amount", &[30.0])]);
    assert!(
        out.data.iter().any(|p| p[3] < 0.9),
        "transparent edges pull in transparency"
    );
}

#[test]
fn pixels_stay_valid_premultiplied() {
    let card = test_card(true);
    for style in [0.0, 1.0] {
        let out = run(
            &card,
            &[("style", &[style]), ("amount", &[12.0]), ("size", &[20.0])],
        );
        for p in &out.data {
            assert!(
                (0.0..=1.0 + 1e-5).contains(&p[3]) && p[0] >= 0.0 && p[0] <= p[3] * 4.0 + 1e-4,
                "{p:?}"
            );
        }
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("amount", &[f64::NAN][..])][..],
        &[("amount", &[1e300]), ("size", &[1e-300])],
        &[("offset", &[f64::INFINITY, 1.0]), ("evolution", &[1e300])],
        &[
            ("complexity", &[f64::NAN]),
            ("roughness", &[-5.0]),
            ("seed", &[-1.0]),
        ],
        &[("speed", &[1e30])],
    ] {
        let out = run_at(&card, 1.0, 1e9, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), &[]);
    run(&Image::new(1, 1), &[("amount", &[100.0])]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run_at(&card, 1.0, 0.5, &[]), run_at(&card, 1.0, 0.5, &[]));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "turbulent",
            summary(&run(&card, &[("amount", &[6.0]), ("size", &[24.0])]), 1.0),
        ),
        (
            "turbulent_rough_repeat",
            summary(
                &run_at(
                    &card,
                    1.0,
                    0.8,
                    &[
                        ("amount", &[4.0]),
                        ("size", &[12.0]),
                        ("complexity", &[6.0]),
                        ("roughness", &[80.0]),
                        ("edges", &[1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "swirling_seeded",
            summary(
                &run(
                    &card,
                    &[
                        ("style", &[1.0]),
                        ("amount", &[5.0]),
                        ("size", &[30.0]),
                        ("seed", &[42.0]),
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
        "turbulent",
        "0a081bca0e0a25f5413a51ff8e8694ff1c0a24ff1d0a1fef0f040d6c030103170201020d0100010524091bd6060104200000010908061c9e514c65fff3f2f4ff261534ff1f0a28ff250a24ff250a21ff260a20fa270a22f91d0718ae00000000000000000403104c1c163eff7b758fff463958ff1f0a2cff7f111dff86111affb31416ff3e0c26ff1505147a000000000000000002020b300f0a3cff150a3aff1a0a36ff1f0a32ffa4131bffff1a0dffba1518ff290a2cee03010310000000000000000008062599100a3eff1b3f41ff1a0e3bff1e0a37ff6c0f28ff690f2aff490c30ff0e031150000000000000000003020f39111642ff227946ff2bb849f7258442e5286944ff25173eff270a3dff2c0a3cff0401051600000000000000000806288d12243acf111e32ae110838bd16083dc91b2639c61e2e37c425093fed26093adf000000000000000000000000080527860b062d9a0f083bc209041f640100020819083cc21a0738ba1e0838be13041f6c010002060000000000000000",
    ),
    (
        "turbulent_rough_repeat",
        "0d0a22ff120a22ff160a20ff190a1fff1b0a1fff1e0a1fff230a1fff270a1fff290a1fff2b0a24ff0a02083a000000000d0a29ff2b2644ff7d7989ff271930ff1c0a22ff1e0a26ff2f0b25ff330b22ff290a22ff2c0a28ff12041267000000000e0a2cff5a556fffa09eacffa9a3b0ff1e0a2cff1f0a30ff1f0a2cff480d23ffce1613ff3b0b28ff1f0720b0000000000f0a33ff160f3bff78738dff7e768eff1c0a35ff1d0a35ff360c2dffa6131bff9d121eff3e0c2cff26092ede000000000e0a38ff120a3aff140a3cff180a3aff1c0e3bff1d0a3aff2b0b35ff360b34ff2c0b36ff2b0a37ff270933dd00000000101042f91d5644fe227345fa268346ff268743eb2a9546f7254741ff230f3aff29193dff28093be90e03144d000000000b0734b30d0838c00c062e9c0d062d9916083cc6140f2fa41e4f38c32a8d44ef1c0834b91e0737b807020b26000000000f0a50ff110a50ff130a4df8160a50ff1b0a50ff1c0949ed1e0a4aef1e083dcf220840d42b0a50ff11041e6100000000",
    ),
    (
        "swirling_seeded",
        "0d0a23f50f0a26ff332b41ff2a1e34ff130717b80803094a000000000e040d6710040d6a1e0717b71f0717b3000000000f0a2cff4f4964ffd1cfd5ffffffffff3c2f45ff1d0a23fc150715aa230a22ff270a23ff2b0a26ff18051589000000000c092adc221b44ffa7a3b4fff6f5f7ff7f7687ff1d0a28ff200a29ff210a29ff8e121affc71515ff5b0e25ff170515820b082cd1110a3bff150a3aff261946ff504463ff1c0a30ff1f0a30ff410c2cfff3190fffba151aff410b2cf50f030f550d0a3bf3121541ff1f6044ff170a3eff1b0a39ff1f0a38ff220a36ff250a3aff500d30ff3a0b36ff25092fd60200020a0b0838c80b0732ae184d38c2278c47ff235d43ff1e133eff200a3cff241640ff280a40ff2a0a41ff280939e60e03124e0705277d110948eb130840d3142231a9182b37bd2dad49fd2a9646f3261842ff24093ddf200735bb0a020f38000000000000000009052473060316460f062f981c0a4bf4160733a9180933af1f0a39cf1d0734b20d03174a0000000000000000",
    ),
];

#[test]
fn double_bubble_moves_over_time_and_chroma_splits_colour() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])], t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    let set: &[(&str, &[f64])] = &[("style", &[2.0]), ("amount", &[6.0]), ("size", &[20.0]), ("speed", &[0.0])];
    assert_ne!(go(set, 0.0), go(set, 1.0), "the two fields drift");
    let grey = go(&[("amount", &[6.0]), ("size", &[20.0])], 0.0);
    let split = go(&[("amount", &[6.0]), ("size", &[20.0]), ("chroma", &[60.0])], 0.0);
    let diff: f32 = grey.data.iter().zip(&split.data).map(|(a, b)| (a[0] - b[0]).abs() + (a[2] - b[2]).abs()).sum();
    let same_g: f32 = grey.data.iter().zip(&split.data).map(|(a, b)| (a[1] - b[1]).abs()).sum();
    assert!(diff > 0.1 && same_g < 1e-3, "{diff} {same_g}");
}
