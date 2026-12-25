use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{H, W, check_golden, max_diff, summary, test_card};

/// Render the effect on `img` (scale `scale`) with the defaults overridden by `set`.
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

/// A black frame with one white square in the middle.
fn square(w: usize, h: usize, half: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let inside = x.abs_diff(w / 2) < half && y.abs_diff(h / 2) < half;
            img.data[y * w + x] = if inside {
                [1.0, 1.0, 1.0, 1.0]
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
    assert_eq!(v["name"], "M_BloomGlow");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(v["params"].as_array().unwrap().len(), PARAMS.len());
    // Own controls, per-colour widths and the shared light controls (two colours in all).
    assert_eq!((PARAMS.len(), flat_len(PARAMS)), (29, 35));
}

#[test]
fn zero_intensity_and_dark_pictures_are_left_alone() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[("intensity", &[0.0])]), card);
    // Nothing above a 100 % threshold in an 8-bit picture except pure white; a dim frame stays.
    let dim = Image {
        width: 20,
        height: 20,
        data: vec![[0.2, 0.3, 0.1, 1.0]; 400],
    };
    assert!(max_diff(&run(&dim, 1.0, &[]), &dim) < 1e-6);
}

#[test]
fn the_glow_spreads_outward_and_fades_with_distance() {
    let img = square(81, 81, 4);
    let out = run(&img, 1.0, &[("radius", &[30.0])]);
    let at = |x: usize| out.data[40 * 81 + x][0];
    // Outside the square (x = 44 is its edge) light falls off steadily.
    assert!(at(46) > 0.04, "glow next to the square: {}", at(46));
    for x in 46..75 {
        assert!(at(x) >= at(x + 1) - 1e-6, "monotonic falloff at {x}");
    }
    assert!(at(78) < at(50));
    // The square itself stays white (Screen can't pass 1).
    assert!((at(40) - 1.0).abs() < 1e-5);
}

#[test]
fn a_bigger_radius_reaches_further() {
    let img = square(121, 121, 10);
    let small = run(&img, 1.0, &[("radius", &[10.0])]);
    let big = run(&img, 1.0, &[("radius", &[60.0])]);
    // 25 pixels outside the square's right edge.
    let far = 60 * 121 + 95;
    assert!(
        small.data[far][0] < 1e-3,
        "a 10 px glow doesn't reach 25 px: {}",
        small.data[far][0]
    );
    assert!(
        big.data[far][0] > 0.003,
        "a 60 px glow does: {}",
        big.data[far][0]
    );
}

#[test]
fn glow_only_outputs_just_the_light_with_valid_alpha() {
    let card = test_card(false);
    let out = run(&card, 1.0, &[("output", &[1.0])]);
    assert!(
        out.data
            .iter()
            .all(|p| (0.0..=1.0).contains(&p[3]) && p.iter().all(|v| v.is_finite()))
    );
    // The dim ramp in the bottom right has no light of its own and is far from the disc.
    let p = out.data[(H - 2) * W + 40];
    assert!(p[0] < 0.05 && p[1] < 0.05, "{p:?}");
    // The white disc's centre is bright.
    assert!(out.data[10 * W + 12][1] > 0.2);
}

#[test]
fn hdr_highlights_survive_add_and_a_high_threshold_isolates_them() {
    let card = test_card(true);
    let add = run(&card, 1.0, &[("blend", &[1.0])]);
    assert!(
        add.data[10 * W + 12][0] > 4.0,
        "Add keeps over-range light: {}",
        add.data[10 * W + 12][0]
    );
    // At 150 % only the 4× core blooms; the plain white disc edge (1.0) and the red square don't.
    let only = run(
        &card,
        1.0,
        &[
            ("threshold", &[150.0]),
            ("softKnee", &[0.0]),
            ("output", &[1.0]),
            ("radius", &[4.0]),
        ],
    );
    assert!(only.data[10 * W + 12][0] > 0.5);
    assert!(
        only.data[10 * W + 31][0] < 1e-3,
        "the red square is below the threshold"
    );
}

/// Half resolution renders a smaller copy of the same picture: EffectCraft hands the effect a
/// half-size buffer with `scale` 0.5, and the radius must shrink with it.
#[test]
fn half_resolution_matches_full_resolution() {
    let full_in = square(96, 96, 8);
    // What EffectCraft would hand the effect at Half: the same picture averaged 2 × 2.
    let mut half_in = Image::new(48, 48);
    for y in 0..48 {
        for x in 0..48 {
            let mut acc = [0.0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = full_in.data[(2 * y + dy) * 96 + 2 * x + dx];
                for c in 0..4 {
                    acc[c] += p[c] / 4.0;
                }
            }
            half_in.data[y * 48 + x] = acc;
        }
    }
    // Threshold off and Add: the effect is then linear, so averaging before or after it must
    // agree. (With a threshold, averaging first turns edge pixels grey and some fall below the
    // threshold: a real, expected difference between resolutions, not a scaling bug.)
    let set: &[(&str, &[f64])] = &[
        ("radius", &[24.0]),
        ("threshold", &[0.0]),
        ("softKnee", &[0.0]),
        ("blend", &[1.0]),
    ];
    let full = run(&full_in, 1.0, set);
    let half = run(&half_in, 0.5, set);
    for y in (0..48).step_by(3) {
        for x in (0..48).step_by(3) {
            // Average the 2×2 full-resolution pixels that make one half-resolution pixel.
            let mut avg = 0.0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                avg += full.data[(2 * y + dy) * 96 + 2 * x + dx][0] / 4.0;
            }
            let d = (avg - half.data[y * 48 + x][0]).abs();
            // 10 %: at Half the tightest blur layer is below a pixel wide, where any discrete blur
            // only approximates a Gaussian; a scaling bug would be off by a factor, not a few percent.
            assert!(
                d < 0.1 * avg.max(1.0),
                "({x}, {y}): full {avg} half {}",
                half.data[y * 48 + x][0]
            );
        }
    }
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[]), run(&card, 1.0, &[]));
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("radius", &[f64::NAN][..])][..],
        &[("radius", &[1e300]), ("layers", &[-4.0])],
        &[("threshold", &[f64::INFINITY]), ("softKnee", &[-1.0])],
        &[
            ("haloStrength", &[f64::NEG_INFINITY]),
            ("intensity", &[1e30]),
        ],
    ] {
        let out = run(&card, 1.0, set);
        assert!(out.data.iter().all(|p| (0.0..=1.0).contains(&p[3])));
    }
    // A zero-sized frame.
    let mut empty: Vec<[f32; 4]> = vec![];
    let flat = majestic_core::params::defaults(PARAMS, [0.0, 0.0]);
    let mut frame = Frame {
        width: 0,
        height: 0,
        pixels: &mut empty,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
}

#[test]
fn layer_weights_and_sigmas() {
    assert_eq!(layer_sigmas(30.0, 4), vec![1.25, 2.5, 5.0, 10.0]);
    assert_eq!(layer_weights(4, 1.0), vec![1.0; 4]);
    assert_eq!(layer_weights(3, 0.5), vec![1.0, 0.5, 0.25]);
    assert_eq!(layer_weights(2, 0.0), vec![1.0, 0.0]);
    assert_eq!(layer_weights(2, f64::NAN), vec![1.0, 0.0]);
}

/// The pyramid shortcut gives the same glow as blurring at full resolution: same spread (σ),
/// same total light and nearly the same peak, for blurs that land on several different levels,
/// and wherever the bright spot falls on the coarse grids (a moving spot's glow must not
/// shimmer).
#[test]
fn pyramid_glow_matches_a_full_resolution_blur() {
    let n = 256;
    for sigma in [1.0, 2.5, 6.0, 15.0, 30.0] {
        let lv = levels(&[sigma], n, n);
        for offset in [0usize, 3, 5, 8, 11, 13] {
            let mut bright = Image::new(n, n);
            let at = 120 + offset;
            for y in at..at + 3 {
                for x in at..at + 3 {
                    bright.data[y * n + x] = [1.0, 0.5, 0.25, 1.0];
                }
            }
            let fast = glow(bright.clone(), 0, &[sigma], &[1.0], &lv);
            let mut slow = bright.clone();
            majestic_core::blur::gaussian(&mut slow, sigma, sigma);
            let stats = |img: &Image| {
                let t: f64 = img.data.iter().map(|p| p[0] as f64).sum();
                let m: f64 = img
                    .data
                    .iter()
                    .enumerate()
                    .map(|(i, p)| p[0] as f64 * ((i % n) as f64 + 0.5))
                    .sum::<f64>()
                    / t;
                let var: f64 = img
                    .data
                    .iter()
                    .enumerate()
                    .map(|(i, p)| p[0] as f64 * ((i % n) as f64 + 0.5 - m).powi(2))
                    .sum::<f64>()
                    / t;
                (t, var.sqrt(), m)
            };
            let ((tf, sf, mf), (ts, ss, ms)) = (stats(&fast), stats(&slow));
            let tag = format!("σ {sigma} (level {lv:?}), offset {offset}");
            assert!((tf - ts).abs() < 0.01 * ts, "{tag}: light {tf} vs {ts}");
            assert!(
                (sf - ss).abs() < 0.05 * ss + 0.05,
                "{tag}: spread {sf} vs {ss}"
            );
            assert!(
                (mf - ms).abs() < 0.05 * ss + 0.05,
                "{tag}: centre {mf} vs {ms}"
            );
            let peak = |img: &Image| img.data.iter().map(|p| p[0]).fold(0.0, f32::max);
            assert!(
                (peak(&fast) - peak(&slow)).abs() < 0.12 * peak(&slow),
                "{tag}: peak {} vs {}",
                peak(&fast),
                peak(&slow)
            );
        }
    }
    assert_eq!(level_for(1.0), 0);
    assert_eq!(level_for(f64::NAN), 0);
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let sdr = test_card(false);
    let hdr = test_card(true);
    let got = vec![
        (
            "defaults",
            summary(&run(&sdr, 1.0, &[("radius", &[16.0])]), 1.0),
        ),
        (
            "add_wide_haze",
            summary(
                &run(
                    &sdr,
                    1.0,
                    &[
                        ("radius", &[24.0]),
                        ("blend", &[1.0]),
                        ("haloStrength", &[150.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "glow_only_luma_tinted",
            summary(
                &run(
                    &sdr,
                    1.0,
                    &[
                        ("output", &[1.0]),
                        ("brightness", &[1.0]),
                        ("tint", &[1.0, 0.6, 0.2, 1.0]),
                        ("threshold", &[40.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "hdr_add",
            summary(
                &run(
                    &hdr,
                    1.0,
                    &[
                        ("threshold", &[120.0]),
                        ("blend", &[1.0]),
                        ("radius", &[12.0]),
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
    ("defaults", "191830ff2f2c42ff534f62ff564f62ff3a2d42ff2f182fff391128ff4d1126ff501024ff400d23ff1e06118202000002252440ff787788fff4f3f4fff4f3f4ff817889ff402440ff731a33ffe2362cffe2342bff75132cff25071585040100042d2d4effb8b8c3ffffffffffffffffffbfbac4ff4c2f4dff9a223dffff582effff562cff9a1934ff290818860501010525284dff797d92fff4f6f6fff5f6f6ff838394ff42304fff752342ffe33c36ffe33733ff761539ff25071b85040101041a214aff32425dff58737cff5c797eff415963ff364552ff3f384aff4f2845ff4f1840ff3f103dff1d071e820201000215234bff409770ff68e195ff6ce699ff6ae495ff68e191ff68d98bff4e9169ff331e47ff300f43ff19072180010100010f1b3cc4286f54ce41af6bd845b86edb46b96edb46b76cdb45ae68d8346e51cd22193ac3210c37c011051b60000000000e1348e1131e4be3182a4fe51c3050e61f3150e7212f4fe6232a4ee5231e4ae3241147e1260c45e01405237000000000"),
    ("add_wide_haze", "746f82ffaaa0b0ffffeef9ffffeffaffcea2b1ffac6274ffbd3e4effe12d3bffdb2332ffa3192aff560d169a290504298e8ca1ffffffffffffffffffffffffffffffffffd48292ffff525fffff5c45ffff503affff2436ff650f1a9e2c06042ca5a9bdfffffffffffffffffffffffffffffffffff5a6b0ffff6b72ffff8c4bffff7b3effff3041ff71121fa23007053092a1b4ffffffffffffffffffffffffffffffffffdcb1aeffff7a79ffff7957ffff6148ffff2d46ff6513229e2c08052c698c99ffa0d7cbfff6ffffffffffffffcdffe0ffaee1abffbaad86ffd3786affc54756ff902849ff4a132595200705204a7f85ff84ffbdffc4fffdffd2ffffffcdfffdffc6ffe9ffbeffceff97ff93ff6c4f5cff5a264dff3411278c140604142e6261d452f787e679ffb1f984ffbcfd86ffbafd85ffb2fc7dffa0f75ee675e340464cce36203fc51f0e2067090503091f4860e82a676aed378f78f43fa57ff743aa7ff743a27bf6408871f23a6063ec333755e5301e4de2190e277404040304"),
    ("glow_only_luma_tinted", "261506262a17062a2e1a072e2f1b072f2a18062a21140521140d03140b08020b06050106040301040202010202020002281706282c19062c311d0731321d07322d1b072d23160523160f04160c09020c070601070404010403030103020200022b1a062b2f1d072f342108343522083531200831261a0626191304190e0c030e080802080505010503030103020301032a1b062a2d1e072d332208333524083530220830261d0626191504190f0e030f090a020a06060106040401040303010324190624271c06272c21072c2e23072e2a22072a221d0622171604170f100310090b020b0607010704040104030301031b15041b1d18051d221c0622231e0623211e06211b1b051c131504150d0f020f080b020b050701070304010402030103110f031112120313151504161718041816180418131603160e1203120a0e020e070a010a0506010603040104020300030b0c020c0c0e020e0e11031110140314101503150e1303130b100210090d020d06090109040601060304010402020002"),
    ("hdr_add", "04040b4009080f400e0d15400f0d15400b080f4008040b4008030940090309400a0308400b030840060104200000000006060f4015151e407e7e81407f7e814018151e400a060e4009030b4028050740290507400b030a4006010520000000000707114030313940ffffff40ffffff40323139400b07114009030d4047070440470704400c030c40060106200000000006061240151521407e7e83407f7e8340181521400a06114009030e4028050940290509400b030d40060107200000000004041140080815400e0c1a400e0d1a400b0815400804114008030f4009030f400a030f400b030f40060107200000000004031140071313400a2314400a2314400a2214400b2213400b2112400a1211400a0310400b031040060108200000000003020e30040a0e3006120f3006120f3007120f3007120e3008120e30070a0e3007020d3008020d300401071800000000030211380402113804021138050211380602113807021138070211380802113809021138090211380501091c00000000"),
];

#[test]
fn colour_widths_spread_the_glow_differently() {
    let (w, h) = (120usize, 120usize);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for y in 56..64 {
        for x in 56..64 {
            img.data[y * w + x] = [1.0; 4];
        }
    }
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [w as f64, h as f64], set);
        let mut o = img.clone();
        let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o.data[60 * w + 85]
    };
    let wide_blue = go(&[("radius", &[80.0]), ("widthRed", &[50.0]), ("widthBlue", &[200.0])]);
    assert!(wide_blue[2] > wide_blue[0] * 1.5 + 0.002, "{wide_blue:?}");
}

#[test]
fn reflected_edges_keep_the_glow_up_at_the_border() {
    let img = Image { width: 120, height: 80, data: vec![[1.0; 4]; 120 * 80] };
    let only: &[(&str, &[f64])] = &[("output", &[1.0]), ("radius", &[60.0])];
    let open = run(&img, 1.0, only);
    let reflect = run(&img, 1.0, &[only, &[("edgeMode", &[1.0])]].concat());
    let (mid, corner) = (40 * 120 + 60, 0);
    assert!(open.data[corner][0] < open.data[mid][0] * 0.8);
    assert!((reflect.data[corner][0] - reflect.data[mid][0]).abs() < 0.05, "{:?} {:?}", reflect.data[corner], reflect.data[mid]);
}

#[test]
fn bright_areas_view_shows_what_glows() {
    let mut img = square(64, 64, 8);
    img.data[0] = [0.1, 0.1, 0.1, 1.0];
    let v = run(&img, 1.0, &[("output", &[2.0])]);
    assert!(v.data[0][0] == 0.0 && v.data[32 * 64 + 32][0] > 0.4);
}
