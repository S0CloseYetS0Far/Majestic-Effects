use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{H, W, check_golden, max_diff, summary, test_card};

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

/// A black frame with a white dot of radius `r` at (`x`, `y`).
fn dot(w: usize, h: usize, x: f64, y: f64, r: f64) -> Image {
    let mut img = Image::new(w, h);
    for py in 0..h {
        for px in 0..w {
            let d = ((px as f64 + 0.5 - x).powi(2) + (py as f64 + 0.5 - y).powi(2)).sqrt();
            img.data[py * w + px] = if d < r {
                [1.0; 4]
            } else {
                [0.0, 0.0, 0.0, 1.0]
            };
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LightRays");
    assert_eq!(v["category"], "Majestic VFX");
    // A point, two colours and one-value parameters.
    assert_eq!(flat_len(PARAMS), PARAMS.len() + 1 + 3 * 3);
}

#[test]
fn passes_cover_the_ray_with_about_one_sample_per_pixel() {
    assert_eq!(passes_for(0.0), 1);
    assert_eq!(passes_for(4.0), 1);
    assert_eq!(passes_for(5.0), 2);
    assert_eq!(passes_for(1000.0), 5);
    assert_eq!(passes_for(1e9), MAX_PASSES);
}

#[test]
fn decay_sets_the_weight_at_the_far_end() {
    let g = decay_gamma(0.5, 0.5);
    assert!((0.5f64.powf(g) - (1.0 - 0.495)).abs() < 1e-12);
    assert_eq!(decay_gamma(0.5, 0.0), 0.0, "no decay: even weights");
    assert_eq!(decay_gamma(0.0, 1.0), 0.0, "no length: nothing to weigh");
}

/// The passes multiply: three passes of a gather at ratio q, q⁴, q¹⁶ read the source at all
/// 64 factors q⁰ … q⁶³, so a single bright pixel ends up as a streak with no gaps.
#[test]
fn rays_are_continuous_streaks_pointing_away_from_the_source() {
    let (w, h) = (200, 41);
    let img = dot(w, h, 60.5, 20.5, 3.0);
    // Source far to the left, on the dot's row: rays run to the right.
    let out = run(
        &img,
        1.0,
        &[
            ("source", &[10.0, 20.5]),
            ("length", &[60.0]),
            ("decay", &[0.0]),
            ("output", &[1.0]),
            ("threshold", &[50.0]),
        ],
    );
    let row = |x: usize| out.data[20 * w + x][0];
    // Behind the dot (towards the source) nothing; after it a streak with no gap.
    assert!(row(40) < 1e-4, "no rays towards the source: {}", row(40));
    for x in 64..110 {
        assert!(row(x) > 0.01, "gap in the ray at {x}: {}", row(x));
    }
    // Off the ray's line it stays dark.
    assert!(out.data[2 * w + 100][0] < 1e-4);
}

#[test]
fn longer_rays_reach_further_and_decay_shortens_them() {
    let (w, h) = (240, 21);
    let img = dot(w, h, 40.5, 10.5, 3.0);
    let base: &[(&str, &[f64])] = &[
        ("source", &[5.0, 10.5]),
        ("output", &[1.0]),
        ("threshold", &[50.0]),
    ];
    let with_set = |extra: &[(&str, &[f64])]| {
        let mut s = base.to_vec();
        s.extend_from_slice(extra);
        run(&img, 1.0, &s)
    };
    let short = with_set(&[("length", &[30.0]), ("decay", &[0.0])]);
    let long = with_set(&[("length", &[80.0]), ("decay", &[0.0])]);
    let far = 10 * w + 120;
    assert!(
        short.data[far][0] < 1e-4 && long.data[far][0] > 1e-3,
        "{} {}",
        short.data[far][0],
        long.data[far][0]
    );
    let decayed = with_set(&[("length", &[80.0]), ("decay", &[100.0])]);
    assert!(decayed.data[far][0] < long.data[far][0] * 0.5);
}

#[test]
fn zero_intensity_or_length_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[("intensity", &[0.0])]), card);
    assert_eq!(run(&card, 1.0, &[("length", &[0.0])]), card);
}

#[test]
fn shape_mode_radiates_the_alpha_in_the_ray_colour() {
    let mut img = Image::new(60, 20);
    for y in 8..12 {
        for x in 20..24 {
            img.data[y * 60 + x] = [0.0, 0.0, 0.3, 1.0]; // a dark blue shape: no bright areas
        }
    }
    let bright = run(&img, 1.0, &[("source", &[2.0, 10.0]), ("output", &[1.0])]);
    assert!(
        bright.data[10 * 60 + 35][0] < 1e-4,
        "dark shapes cast no bright-area rays"
    );
    let shape = run(
        &img,
        1.0,
        &[
            ("source", &[2.0, 10.0]),
            ("output", &[1.0]),
            ("from", &[1.0]),
            ("color", &[1.0, 0.0, 0.0, 1.0]),
        ],
    );
    let p = shape.data[10 * 60 + 35];
    assert!(
        p[0] > 0.01 && p[1] == 0.0 && p[2] == 0.0,
        "red rays from the shape: {p:?}"
    );
}

#[test]
fn composite_keeps_alpha_valid_and_hdr_with_add() {
    let card = test_card(true);
    let out = run(&card, 1.0, &[("source", &[12.0, 10.0])]);
    assert!(
        out.data
            .iter()
            .all(|p| (0.0..=1.0).contains(&p[3]) && p.iter().all(|v| v.is_finite()))
    );
    assert!(
        out.data[10 * W + 12][0] >= card.data[10 * W + 12][0],
        "Add never darkens"
    );
}

#[test]
fn half_resolution_matches_full_resolution() {
    let full = dot(128, 64, 40.0, 32.0, 6.0);
    let half = dot(64, 32, 20.0, 16.0, 3.0);
    // Shimmer off: its fine beams are sampled per pixel, so they differ between resolutions.
    let set_full: &[(&str, &[f64])] = &[
        ("shimmer", &[0.0]),
        ("intensity", &[2.0]),
        ("source", &[8.0, 32.0]),
        ("output", &[1.0]),
        ("length", &[60.0]),
    ];
    let set_half: &[(&str, &[f64])] = &[
        ("shimmer", &[0.0]),
        ("intensity", &[2.0]),
        ("source", &[4.0, 16.0]),
        ("output", &[1.0]),
        ("length", &[60.0]),
    ];
    let a = run(&full, 1.0, set_full);
    let b = run(&half, 0.5, set_half);
    // Along the ray, the half-resolution streak matches the full one sampled at double steps.
    for x in (26..60).step_by(4) {
        let fa = (a.data[32 * 128 + 2 * x][0] + a.data[32 * 128 + 2 * x + 1][0]) / 2.0;
        let fb = b.data[16 * 64 + x][0];
        assert!(
            (fa - fb).abs() < 0.08 * fa.max(0.2),
            "x {x}: full {fa} half {fb}"
        );
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("source", &[f64::NAN, 3.0][..])][..],
        &[("source", &[1e300, -1e300]), ("length", &[99.0])],
        &[
            ("decay", &[f64::INFINITY]),
            ("threshold", &[-5.0]),
            ("intensity", &[1e30]),
        ],
    ] {
        let out = run(&card, 1.0, set);
        assert!(out.data.iter().all(|p| (0.0..=1.0).contains(&p[3])));
    }
    let mut tiny = vec![[1.0f32; 4]];
    let flat = majestic_core::params::defaults(PARAMS, [1.0, 1.0]);
    let mut frame = Frame {
        width: 1,
        height: 1,
        pixels: &mut tiny,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    let a = run(&card, 1.0, &[]);
    assert_eq!(max_diff(&a, &run(&card, 1.0, &[])), 0.0);
    assert_ne!(a, card);
    let _ = H;
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let sdr = test_card(false);
    let hdr = test_card(true);
    let got = vec![
        ("defaults", summary(&run(&sdr, 1.0, &[]), 1.0)),
        (
            "corner_source_long",
            summary(
                &run(
                    &sdr,
                    1.0,
                    &[
                        ("source", &[2.0, 2.0]),
                        ("length", &[85.0]),
                        ("decay", &[10.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "shape_rays_only_screen",
            summary(
                &run(
                    &sdr,
                    1.0,
                    &[
                        ("from", &[1.0]),
                        ("output", &[1.0]),
                        ("blend", &[1.0]),
                        ("intensity", &[0.4]),
                        ("source", &[24.0, 30.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "hdr_whole_image",
            summary(
                &run(
                    &hdr,
                    1.0,
                    &[
                        ("from", &[2.0]),
                        ("intensity", &[1.0]),
                        ("source", &[12.0, 10.0]),
                    ],
                ),
                4.0,
            ),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    ("defaults", "a7a3baffd3cce3ffc8bed5ff483b51ff1c0b22ff1e0a21ff230a21ff6b1125ffba1928ffae1728ff801016af2e05022ee7e3ffffffffffffffffffffffffffff2a1a37ff1e0a27ff290b28ffff2422ffff2d27ffff2233ff9e131ab730050230bfbbdfffffffffffffffffffffffffff71647fff1e0a2eff2a0b2effff2d17ffff3b1effff233aff87101caa2203022255527cff8780aaffffffffffede8f8ff1e0e38ff1e0a34ff250b34ffe81a26ffff1e27ff701138ff31081b8907010007161243ff1b1445ff1c1243ff190c3cff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3aff17051d8000000000111b46ff237152ff2fb256ff31b457ff33b657ff34b357ff35b357ff2e614dff280d42ff2b0a41ff17052080000000001f6b54dc2fb162e437d967e438d766e53eec6dea3de069e73edb67e6348f58db24243ec9200a36c011041b60000000001f6361ed236963ef256361ee2b7667f02e7266f0306f65f0326b63ef30585dec2b3151e5260e46e01405227000000000"),
    ("corner_source_long", "0e0a21ff110a21ff150b21ff190c23ff1c0c22ff1f0b22ff220b22ff250b21ff280a21ff2b0a21ff17051180000000000e0a27ff120b28ffbfbbc5ffdcd7e1ff453552ff392643ff341d3affaa2027ffb41d24ff481330ff2c0c1a890f05040f0e0a2eff56516bffffffffffffffffffd5c8e3ff806c8fff685174ffff5043ffff4637ff8c3050ff6f2433ab511a17510e0a34ff19123cfff0ecfdffffffffffb7a6d0ffb8a5cfffa790baffff7e8cffff6a77ffa2537bff894153b86f34316f0e0a3aff130c3dff3b3161ff8376a6ffaa99c9ffb7a3d4ffbca5d5ffb79cccffaf8ebfffa97eaeff90677ebc785452780e0a41ff1b4945ff349357ff69c78aff9ffbbeffb5ffd3ffc2ffdeffc4e4e0ffc2a5dcffbf9ed4ff9d89a5c17b73737b0a0835bf14323ac2225f45c7417b62cc75ae94d89bd6b9e3aee7cbe8b6cfd2eab8aad0e9b9a2cee6a497aebb898888890c0944df111347e11a2750e32b305de5565a85ea8385b0f0a4a7cef3b1afd8f4bab3def4bdacdef3a79bb6c38f8f8f8f"),
    ("shape_rays_only_screen", "6f6f6f6f6666666661616161656565654141414155555555767676765b5b5b5b4d4d4d4d4d4d4d4d606060603d3d3d3d747474746d6d6d6d606060606868686849494949545454547676767658585858494949495e5e5e5e5b5b5b5b2f2f2f2f70707070737373736a6a6a6a636363635555555553535353747474745454545451515151636363634646464632323232616161616e6e6e6e71717171656565655d5d5d5d535353536f6f6f6f525252525d5d5d5d515151514b4b4b4b414141416d6d6d6d646464646e6e6e6e6d6d6d6d6363636353535353666666665656565657575757565656565e5e5e5e424242426363636368686868646464646464646461616161535353535656565653535353555555555f5f5f5f565656563a3a3a3a3e3e3e3e4141414146464646494949494747474743434343424242424242424248484848474747473d3d3d3d2828282846464646494949494b4b4b4b4d4d4d4d5151515157575757585858585c5c5c5c5f5f5f5f53535353434343432b2b2b2b"),
    ("hdr_whole_image", "090613400f0c18401a1620401b162040120b16400f0611401005114011051140130511401605104013040b270e02050e0c0a194024212d40817f83407f7d8140261f2b40130a18401005144034070f4041080d402d07114029060c311f04061f0f0d1d4042404a40ffffff40ffffff4048434d40170e20401106174051090c405d0a09402a06114022050b2e180304180b091c40221f2f407f7e8440817f854027213240130a1e4011061a4036081440420913402c07164026050f301c03061c08061c400f0b22401c172c401d182c40130b21400f061d4010051d4012051d4014051c4018061d401704152911030b11080520400c172240122c2540122b2340112820401127204012282040131720401306204014051f400e04152608020b0b080620350b171e340f2921360e251e350e241d350f231d3410261e35101c1d35100c1d3412061e340e04172207020c0c0809233a0a13223a0c19243b0c14203a0e16223a0e131f3a0f14203a1116223a1113203a120d203a0d06172408030d0d"),
];

#[test]
fn edges_cast_rays_from_outlines_only() {
    // A big flat white square: Edges casts from its outline, so the middle stays unlit when
    // nothing else is there (Rays Only).
    let (w, h) = (120usize, 120usize);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for y in 30..90 {
        for x in 30..90 {
            img.data[y * w + x] = [1.0; 4];
        }
    }
    let e = edge_source(&img.data, w, h, 0.1, 1, 1.0);
    assert!(e[60 * w + 30][0] > 0.5 && e[60 * w + 60][0] == 0.0);
}

/// A bright disc in the middle of a dark frame, rays of it only.
fn from_disc(set: &[(&str, &[f64])]) -> Vec<[f32; 4]> {
    let (w, h) = (128usize, 128usize);
    let mut px: Vec<[f32; 4]> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 - 63.5, (i / w) as f32 - 63.5);
            let v = if x * x + y * y < 400.0 { 1.0 } else { 0.0 };
            [v, v, v, 1.0]
        })
        .collect();
    let mut all: Vec<(&str, &[f64])> = vec![("output", &[1.0]), ("length", &[70.0]), ("color", &[1.0, 1.0, 1.0, 1.0])];
    all.extend_from_slice(set);
    let flat = with(PARAMS, [w as f64, h as f64], &all);
    render(&mut Frame { width: w, height: h, pixels: &mut px, scale: 1.0 }, &Params::new(PARAMS, &flat), 0.0).unwrap();
    px
}

/// The least and most light on a circle of 40 px, and its mean per colour.
fn ring_of(px: &[[f32; 4]]) -> (f32, f32, [f32; 3]) {
    let (mut lo, mut hi, mut mean) = (f32::MAX, 0.0f32, [0.0f32; 3]);
    for i in 0..360 {
        let t = (i as f32).to_radians();
        let q = px[(63.5 + 40.0 * t.sin()) as usize * 128 + (63.5 + 40.0 * t.cos()) as usize];
        lo = lo.min(q[1]);
        hi = hi.max(q[1]);
        (0..3).for_each(|c| mean[c] += q[c] / 360.0);
    }
    (lo, hi, mean)
}

#[test]
fn shimmer_breaks_the_light_into_beams() {
    let (lo, hi, _) = ring_of(&from_disc(&[("shimmer", &[0.0])]));
    assert!(lo > 0.0 && lo > hi * 0.6, "even without shimmer: {lo} {hi}");
    let (lo, hi, _) = ring_of(&from_disc(&[("shimmer", &[150.0])]));
    assert!(lo < hi * 0.4, "beams with it: {lo} {hi}");
}

#[test]
fn colours_have_their_own_length_and_rays_can_be_dark_or_reversed() {
    let (_, _, m) = ring_of(&from_disc(&[("shimmer", &[0.0]), ("lengthRed", &[30.0])]));
    assert!(m[0] < m[1] * 0.7 && (m[1] - m[2]).abs() < 1e-3, "{m:?}");
    // A light away from the point throws reversed rays towards it only.
    let at = |rev: f64, x: usize| from_disc(&[("shimmer", &[0.0]), ("source", &[0.0, 64.0]), ("reverse", &[rev])])[64 * 128 + x][1];
    assert!(at(100.0, 34) > at(0.0, 34) + 0.02, "{} {}", at(100.0, 34), at(0.0, 34));
    // Dark rays only take light away.
    let px = from_disc(&[("output", &[0.0]), ("mode", &[1.0]), ("threshold", &[10.0]), ("source", &[0.0, 64.0])]);
    assert!(px.iter().all(|q| q[0] <= 1.0 && q[3] == 1.0) && px[64 * 128 + 50][0] < 0.95);
}

#[test]
fn a_colour_can_reach_further_and_edges_cast_dark_rays_from_outlines() {
    let at = |red: f64| {
        let px = from_disc(&[("shimmer", &[0.0]), ("lengthRed", &[red]), ("length", &[40.0])]);
        px[64 * 128 + 110]
    };
    assert!(at(200.0)[0] > at(100.0)[0] + 0.005, "{:?} {:?}", at(200.0), at(100.0));
    // Flat picture: no outlines, so dark rays from Edges change nothing.
    let flat = Image { width: 64, height: 64, data: vec![[0.6, 0.6, 0.6, 1.0]; 4096] };
    let out = run(&flat, 1.0, &[("from", &[3.0]), ("mode", &[1.0]), ("threshold", &[10.0])]);
    let centre = out.data[32 * 64 + 32];
    assert!((centre[0] - 0.6).abs() < 0.02, "{centre:?}");
}

#[test]
fn twist_shadow_colour_thickness_and_source_view() {
    let img = dot(120, 120, 60.0, 30.0, 5.0);
    let base: &[(&str, &[f64])] = &[("output", &[1.0]), ("shimmer", &[0.0]), ("length", &[60.0])];
    let straight = run(&img, 1.0, base);
    let twisted = run(&img, 1.0, &[base, &[("twist", &[90.0])]].concat());
    // Straight up from the dot when straight; off to one side when twisted.
    let col = |i: &Image| (0..15).map(|y| i.data[y * 120 + 60][0]).sum::<f32>();
    assert!(col(&straight) > 2.0 * col(&twisted), "{} {}", col(&straight), col(&twisted));
    // The source view shows the dot alone.
    let v = run(&img, 1.0, &[("output", &[2.0])]);
    assert!(v.data[30 * 120 + 60][0] > 0.4 && v.data[10 * 120 + 60][0] == 0.0);
    let grey = Image { width: 120, height: 120, data: img.data.iter().map(|p| if p[0] > 0.5 { [0.0, 0.0, 0.0, 1.0] } else { [0.8, 0.8, 0.8, 1.0] }).collect() };
    let red = run(&grey, 1.0, &[("mode", &[1.0]), ("shadowColor", &[1.0, 0.0, 0.0, 1.0]), ("shimmer", &[0.0])]);
    let q = red.data[15 * 120 + 60];
    assert!(q[0] > q[1], "{q:?}");
    for set in [&[("edgeThick", &[20.0][..])][..], &[("blurRays", &[20.0]), ("blurY", &[0.0])], &[("shimmerShift", &[40.0])]] {
        let from: &[(&str, &[f64])] = &[("from", &[3.0])];
        assert!(run(&img, 1.0, &[from, set].concat()) != run(&img, 1.0, from), "{set:?}");
    }
    run(&Image::new(1, 1), 1.0, &[("twist", &[1e300]), ("edgeThick", &[f64::NAN]), ("from", &[3.0])]);
}
