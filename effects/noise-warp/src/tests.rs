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
    // 13 one-value parameters of 1.20.0 and before (one a point), then the adjustments and
    // the newer ones (three of them colours).
    assert_eq!(flat_len(PARAMS), 14 + 10 + 10 + 3 * 4 + 6 + 1);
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
    let out = run(&full, &[("amount", &[30.0]), ("edges", &[0.0])]);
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
            summary(&run(&card, &[("amount", &[6.0]), ("size", &[24.0]), ("complexity", &[4.0])]), 1.0),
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
                        ("complexity", &[4.0]), ("seed", &[42.0]),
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
        "0d0a23ff0f0a26ff413a51ff8d8694ff1c0a24ff1f0a21ff220a20ff240a21ff260a20ff270a20ff2a0a20ff060104200d0a2dff0d0a2eff514c65fff3f2f4ff261533ff1f0a28ff250a24ff250a21ff270a21ff280a22ff1d0718ae000000000e0a33ff0d0a35ff1c163eff7b758fff463958ff1f0a2cff7f111dff86111affb31416ff3e0c26ff1505147a00000000100a37ff0d0a3bff0f0a3cff150a3aff1a0a36ff1f0a32ffa4131bffff190dffba1518ff290a2cee03010310000000000f0a3bff0d0a3eff100a3eff1b3f41ff1a0e3bff1e0a37ff6c0f28ff690f2aff490c30ff0e03115100000000000000000d0a42ff111642ff227946ff2bb849f7258442e5286944ff25173eff270a3dff2c0a3cff04010516000000000000000009072fa912243acf111e32ae110838bd17083ecc1b2639c61e2e37c425093fed26093adf000000000000000000000000080527860b062d9a110840d1180a4fff1d0a4fff1f0a4cf81a0738bb1e0838be13041f6c010002060000000000000000",
    ),
    (
        "turbulent_rough_repeat",
        "0d0a22ff120a22ff160a20ff190a1fff1b0a1fff1e0a1fff230a1fff270a1fff290a1fff2b0a24ff0a02083a000000000d0a29ff2b2644ff7e7989ff271930ff1c0a22ff1e0a26ff2f0b25ff330b22ff290a22ff2c0a28ff12041267000000000e0a2cff5a556fffa09eacffa9a3b0ff1e0a2cff1f0a30ff1f0a2cff480d23ffcd1613ff3b0b28ff1f0720b0000000000f0a33ff160f3bff78738dff7e768eff1c0a35ff1d0a35ff360c2dffa6131bff9d121eff3e0c2cff26092ede000000000e0a38ff120a3aff140a3cff180a3aff1c0d3bff1d0a3aff2b0b35ff360b34ff2d0b36ff2b0a37ff270933dd00000000101042fa1d5644fe227345fa268446ff268743eb2a9546f7254741ff230f3aff29193dff28093be90e03144d000000000b0734b30d0838c00c062e9c0d062d9916083cc5140e2fa41e4f38c32a8d44ef1c0834b91e0737b807020b26000000000f0a50ff110a50ff130a4df8160a50ff1b0a50ff1c0949ed1e0a4aef1e083ed0220840d42b0a50ff11041e6100000000",
    ),
    (
        "swirling_seeded",
        "0e0a24ff0f0a26ff332b41ff2a1e34ff1b0a20ff1d0a21ff210a21ff240a21ff260a20ff290a20ff1f0717b4000000000f0a2bff4f4a64ffd1cfd5ffffffffff3c2f45ff1d0a23ff200a20ff230a22ff270a23ff2b0a26ff18051489000000000e0a30ff221b44ffa7a3b4fff6f5f7ff7f7687ff1d0a28ff200a29ff210a29ff8e121affc71615ff5b0e25ff170515820e0a36ff110a3bff150a3aff261946ff514463ff1c0a30ff1f0a30ff400c2cfff3190fffba151aff410c2cf40f030f550e0a3dff121541ff1f6044ff170a3eff1b0a39ff1f0a38ff220a36ff250a3aff500d30ff3b0b36ff25092fd6020002090b0838c80b0732ae184d38c2278c47ff235d43ff1e133eff200a3cff241540ff280a40ff2a0a41ff280939e60e03124f0e0a4fff110a4bf6130840d3142331a9182c37bd2dad49fd2a9646f3261842ff24093ddf200735bb0a020f38000000000e0a4dfc120a4fff160a4efd190a4fff1c0a4bf419083bc4180933af1f0a39cf1d0734b10d03174a0000000000000000",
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

#[test]
fn adjustments_scale_turn_and_move_the_warp() {
    // A horizontal ramp in red, a vertical one in green: what was read tells where from.
    let (w, h) = (96usize, 96usize);
    let mut img = Image::new(w, h);
    for (i, p) in img.data.iter_mut().enumerate() {
        *p = [(i % w) as f32 / w as f32, (i / w) as f32 / h as f32, 0.5, 1.0];
    }
    let base: [(&str, &[f64]); 2] = [("amount", &[5.0]), ("size", &[30.0])];
    let go = |extra: &[(&str, &[f64])]| run(&img, &[&base[..], extra].concat());
    let moved = |o: &Image, ch: usize| {
        (20..76).flat_map(|y| (20..76).map(move |x| y * w + x)).map(|i| (o.data[i][ch] - img.data[i][ch]).abs()).sum::<f32>()
    };
    let a = go(&[]);
    assert!(moved(&a, 0) > 1.0 && moved(&a, 1) > 1.0);
    let no_x = go(&[("amountX", &[0.0])]);
    assert!(moved(&no_x, 0) < 1e-2 && moved(&no_x, 1) > 1.0);
    // A quarter turn puts the sideways movement up and down.
    let turned = go(&[("amountY", &[0.0]), ("warpAngle", &[90.0])]);
    assert!(moved(&turned, 0) < 1e-2 && moved(&turned, 1) > 1.0);
    let still_red = go(&[("redAmount", &[0.0])]);
    assert!(moved(&still_red, 0) < 1e-2 && moved(&still_red, 1) > 1.0);
    let shifted = go(&[("amount", &[0.0]), ("picShiftX", &[12.0])]);
    assert!((shifted.data[48 * w + 60][0] - 48.0 / 96.0).abs() < 1e-3);
    let zoomed = go(&[("amount", &[0.0]), ("picZoom", &[200.0])]);
    assert!((zoomed.data[48 * w + 72][0] - 60.0 / 96.0).abs() < 1e-2);
    // Tile and Reflect fill what a shift brings in.
    let tile = go(&[("amount", &[0.0]), ("picShiftX", &[12.0]), ("edges", &[2.0])]);
    assert!((tile.data[48 * w + 2][0] - 86.0 / 96.0).abs() < 1e-3, "{:?}", tile.data[48 * w + 2]);
    let mirror = go(&[("amount", &[0.0]), ("picShiftX", &[12.0]), ("edges", &[3.0])]);
    assert!((mirror.data[48 * w + 2][0] - 9.0 / 96.0).abs() < 1e-3, "{:?}", mirror.data[48 * w + 2]);
    assert_ne!(go(&[("sizeX", &[300.0])]), a);
    let flat = with(PARAMS, [w as f64, h as f64], &[("speed", &[0.0]), ("flowX", &[10.0])]);
    let at = |t: f64| {
        let mut o = img.clone();
        let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    assert!(max_diff(&at(0.0), &at(1.0)) > 0.01, "the field flows");
}

#[test]
fn color_smear_fringes_edges_and_keeps_the_middle() {
    let (w, h) = (80usize, 80usize);
    let mut img = Image::new(w, h);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = if ((i % w) / 4) % 2 == 0 { 1.0 } else { 0.0 };
        *p = [v, v, v, 1.0];
    }
    let out = run(&img, &[("style", &[3.0])]);
    let split = |x: usize| (out.data[40 * w + x][0] - out.data[40 * w + x][2]).abs();
    assert!(split(40) < 0.1, "centre {}", split(40));
    assert!((60..78).map(split).fold(0.0, f32::max) > 0.3, "edges fringe");
    assert_eq!(run(&img, &[("style", &[3.0]), ("smearAmount", &[0.0])]).data[40 * w + 70][0], img.data[40 * w + 70][0]);
}

#[test]
fn many_smear_steps_look_like_few_and_the_new_smear_controls_work() {
    let card = test_card(false);
    let smear = |set: &[(&str, &[f64])]| run(&card, &[&[("style", &[3.0][..])], set].concat());
    // 60 steps are drawn at every other pixel; on average they match 20 at every pixel.
    let (a, b) = (smear(&[("smearSteps", &[20.0])]), smear(&[("smearSteps", &[60.0])]));
    let off: f32 = a.data.iter().zip(&b.data).map(|(p, q)| (p[1] - q[1]).abs()).sum::<f32>() / a.data.len() as f32;
    assert!(off < 0.03, "{off}");
    let plain = smear(&[]);
    assert!(max_diff(&plain, &smear(&[("smearCenter", &[0.0, 0.0])])) > 0.1);
    assert!(max_diff(&plain, &smear(&[("smearBrightness", &[50.0])])) > 0.1);
    let uneven: &[(&str, &[f64])] = &[("color1", &[0.2, 0.0, 0.0, 1.0])];
    assert!(max_diff(&smear(uneven), &smear(&[uneven, &[("whiteBalance", &[0.0])]].concat())) > 0.1);
    let double = |set: &[(&str, &[f64])]| run(&card, &[&[("style", &[2.0][..]), ("size", &[24.0])], set].concat());
    assert_ne!(double(&[]), double(&[("complexityB", &[4.0])]));
    assert_ne!(double(&[]), double(&[("seedB", &[7.0])]));
}

#[test]
fn vertical_edges_of_their_own() {
    let card = test_card(false);
    let (w, h) = (card.width, card.height);
    for style in [0.0, 3.0] {
        let go = |edges: f64, vertical: f64| {
            run(&card, &[("style", &[style]), ("amount", &[0.0]), ("smearAmount", &[0.0]), ("picShiftX", &[10.0]), ("picShiftY", &[10.0]), ("edges", &[edges]), ("edgesY", &[vertical])])
        };
        assert_eq!(go(3.0, 0.0), go(3.0, 4.0), "{style}: the same as Edges");
        let o = go(3.0, 1.0);
        assert!(o.data[2 * w + w / 2][3] < 0.01 && o.data[(h / 2) * w + 2][3] > 0.99, "{style}");
        let o = go(0.0, 4.0);
        assert!(o.data[2 * w + w / 2][3] > 0.99 && o.data[(h / 2) * w + 2][3] < 0.01, "{style}");
    }
    run(&Image::new(1, 1), &[("edgesY", &[1e300]), ("chroma", &[50.0])]);
}
