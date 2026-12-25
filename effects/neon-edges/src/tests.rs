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
    ("defaults", "101636ff172b52ff245c91ff275c91ff212b53ff201635ff22112dff261430ff29132eff2b0f28ff170613800000010112224dff30a3effff3fffffff4ffffff3aa3f0ff22224dff26234bff9d4b63ff9f4960ff2f1e42ff1708188100010101142c62ff8dffffffffffffffffffffff94ffffff242d63ff282f62ffff4446ffff4242ff312855ff17091c810001010112255fff31a9fffff4fffffff6ffffff3bacffff242c69ff272b64ff9e4f72ff9f4a6bff2f1f50ff17081f8100010101122160ff1d4996ff2d8aeaff318ef0ff2b5fb5ff2a4b99ff2c438dff2c3477ff2b1d57ff2c1045ff1707208100000101142c73ff4bffffff63ffffff65ffffff66ffffff66ffffff67ffffff58ffffff2d276aff2b0f49ff17062380000001010f245fc837deffdc4dffffeb50ffffed51ffffed52ffffec53ffffea42d9ffdb222058c6210b3cc111051c61000001010e1558e213226be6182e7ce91c3181ea1f3282ea213181ea232d7ae9242169e6241354e2260b49e01405247000000101"),
    ("on_black_picture_colour", "030509ff1b2026ff6e747bff6e747bff1a2026ff030508ff030102ff090101ff090101ff030000ff00000080000000000e1319ffffffffffffffffffffffffffffffffff101318ff260505ff710b06ff6e0b05ff230402ff01000080000000001a2027ffffffffffffffffffffffffffffffffff1c2026ff3a0807ff470804ff440704ff360503ff02000080000000000e141affffffffffffffffffffffffffffffffff10181bff250a08ff6e0e07ff6b0b06ff230402ff0100008000000000040e0cff214433ff77ac8dff77ae8eff255b3bff0e411eff0e3a17ff10250eff0a0904ff030101ff000000800000000006220eff60ff8aff79ffb0ff78ffb0ff75ffaaff73ffa6ff73ffa3ff5dff81ff061f0bff000201ff0000008000000000051b0bc446ff64df63ff8fef63ff90f063ff8ff062ff8def62ff8cef44ff61df051a09c4000201c00000006000000000010603e0031408e4051f0ce705210de705210de705200de7051e0ce7031408e4010503e0000101df0000007000000000"),
    ("alpha_wide_screen", "110b24ff150b25ff1a0b26ff1f0c27ff240c29ff2a0d2bff320e2fff3d1036ff541444ff891f64ffff53ffff69134669130b2bff170b2cffa9a4afffaca4b0ff270d31ff2d0e34ff360f39ffa11936ffb01f4cffb62886ffff61ffff9c1d669c160c34ff534967ffffffffffffffffff624b6dff340f3fff3e1145ffff2333ffff294effca2c99ffff66ffffb02075b01b0d3dff220e40ffb0a5baffb3a6bbff371049ff3f114cff491352ffae1e4dffc02566ffd52fa4ffff68ffffb8227bb8270f4aff331150ff3d1355ff451459ff4c155cff53165fff5c1764ff6c1a6dff8e2182ffde31aeffff69ffffba227dba43145eff634f6dff748676ff7b877aff80877cff85887fff8c8883ff965689ffb02897ffee35baffff69ffffb32178b3b02897e4da47adf0e561b6f2e862baf3e963bdf4ea63bff4eb64c3f5ed4fc8f6f13cd3f8fb44e7fdff57faff9a1c679aa3269af8c62dabfed22fb2ffd730b6ffd931b8ffdc31b9ffde32bcffe133bfffe535c5ffe939cfffff50faff68134768"),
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
