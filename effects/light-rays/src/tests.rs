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
    assert_eq!(flat_len(PARAMS), PARAMS.len() + 1 + 3 * 2);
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
        ("source", &[8.0, 32.0]),
        ("output", &[1.0]),
        ("length", &[60.0]),
    ];
    let set_half: &[(&str, &[f64])] = &[
        ("shimmer", &[0.0]),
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
    ("defaults", "746260ff937a71ff8c716bff382635ff1b0b21ff1e0a21ff220a21ff530e22ff891324ff821224ff5d0b139f1f03011f9e8681ffd6b3a1fffffffffffffffaff25132eff1e0a27ff260b28ffff1c1dffff211fffc8182cff710d16a520030120847077ffffeddaffffffffffffffffff67586eff1e0a2eff270b2effff2511ffff2d14ffcf1833ff610c199c160201163e3352ff604e65fffff2ecffd6cad0ff1d0c36ff1e0a34ff240a34ffcb1723ffe41924ff590e36ff28071b8605000005130f3eff18103fff1a0f3eff190b3bff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff2b0a3aff17051d8000000000101443ff205e49ff2b9c4dff2d9d4dff2f9e4dff309d4dff319c4dff2c5547ff280c41ff2b0a41ff1705208000000000184142d0257548d42c984bd52d974ad532a34dd7329c4cd6339a4bd52c6244cf221839c5200935c011041b6000000000193c50e71c4051e81e3c50e8244752e9264552e9294452e92b4151e82b364fe6282049e2260c45df1405227000000000"),
    ("corner_source_long", "0e0a21ff110a21ff150a21ff190b22ff1c0b22ff1e0b21ff210b21ff240a21ff280a21ff2b0a21ff17051180000000000e0a27ff120b28ffb7b1b7ffcbc1c3ff372339ff301a33ff2e152fffa21a1fffa9191eff3e102bff250916860a03020a0e0a2eff524d66ffffffffffffffffffaa9197ff5f4256ff50334bffff3923ffff331eff6c203cff5117229c360f0a360e0a34ff160f37ffd8cdd2fffff0ebff836475ff856374ff7b576bffe0504effe24445ff7a3451ff632832a54a1e144a0e0a3aff120b3bff2e204aff5f4867ff7a5c76ff84627aff88637aff865e77ff825671ff7f4d6aff673d45a8503022500e0a41ff1a4744ff2f8a4dff52a862ff77c678ff86d280ff8fd885ff90a084ff8f6381ff8d5f7eff705157ab52422f520a0835bf132c38c11e533dc3346349c757805ece71976dd47ea074d7838776d9846575d9866074d97358579c5b4e385b0c0944df100f46e0171a49e1231f4ee241385fe5605071e977637deb806881eb876a84ec8b6684ec765b5fa75f523b5f"),
    ("shape_rays_only_screen", "6f5f456f66573f6661533c6165573f654138284155493555766649765b4e385b4d42304d4d42304d60533c603d35263d746448746d5e446d60523b60685a4168493f2d495448345476654976584b3658493e2d495e513a5e5b4e385b2f291d2f70604570736347736a5b426a63553e63554934555348345374644874544834545145325163553d63463c2c46322b1f3261533c616e5f446e7162467165573e655d503a5d534733536f5f456f524733525d503a5d514632514b412f4b413829416d5d436d64563e646e5e446e6d5e446d63553d635347335366583f66564a3556574b3657564a35565e513b5e4239294263553d63685a416864563e6464563e6461543c6153483453564a355653483453554935555f523b5f564a35563a32243a3e35263e41382841463d2c46493e2d49473d2c47433a2a434239294242392942483e2d48473d2c473d35263d28221928463d2c46493e2d494b412f4b4d43304d51453251574b3657584c36585c4f395c5f513b5f53473353433929432b251b2b"),
    ("hdr_whole_image", "09060f400f0b12401a1317401b131740120a11400f050e4010050e4011050e4013050e4016050d40130308270e02030e0c091340241d2040817362407f716040261b1e40130913401005104034070c4041080b402d060e40290509311f03031f0f0c1640423a3740ffffff40ffffff40483c3940170d184011051340510908405d0a07402a060f402204092e180203180b081640221b22407f72634081736340271d244013091840110515403607104042080f402c06134026050c301c03041c080517400f0a1b401c1421401d152140130a1a400f05174010051740120517401405174018051740170410281102071108051a400c161b40122a1d4012291c4011261a4011261a4012271b4013161a4013051a40140519400e03102408020708080519330b1518330f261a350e2218340e2117340f2017341023183410191734100a1733120618320e03111e0702070708081c390a111b3a0c161d3a0c121a3a0e131c3a0e111a3a0f121a3a11131b3a11111b39120b1a390d05122108020808"),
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
