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
    // A point (2), a colour (4) and 7 one-value parameters.
    assert_eq!(flat_len(PARAMS), 13);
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
    let set_full: &[(&str, &[f64])] = &[
        ("source", &[8.0, 32.0]),
        ("output", &[1.0]),
        ("length", &[60.0]),
    ];
    let set_half: &[(&str, &[f64])] = &[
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
    (
        "defaults",
        "756361ff90776fff7e6562ff332232ff1b0b21ff1e0a21ff220a21ff540e22ff951424ff9c1424ff680c13a220030120937c7affccab9bfffffffffffffff2ff24122dff1e0a27ff260b28ffff1d1dffff2420ffd6192dff730d17a5200301208e797dfffff0dcffffffffffffffffff68596fff1e0a2eff280b2effff2611ffff2d14ffd11933ff690c19a11c02011c443956ff6a576bfffffcf4ffdbcfd3ff1e0d36ff1e0a34ff240a34ffcb1723ffe51924ff5f0f36ff2c071b8806010006140f3eff18103fff1a0f3eff190b3bff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3aff17051d8000000000101443ff20604aff2ca04eff2ea04eff2fa04eff31a04eff32a04eff2e5b48ff280c41ff2b0a41ff17052080000000001a4744d2277e4ad62ea14dd730a14dd731a14dd733a14dd735a14dd7307348d4231d3ac6200935c011041b60000000001a4251e81d4452e9204452e9234452e9264452e9294452e92b4452e92e4151e82a264be3260d45e01405227000000000",
    ),
    (
        "corner_source_long",
        "0e0a21ff110a21ff150a21ff190b22ff1b0b21ff1e0b21ff210a21ff240a21ff280a21ff2b0a21ff17051180000000000e0a27ff120b28ffb7b1b8ffc9c0c2ff362238ff2f1932ff2c142eff9f191effa5181dff3a0f2aff22081685080201080e0a2eff544e67ffffffffffffffffffa89096ff5f4256ff50324bffff3822ffff321dff611e3bff471521972c0d092c0e0a34ff170f38ffdcd1d5fffff4eeff866676ff826072ff775469ffe04f4dffe34545ff793552ff5e2732a2421c13420e0a3aff130c3bff31234cff644c6aff7f6179ff88657cff88627aff835c75ff7f546fff7f4b69ff693d45a8513022510e0a41ff1a4644ff308c4eff57ac65ff7bca7aff8bd683ff94dd88ff92a185ff8c617fff895b7bff6d4e55aa52412f520a0835bf122a37c11f533dc437674bc85c8561cf74996fd583a477d8898b7ada876777da855f73d96f55559a574a36570c0944df100d45e0171949e1262450e3463d62e6655674e97a657feb866c84ec8c6f87ec8e6986ec775c60a65c50395c",
    ),
    (
        "shape_rays_only_screen",
        "66583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f665e513a5e4239294266583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f665e513a5e4239294266583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f665e513a5e4239294266583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f6666583f665e513a5e4239294266573f6666573f6666573f6666573f6666573f6666573f6666573f6666573f6666573f6666573f665e513a5e413829415f523b5f5f523b5f5f523b5f5f523b5f5f523b5f5f523b5f5f523b5f5f523b5f5f523b5f5f523b5f574b36573b33253b463c2b46463c2b46463c2b46463c2b46463c2b46463c2b46463c2b46463c2b46463c2b46463c2b46403728402b251b2b584c3758584c3758584c3758584c3758584c3758584c3758584c3758584c3758584c3758584c37585146325139312339",
    ),
    (
        "hdr_whole_image",
        "08060e400f0a12401c1518401d151840130a12400f060e4010050e4011050e4014050e4017050e40140409270e02040e0c091340241d1f408173624081736240271d1f40130913401005104034070c4040080b402b060e40260509301d03031d100c1740443c3940ffffff40ffffff40473c3940170c17401105134055090940650a0840330710402a050a321f03031f0c091740241d24408173644081736440271d2440130917401005154034070f4040080e402b06124026050b301d03041d080618400f0a1b401c1421401d142140130a1b400f0618401005174011051740140517401705174014040f270e02060e08051a400c171b4011291c4012291c4011271b4012271b4013271b4012171a4013051a4014051a400f03112408020708070517320b1717330d2218340e2218340f2218340f2218341022183410191734100b1733110617320d03101d0802070807091b390a111b3a0b131b3a0c131b3a0d131b3a0e131b3a0f131b3a10121b3a11111b39120c1b390d06112107020707",
    ),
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
    let e = edge_source(&img.data, w, h, 0.1);
    assert!(e[60 * w + 30][0] > 0.5 && e[60 * w + 60][0] == 0.0);
}
