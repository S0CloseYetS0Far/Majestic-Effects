use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

fn run(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    // The tests measure the neon-coloured lines unless they ask otherwise.
    let base: &[(&str, &[f64])] = &[("colorFrom", &[0.0])];
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[base, set].concat());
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
    // Own controls, per-colour widths and the shared light controls (two colours in all).
    assert_eq!((PARAMS.len(), flat_len(PARAMS)), (29, 35));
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
    ("defaults", "101939ff18345aff28739dff2b739dff22345aff201938ff22132fff261732ff291631ff2b1029ff1707138100000101132952ff369ec2ffc9feffffc9feffff3f9ec2ff232952ff26294eff97546dff985269ff2f2344ff1708198100010202163667ff79ddefffffffffffffffffff7fddefff253768ff293865ffff4b53ffff484eff312f57ff170a1d8200010202142d62ff37a3cdffc9ffffffcaffffff40a8d3ff25356cff283366ff98597aff995372ff2f2451ff17091f8200010202132861ff205b99ff33ace5ff36b0eaff2e77b9ff2c5d9cff2d538eff2d4078ff2b2358ff2c1245ff1707218100010202153573ff51d1ecff69fbffff6afdffff6afaffff6af8ffff6af5ffff5acbe7ff2d2f6aff2b1049ff1706238100000101112c61cb3ca9cde554d9eef556dcf0f657dcf0f657dbeff657d7edf445a7cae423275ac9210d3cc111051d61000001010f1858e315296be81a397ced1d3d81ee203d82ee233d81ed25387aec252869e8241654e2260c49e01405247000000101"),
    ("on_black_picture_colour", "030509ff1b2026ff646a72ff646a72ff1a2026ff030508ff030102ff090101ff090101ff030000ff00000080000000000e1319ff9da2a8fffdfefffffdfeffff9da2a7ff101318ff260505ff710b06ff6e0b05ff230402ff01000080000000001a2027ffe0e2e4ffc7d0dbffc7d0dbffdfe2e4ff1c2026ff3a0807ff470804ff440704ff360503ff02000080000000000e141aff9da5a9fffdfefffffdfeffff9da6aaff10181bff250a08ff6e0e07ff6b0b06ff230402ff0100008000000000040e0cff214433ff6da083ff6da284ff255b3bff0e411eff0e3a17ff10250eff0a0904ff030101ff000000800000000006220eff60df8aff79ffb0ff78ffb0ff75ffaaff73ffa6ff73ffa3ff5ddc81ff061f0bff000201ff0000008000000000051b0bc446b564df63df8fef63e090f063e08ff062e08def62df8cef44b361df051a09c4000201c00000006000000000010603e0031408e4051f0ce705210de705210de705200de7051e0ce7031408e4010503e0000101df0000007000000000"),
    ("alpha_wide_screen", "150c25ff1a0c26ff1f0c28ff250d29ff2c0d2bff330e2dff3a0f30ff401031ff441032ff461032ffff3cdfff1b05101b170c2dff1c0c2dffaba4b0ffaea4b1ff300e33ff370f36ff3e1038ffa1182dffa3182eff4b113affff3de2ff1f05121f1a0c34ff574968ffffffffffffffffff694b6eff3f1040ff471142ffff2127ffff2128ff531244ffff3ee7ff270716271e0d3cff230e3dffb0a5b8ffb4a5b9ff3c1146ff451249ff4e134cffaa1b3dffac1b3eff59134dffff3feaff2c08192c200d43ff260e45ff2f0f47ff38104aff40114dff491250ff511353ff581455ff5b1456ff5b1454ffff40ebff2d081a2d200d49ff2e474dff3d8152ff448155ff4a8258ff51835aff57835cff594c5cff59145aff581358ffff3feaff2a07182a6d1b72d2733674d27b5077d4815179d587527cd78c527ed8915380d9933a81d9942180da92207fd9d430b6dc240615246d1c7eef721d80f0781e82f07f1e84f1841f86f28a2088f28f2189f392218af394218af3922089f3ed37cfef20061220"),
];

#[test]
fn outputs_smoothing_and_colour_widths() {
    let card = test_card(false);
    let only = |set: &[(&str, &[f64])]| run(&card, 1.0, &[&[("radius", &[12.0][..])], set].concat());
    let both = only(&[("output", &[1.0])]);
    let edges = only(&[("output", &[2.0])]);
    let sum = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    assert!(sum(&edges) < sum(&both), "no glow in Edges Only");
    // Also when a shared light control is in use.
    let turned = only(&[("output", &[2.0]), ("lightSat", &[99.0])]);
    assert!((sum(&turned) - sum(&edges)).abs() < 0.05 * sum(&edges), "{} {}", sum(&turned), sum(&edges));
    assert!(only(&[("smooth", &[8.0])]) != only(&[]));
    assert!(only(&[("widthRed", &[300.0])]) != only(&[]));
}
