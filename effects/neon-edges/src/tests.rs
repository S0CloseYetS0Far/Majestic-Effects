use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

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

/// A black frame with a square of `c` covering x, y in `lo..hi`.
fn square(n: usize, lo: usize, hi: usize, c: [f32; 4]) -> Image {
    let mut img = Image {
        width: n,
        height: n,
        data: vec![[0.0, 0.0, 0.0, 1.0]; n * n],
    };
    for y in lo..hi {
        for x in lo..hi {
            img.data[y * n + x] = c;
        }
    }
    img
}

const NO_GLOW: (&str, &[f64]) = ("glow", &[0.0]);

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_NeonEdges");
    assert_eq!(v["category"], "Majestic VFX");
    // 9 one-value parameters and a colour.
    assert_eq!(flat_len(PARAMS), 13);
}

#[test]
fn a_flat_picture_has_no_edges() {
    let flat = Image {
        width: 30,
        height: 20,
        data: vec![[0.3, 0.5, 0.2, 1.0]; 600],
    };
    assert!(max_diff(&run(&flat, 1.0, &[]), &flat) < 1e-6);
}

#[test]
fn edges_light_up_in_the_neon_colour_along_the_outline() {
    let img = square(60, 20, 40, [1.0; 4]);
    let out = run(&img, 1.0, &[NO_GLOW, ("background", &[0.0])]);
    let at = |x: usize, y: usize| out.data[y * 60 + x];
    // On the left edge (x = 19 | 20), a band 2 px wide in cyan (0.15, 0.75, 1).
    let e = at(19, 30);
    assert!(e[2] > 0.9 && e[1] > 0.6 && e[0] < 0.2, "{e:?}");
    assert!(at(20, 30)[2] > 0.9);
    // Away from the edges: nothing (Background 0 blacks the picture out).
    assert!(at(30, 30)[2] < 1e-6 && at(5, 30)[2] < 1e-6);
    assert!(
        at(17, 30)[2] < 1e-6 && at(22, 30)[2] < 1e-6,
        "the band is Edge Width wide"
    );
    // A wider edge gives a wider band.
    let wide = run(
        &img,
        1.0,
        &[NO_GLOW, ("background", &[0.0]), ("width", &[6.0])],
    );
    assert!(wide.data[30 * 60 + 17][2] > 0.5 && wide.data[30 * 60 + 22][2] > 0.5);
    // At Half resolution the same 2 layer pixels are 1 buffer pixel either way.
    let small = square(30, 10, 20, [1.0; 4]);
    let half = run(&small, 0.5, &[NO_GLOW, ("background", &[0.0])]);
    assert!(half.data[15 * 30 + 9][2] > 0.4 && half.data[15 * 30 + 7][2] < 1e-6);
}

#[test]
fn the_glow_spreads_and_fades() {
    let img = square(120, 50, 70, [1.0; 4]);
    let out = run(&img, 1.0, &[("background", &[0.0]), ("radius", &[30.0])]);
    let b = |x: usize| out.data[60 * 120 + x][2];
    assert!(b(44) > 0.05, "glow beyond the line: {}", b(44));
    for x in 20..47 {
        assert!(b(x) <= b(x + 1) + 1e-6, "brighter towards the edge at {x}");
    }
    assert!(b(10) < b(40));
}

#[test]
fn threshold_ignores_gentle_steps() {
    let img = square(40, 10, 30, [0.06, 0.06, 0.06, 1.0]);
    let out = run(&img, 1.0, &[NO_GLOW]);
    assert!(
        max_diff(&out, &img) < 1e-6,
        "a 6 % step (8.5 % at the corners) is under the 10 % threshold"
    );
    let out = run(&img, 1.0, &[NO_GLOW, ("threshold", &[0.0])]);
    assert!(max_diff(&out, &img) > 0.05);
}

#[test]
fn alpha_mode_sees_only_the_shape() {
    // Opaque everywhere: a brightness step but no shape edge.
    let img = square(40, 10, 30, [1.0; 4]);
    assert!(max_diff(&run(&img, 1.0, &[NO_GLOW, ("from", &[1.0])]), &img) < 1e-6);
    // A shape on transparency has an alpha edge.
    let mut shape = Image::new(40, 40);
    for y in 10..30 {
        for x in 10..30 {
            shape.data[y * 40 + x] = [0.2, 0.2, 0.2, 1.0];
        }
    }
    let out = run(&shape, 1.0, &[NO_GLOW, ("from", &[1.0])]);
    assert!(
        out.data[20 * 40 + 9][2] > 0.5,
        "{:?}",
        out.data[20 * 40 + 9]
    );
}

#[test]
fn picture_colour_outlines_shapes_in_their_own_colour() {
    let img = square(40, 10, 30, [1.0, 0.1, 0.0, 1.0]);
    let out = run(
        &img,
        1.0,
        &[
            NO_GLOW,
            ("background", &[0.0]),
            ("colorFrom", &[1.0]),
            ("threshold", &[0.0]),
        ],
    );
    let e = out.data[20 * 40 + 9];
    assert!(
        e[0] > 0.1 && e[0] > 5.0 * e[1] && e[2] < 1e-6,
        "red outline outside the square: {e:?}"
    );
}

#[test]
fn transparent_layers_get_light_with_coverage() {
    let mut shape = Image::new(40, 40);
    for y in 10..30 {
        for x in 10..30 {
            shape.data[y * 40 + x] = [1.0; 4];
        }
    }
    let out = run(&shape, 1.0, &[]);
    for p in &out.data {
        assert!((0.0..=1.0).contains(&p[3]) && p.iter().all(|v| v.is_finite()));
    }
    assert!(
        out.data[20 * 40 + 4][3] > 0.0,
        "the glow spills onto transparent pixels"
    );
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("width", &[f64::NAN][..])][..],
        &[("radius", &[1e300]), ("glow", &[f64::INFINITY])],
        &[
            ("threshold", &[-5.0]),
            ("core", &[1e9]),
            ("color", &[f64::NAN, 1e300, -1.0, 1.0]),
        ],
        &[("width", &[1e300]), ("colorFrom", &[1.0])],
    ] {
        let out = run(&card, 1.0, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), 1.0, &[]);
    run(&Image::new(1, 1), 1.0, &[]);
    run(&Image::new(1, 9), 1.0, &[]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[]), run(&card, 1.0, &[]));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "defaults",
            summary(&run(&card, 1.0, &[("radius", &[12.0])]), 1.0),
        ),
        (
            "on_black_picture_colour",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("background", &[0.0]),
                        ("colorFrom", &[1.0]),
                        ("radius", &[8.0]),
                        ("glow", &[2.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "alpha_wide_screen",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("from", &[1.0]),
                        ("width", &[4.0]),
                        ("blend", &[1.0]),
                        ("color", &[1.0, 0.2, 0.8, 1.0]),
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
        "10132dff172848ff245a8bff275a8bff212848ff20132dff220f28ff26132cff29132cff2b0e26ff1706128000000000121f43ff30a6f7fff3fffffff4ffffff3aa6f7ff221f43ff262247ff9d4d67ff9f4b66ff2f1f43ff1707178000000000142856ff8dffffffffffffffffffffff94ffffff242957ff282e5dffff4344ffff4242ff312956ff17081b8100000000122152ff31aafffff4fffffff6ffffff3badffff24265aff27285cff9e4f73ff9f4b6eff2f1e4fff17071d8000000000121d53ff1d4588ff2d86e0ff318ae4ff2b59a4ff2a468aff2c3f81ff2c316eff2b1b51ff2c0f41ff17061e8000000000142869ff4bffffff63ffffff65ffffff66ffffff66ffffff67ffffff58ffffff2d2564ff2b0e45ff17052180000000000f2156c637e3ffdc4dffffec50ffffed51ffffed52ffffed53ffffeb42dfffdb221e53c5210a39c011041b60000000000e1250e1131f62e5182a70e81c2d74e81f2d74e8212d74e823296fe8241e61e524114fe1260a46df1405227000000000",
    ),
    (
        "on_black_picture_colour",
        "030303ff1b1b1bff6e6e6eff6e6e6eff1a1a1aff030302ff030000ff090100ff090100ff030000ff00000080000000000e0e0effffffffffffffffffffffffffffffffff100e0eff260402ff710b06ff6e0b06ff230402ff01000080000000001a1a1affffffffffffffffffffffffffffffffff1c1a1aff3a0603ff470704ff440703ff360503ff02000080000000000e0f0effffffffffffffffffffffffffffffffff10100fff250603ff6e0c06ff6b0b05ff230302ff0100008000000000040804ff213a24ff77a07cff77a17dff254e2aff0e3613ff0e3310ff10200aff0a0602ff030100ff0000008000000000061d09ff60ff90ff79ffb4ff78ffb2ff75ffafff73ffadff73ffadff5dff8bff061b09ff000100ff0000008000000000051707c346ff69de63ff95ee63ff95ee63ff94ee62ff94ee62ff93ee44ff67de051607c3000100bf0000006000000000010301e0031005e3051908e6051908e6051908e6051908e6051808e6030f05e3010301e0000000df0000007000000000",
    ),
    (
        "alpha_wide_screen",
        "110b24ff150b24ff1a0b25ff1f0c27ff240c28ff2a0d2bff320e2eff3d1035ff541446ff892070ffff56ffff69155469130b2bff170b2cffa9a4afffaca4b0ff270d31ff2d0e33ff360f38ffa11935ffb01f4effb62a99ffff65ffff9c1f7d9c160c33ff534967ffffffffffffffffff624a6cff340f3eff3e1144ffff2233ffff2a51ffca2facffff6bffffb0238db01b0d3dff220e40ffb0a5baffb3a6bbff371048ff3f114cff491351ffae1e4dffc02569ffd531b6ffff6dffffb82593b8270f4bff331151ff3d1356ff451459ff4c155cff53165fff5c1764ff6c1a6eff8e2185ffde34c0ffff6effffba2595ba431562ff634f73ff74867dff7b8780ff808783ff858886ff8c898aff965790ffb029a1ffee38d0ffff6effffb3248fb3b029a1e4da49bdf0e563c7f2e864ccf3e965cef4ea65d0f4eb66d4f5ed51d9f6f13ee6f8fb48f1fdff5cffff9a1f7b9aa327a2f8c62eb8fed231bfffd732c3ffd933c5ffdc33c7ffde34c9ffe135ccffe538d3ffe93ce0ffff53feff68155368",
    ),
];
