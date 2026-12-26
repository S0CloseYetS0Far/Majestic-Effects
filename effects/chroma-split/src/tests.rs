use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

/// With transparent edges, unless `set` picks others.
fn run(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[&[("edges", &[0.0][..])][..], set].concat());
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

/// A transparent frame with one opaque white pixel column at `x`.
fn line(w: usize, h: usize, x: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        img.data[y * w + x] = [1.0, 1.0, 1.0, 1.0];
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_ChromaSplit");
    assert_eq!(v["category"], "Majestic VFX");
    // 16 one-value parameters, one point (2 values) and three colours.
    assert_eq!(flat_len(PARAMS), 18 + 12);
}

#[test]
fn nothing_to_split_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[("fringe", &[0.0])]), card);
    assert_eq!(run(&card, 1.0, &[("mix", &[0.0])]), card);
}

#[test]
fn channel_offset_moves_red_and_blue_apart() {
    let img = line(21, 3, 10);
    // 0 lens fringe, 3 px to the right (90°).
    let out = run(&img, 1.0, &[("fringe", &[0.0]), ("offsetDistance", &[3.0])]);
    let px = |x: usize| out.data[21 + x];
    assert_eq!(px(13), [1.0, 0.0, 0.0, 1.0], "red moved right by 3");
    assert_eq!(px(7), [0.0, 0.0, 1.0, 1.0], "blue moved left by 3");
    assert_eq!(px(10), [0.0, 1.0, 0.0, 1.0], "green stayed");
    assert_eq!(px(0), [0.0; 4]);
    // Half a pixel: the line spreads over two pixels instead of jumping.
    let half = run(&img, 1.0, &[("fringe", &[0.0]), ("offsetDistance", &[0.5])]);
    assert!(
        (half.data[21 + 10][0] - 0.5).abs() < 1e-6 && (half.data[21 + 11][0] - 0.5).abs() < 1e-6
    );
}

#[test]
fn offset_angle_follows_effectcraft_convention() {
    let d = direction(0.0);
    assert!(
        d[0].abs() < 1e-12 && (d[1] + 1.0).abs() < 1e-12,
        "0° points up"
    );
    let d = direction(90.0);
    assert!(
        (d[0] - 1.0).abs() < 1e-12 && d[1].abs() < 1e-12,
        "90° points right"
    );
}

#[test]
fn lens_aberration_is_zero_at_the_centre_and_grows_outward() {
    let c = [50.0, 50.0];
    assert_eq!(radial_shift(c, c, 70.0, 8.0, 2.0), [0.0, 0.0]);
    let near = radial_shift([60.0, 50.0], c, 70.0, 8.0, 2.0);
    let far = radial_shift([110.0, 50.0], c, 70.0, 8.0, 2.0);
    assert!(
        near[0] > 0.0 && far[0] > near[0] * 10.0,
        "quadratic growth: {near:?} {far:?}"
    );
    assert!(near[1].abs() < 1e-12, "points away from the centre");
    // At r_max the shift is exactly the Fringe Size.
    let edge = radial_shift([120.0, 50.0], c, 70.0, 8.0, 2.0);
    assert!((edge[0] - 8.0).abs() < 1e-9);
    // On a picture: a vertical line right of the centre gets red on its outer (right) side.
    let img = line(101, 5, 90);
    let out = run(&img, 1.0, &[("fringe", &[6.0]), ("falloff", &[1.0])]);
    let row = &out.data[2 * 101..3 * 101];
    let red_peak = (0..101)
        .max_by(|a, b| row[*a][0].total_cmp(&row[*b][0]))
        .unwrap();
    let blue_peak = (0..101)
        .max_by(|a, b| row[*a][2].total_cmp(&row[*b][2]))
        .unwrap();
    assert!(
        red_peak > 90 && blue_peak < 90,
        "red {red_peak}, blue {blue_peak}"
    );
}

#[test]
fn the_falloff_table_matches_powf() {
    for k in [0.25, 0.5, 1.0, 2.0, 3.3, 6.0] {
        let curve = FalloffCurve::new(k);
        for i in 0..=1000 {
            let t = i as f64 / 1000.0;
            // Shift error in pixels for the largest Fringe Size (500 px).
            let err = (f64::from(curve.at(t as f32)) - t.powf(k)).abs() * 500.0;
            // t^0.25 is steep near 0, where the table is least accurate.
            assert!(
                err < if k < 1.0 { 0.2 } else { 0.01 },
                "falloff {k}, t {t}: {err} px"
            );
        }
    }
}

#[test]
fn green_magenta_moves_green_against_red_and_blue() {
    let img = line(21, 3, 10);
    let out = run(
        &img,
        1.0,
        &[
            ("fringe", &[0.0]),
            ("offsetDistance", &[2.0]),
            ("spectrum", &[1.0]),
        ],
    );
    assert_eq!(out.data[21 + 8][1], 1.0, "green moved left by 2");
    assert_eq!(
        out.data[21 + 11][0],
        out.data[21 + 11][2],
        "red and blue move together"
    );
}

#[test]
fn alpha_is_the_union_and_pixels_stay_valid() {
    let card = test_card(false);
    let out = run(
        &card,
        1.0,
        &[("offsetDistance", &[4.0]), ("fringe", &[10.0])],
    );
    for p in &out.data {
        assert!((0.0..=1.0).contains(&p[3]));
        assert!(
            p[0] <= p[3] + 1e-6 && p[1] <= p[3] + 1e-6 && p[2] <= p[3] + 1e-6,
            "premultiplied: {p:?}"
        );
    }
}

#[test]
fn repeat_edges_keep_full_frame_footage_opaque() {
    let full = Image {
        width: 30,
        height: 20,
        data: vec![[0.5, 0.4, 0.3, 1.0]; 600],
    };
    let out = run(&full, 1.0, &[("offsetDistance", &[5.0]), ("edges", &[1.0])]);
    assert!(
        out.data
            .iter()
            .all(|p| (p[3] - 1.0).abs() < 1e-6 && (p[0] - 0.5).abs() < 1e-6)
    );
    // Transparent edges let the channels slide off: the borders get coloured. (No lens fringe
    // here: at the left edge it would pull red back the other way.)
    let out = run(
        &full,
        1.0,
        &[("offsetDistance", &[5.0]), ("fringe", &[0.0])],
    );
    assert_eq!(out.data[10 * 30][0], 0.0, "no red left at the left edge");
}

#[test]
fn half_resolution_shifts_half_as_many_pixels() {
    let img = line(41, 3, 20);
    let out = run(&img, 0.5, &[("fringe", &[0.0]), ("offsetDistance", &[6.0])]);
    assert_eq!(
        out.data[41 + 23][0],
        1.0,
        "6 layer pixels = 3 buffer pixels at Half"
    );
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("offsetDistance", &[f64::NAN][..])][..],
        &[("fringe", &[1e300]), ("falloff", &[-3.0])],
        &[
            ("center", &[f64::INFINITY, -1e300]),
            ("offsetAngle", &[f64::NAN]),
        ],
    ] {
        let out = run(&card, 1.0, set);
        assert!(out.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(
        run(&card, 1.0, &[("offsetDistance", &[2.5])]),
        run(&card, 1.0, &[("offsetDistance", &[2.5])])
    );
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        ("defaults", summary(&run(&card, 1.0, &[]), 1.0)),
        (
            "offset_diagonal",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("fringe", &[0.0]),
                        ("offsetDistance", &[3.5]),
                        ("offsetAngle", &[135.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "lens_green_magenta_repeat",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("fringe", &[-12.0]),
                        ("falloff", &[1.0]),
                        ("spectrum", &[1.0]),
                        ("edges", &[1.0]),
                        ("center", &[10.0, 8.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "half_mix",
            summary(
                &run(&card, 1.0, &[("offsetDistance", &[6.0]), ("mix", &[50.0])]),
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
        "210a00ff5f0a08ff6c0a0cff1b0a0eff1b0a10ff1e0a10ff210a10ff240a10ff270a0eff300a09ff2b0500ff2d0000ff6c0a00ffff0a23ffffa339ffc1a378ff1e0a31ff1e0a26ff210a25ffcb121fffee1221ffab0a1eff2b0500ff2a0000f15e0a00fffc472cffffffb6fffaffffff2b4776ff1e0a2dff210a2bffed1a0dffff1a16ff9a0a27ff2b0500ff270000de140a00ff740a34ffb9a377ff76a3c2ff1b0a47ff1e0a34ff210a33ff831220ff851225ff530a2fff2b0500ff240000ce120a00ff140a3bff160a3bff180a3bff1b0a3bff1e0a3bff210a3bff240a3bff270a3bff290a36ff2b0500ff240000ce140a00ff184443ff1c7e48ff217e48ff247e47ff267e47ff287e47ff284444ff270a42ff290a3aff2b0500ff270000de2f0800ff2e2531ff2a4234fe284233f5274232ed264231e9274231e9272532ed250833f529082afe2b0400ff2a0000f10d0900fe0c0914fd0c091dff0d0924ff0f0927ff120927ff130927ff140927ff140924ff160917fa190400c41e0000aa",
    ),
    (
        "offset_diagonal",
        "020a25ff060a3bff070a6eff080a2fff090a25ff0b0a25ff0c0a23ff0d0a22ff0e0a24ff100a21ff110500b00200000c050a2bff0f0acfff12a3ffff31a39dff1c0a2bff1c0a2bff1f0a18ff22120dff251220ff290a26ff2c0500ff0500001e050a32ff0f47b8ff78fffcfffcff8bffb04732ff1c0a32ff1f0a1eff6c1a12ffe51a25ff9e0a2cff2c0500ff0500001e050a38ff0f0a3bff91a34fffffa338ffcb0a38ff1c0a38ff1f0a38ff761238ffff1238ffae0a31ff2c0500ff0500001e050a3fff0f0a40ff1d0a40ff650a40ff310a40ff1c0a40ff1f0a40ff2c0a3eff3f0a3eff380a37ff2c0500ff0500001e050a41ff0f4446ff127e46ff167e46ff197e46ff1c7e46ff1f7e46ff224441ff250a41ff290a39ff2c0500ff0500001e050834f20f2534ff284234ff2c4234ff2c4234ff2d4234ff2e4234ff2f2534ff270834ff29082eff2c0400ff0500001e03091eff09091eff0b091eff0d091eff0f091eff11091eff13091eff15091eff17091eff19091bfb1b0400c703000013",
    ),
    (
        "lens_green_magenta_repeat",
        "0d0a20ff110a20ff141020ff181520ff1c0a20ff1f0a20ff230a20ff260a20ff2a0a20ff190a12ff000a00ff000a00ff0d0a27ff112827ff92d49aff80f188ff1c6927ff1f0a27ff560a20ff880a1aff420e24ff191415ff001400ff000e00ff0d0a2eff348a4dfffefffefffafffbff22e034ff1f0a2eff940a1dffff0a0dff5f1026ff191a19ff001a00ff001000ff0d0a35ff115435ff74ff89ff67ff7bff1cb235ff1f0a35ff470a2fff6b0a29ff3b1032ff191a1dff001a00ff001000ff0d0a3dff110d3dff14413dff185e3dff1c143dff1f0a3dff230a3dff260a3dff2a0b3dff190b21ff000b00ff000b00ff0d0a43ff190a46ff290a49ff2a0a49ff2b0a49ff2c0a49ff2c0a49ff260a43ff2a0a43ff180a25ff000a00ff000a00ff090a34ff0b3534ff0e3c34ff103c34ff133c34ff153c34ff183c34ff1a3c34ff1d3c34ff111b1cff000a00ff000a00ff0d0a50ff11af50ff14c850ff18c850ff1cc850ff1fc850ff23c850ff26c850ff2ac850ff194a2cff000a00ff000a00ff",
    ),
    (
        "half_mix",
        "0e0a14ff100a15ff130a16ff200a18ff2a0a18ff1c0a18ff1f0a18ff220a18ff240a15ff2e0a10ff300508bf370000800d0a26ff100a32ff66a385ffcaa369ff8a0a26ff4b0a25ff1f0a23ff58121eff631218ff930a14ff8b050abf7a0000800d0a2dff2e4795ff99fffdfffcff9effaa4747ff6e0a26ff1f0a1dff8f1a17ffa01a16ff950a17ff8b050bbf720000800c0a34ff100a63ff5ca3b2ff8ea375ff6c0a34ff360a2fff1f0a2aff581227ff631224ff550a1aff49050dbf350000800c0a3bff100a3bff130a3bff160a3bff180a3bff1c0a3bff1f0a3bff220a3bff250a33ff270a1dff1f050fbf140000800d0a42ff144446ff1d7e47ff217e47ff247e47ff267e46ff287e44ff274443ff270a37ff280a20ff1e0510bf140000800c0835de102535df1b4235de1f4235da1f4234d6204234d4214234d4222534d624082bda25081bde1c040daf140000800b092bef0c092def0e0931ef100934ef120936ef140936ef170936ef190936ef1a092de71c0922e31504119a0d000055",
    ),
];

#[test]
fn each_colour_has_its_own_amount() {
    let img = line(31, 3, 15);
    let out = run(&img, 1.0, &[("fringe", &[0.0]), ("offsetDistance", &[4.0]), ("redExtra", &[100.0]), ("greenExtra", &[50.0]), ("blueExtra", &[100.0])]);
    let px = |x: usize| out.data[31 + x];
    assert_eq!(px(23)[0], 1.0, "red moves twice as far");
    assert_eq!(px(17)[1], 1.0, "green moves half");
    assert_eq!(px(15)[2], 1.0, "blue is cancelled");
}

#[test]
fn shift_direction_turns_and_scales() {
    let img = line(31, 3, 15);
    let set: &[(&str, &[f64])] = &[("fringe", &[0.0]), ("offsetDistance", &[4.0])];
    let half = run(&img, 1.0, &[set, &[("shiftRotate", &[180.0][..])]].concat());
    assert_eq!(half.data[31 + 11][0], 1.0, "red goes left");
    let wide = run(&img, 1.0, &[set, &[("amountX", &[200.0][..])]].concat());
    assert_eq!(wide.data[31 + 23][0], 1.0);
    let flat = run(&img, 1.0, &[set, &[("offsetAngle", &[0.0][..]), ("amountY", &[0.0])]].concat());
    assert_eq!(flat.data[31 + 15], [1.0; 4]);
}

#[test]
fn tile_and_reflect_edges_bring_the_picture_back() {
    let img = line(21, 3, 0);
    let set: &[(&str, &[f64])] = &[("fringe", &[0.0]), ("offsetDistance", &[3.0]), ("offsetAngle", &[270.0])];
    let at = |edges: f64, x: usize| run(&img, 1.0, &[set, &[("edges", &[edges][..])]].concat()).data[21 + x][0];
    assert_eq!(at(0.0, 18), 0.0);
    assert_eq!(at(2.0, 18), 1.0, "tiled: red leaves on the left, returns on the right");
    let mirrored = run(&img, 1.0, &[set, &[("edges", &[3.0][..])]].concat());
    assert_eq!(mirrored.data[21 + 2][2], 1.0, "blue bounces off the left edge");
}

#[test]
fn brightness_warp_moves_colours_at_edges_only() {
    let mut img = Image { width: 60, height: 20, data: vec![[0.0, 0.0, 0.0, 1.0]; 1200] };
    for y in 0..20 {
        for x in 30..60 {
            img.data[y * 60 + x] = [1.0; 4];
        }
    }
    let out = run(&img, 1.0, &[("fringe", &[0.0]), ("lumaWarp", &[8.0]), ("warpSmooth", &[3.0])]);
    assert!((out.data[600 + 30][0] - out.data[600 + 30][2]).abs() > 0.5, "split at the edge");
    assert_eq!(out.data[600 + 5], img.data[600 + 5]);
    assert_eq!(out.data[600 + 55], img.data[600 + 55]);
}

#[test]
fn spectrum_steps_smear_a_rainbow() {
    let img = line(41, 3, 20);
    let out = run(&img, 1.0, &[("fringe", &[0.0]), ("offsetDistance", &[8.0]), ("steps", &[17.0])]);
    let px = |x: usize| out.data[41 + x];
    assert!(px(26)[0] > 0.0 && px(26)[2] == 0.0, "red side");
    assert!(px(14)[2] > 0.0 && px(14)[0] == 0.0, "blue side");
    assert!(px(20)[1] > px(20)[0] && px(24)[0] > px(24)[1], "green in the middle");
    // No light is lost.
    for c in 0..3 {
        let sum: f32 = (0..41).map(|x| px(x)[c]).sum();
        assert!((sum - 1.0).abs() < 1e-4, "{sum}");
    }
}

#[test]
fn every_new_control_survives_hostile_values() {
    let card = test_card(true);
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            run(&card, 1.0, &[(d.id, &[v, v, v, v][..n])]);
        }
    }
    run(&Image { width: 1, height: 1, data: vec![[0.0; 4]] }, 1.0, &[("lumaWarp", &[5.0]), ("edges", &[3.0])]);
}

/// Past 16 spectrum steps the nearest pixel is read: much the same picture, on any size.
#[test]
fn many_spectrum_steps_look_like_fewer() {
    for edges in 0..4 {
        for (w, h) in [(1, 1), (3, 2), (64, 40)] {
            let pixels: Vec<[f32; 4]> = (0..w * h).map(|i| [(i % w) as f32 / w as f32, 0.5, (i / w) as f32 / h as f32, 1.0]).collect();
            let go = |steps: f64| {
                let flat = majestic_core::params::with(PARAMS, [w as f64, h as f64], &[("fringe", &[6.0]), ("edges", &[edges as f64]), ("steps", &[steps])]);
                let mut out = pixels.clone();
                render(&mut Frame { width: w, height: h, pixels: &mut out, scale: 1.0 }, &Params::new(PARAMS, &flat), 0.0).unwrap();
                out
            };
            let (a, b) = (go(16.0), go(32.0));
            if w > 3 {
                let mean: f32 = a.iter().zip(&b).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / a.len() as f32;
                assert!(mean < 0.02, "edges {edges}: {mean}");
            }
        }
    }
}

#[test]
fn spectrum_colors_recolor_the_smear() {
    let (w, h) = (64, 8);
    let pixels: Vec<[f32; 4]> = (0..w * h).map(|i| if (30..34).contains(&(i % w)) { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    let go = |b: [f64; 4]| {
        let set: &[(&str, &[f64])] = &[("offsetDistance", &[12.0]), ("fringe", &[0.0]), ("steps", &[9.0]), ("spectrumB", &b)];
        let flat = majestic_core::params::with(PARAMS, [w as f64, h as f64], set);
        let mut out = pixels.clone();
        render(&mut Frame { width: w, height: h, pixels: &mut out, scale: 1.0 }, &Params::new(PARAMS, &flat), 0.0).unwrap();
        out
    };
    let (green, yellow) = (go([0.0, 1.0, 0.0, 1.0]), go([1.0, 1.0, 0.0, 1.0]));
    assert_ne!(green, yellow);
    // White stays white in total: each channel's shares still add to one.
    let sum = |o: &[[f32; 4]], c: usize| o[..w].iter().map(|p| p[c]).sum::<f32>();
    assert!((sum(&yellow, 0) - 4.0).abs() < 0.2, "{}", sum(&yellow, 0));
}
