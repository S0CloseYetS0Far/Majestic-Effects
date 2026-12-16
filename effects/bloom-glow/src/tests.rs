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
    // 10 one-value parameters and one colour (4 values).
    assert_eq!(flat_len(PARAMS), 14);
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
    (
        "defaults",
        "151127ff231d32ff3a3245ff3d3245ff2d1d32ff281127ff300d23ff3d0d22ff400d22ff370c22ff1b061181010000011c1834ff524d62ffd9d8dcffdad8dcff5b4e63ff321833ff53122cffc52724ffc52724ff580f2aff1f06148302000002211d3eff8f8c9dffffffffffffffffff968d9dff391e3eff6f1735ffff4021ffff3f20ff721331ff22061783030000031c1a40ff53516dffdadadfffdbdbe0ff5d546eff341e41ff54173affc52a2dffc6282cff581036ff1f061b8302000002151641ff25294cff3d465eff40495fff31364fff2c2a46ff332342ff3e1a3fff3f113dff370d3bff1b061e8101000001121745ff30755eff4cbb77ff4fbe78ff4ebd77ff4eba74ff4eb671ff3e725bff2e1544ff2e0c41ff18062180000000000d1238c11f5047c72f8356cd328858cf348858cf348757cf358255cd2a4f46c7201137c1210a36c011041b60000000000d0e45e0111447e1161b49e3191e49e31c1f4ae31e1e49e3201b49e3221447e1230d45e0260a44df1405227000000000",
    ),
    (
        "add_wide_haze",
        "4b485eff6d667cffa297adffaa97adff86667cff733f53ff7f283bff951d2fff931829ff731225ff3d09128f180201185b5975ffbab5d0ffffffffffffffffffd5b8d0ff8b5269ffbe3448ffff3e33ffff372dffaf192fff460a16921a03011a686b89ffffffffffffffffffffffffffffffffff9f677efff14355ffff6033ffff562bffde2038ff4d0c1a941d03021d5d6585ffbcc6e1ffffffffffffffffffdad5e5ff906e7effc24c5cffff4f40ffff4138ffaf1e3dff460c1d921a03021a455874ff668695ff9bcac8ffa5d8ccff85afa1ff748a7eff7c6b66ff8d4a55ff862d49ff671a41ff350c208c13030113325069ff59f291ff82ffbdff8bffc4ff89ffbcff85ffafff82ff9eff6ad775ff51324fff471946ff280b23870c03010c1f3d4ecb37a568d751ff85e358ff8be85aff8ae959ff85e756ff7ae1449a5dd4322c41c82d1539c219091c6406020106172e53e41f4059e7275961eb2d6666ed316966ee326463ed32545deb2f3c55e72c234de32b1548e11709247202020102",
    ),
    (
        "glow_only_luma_tinted",
        "160e05162a1a082a432a0d43432a0e432c1c092c181005180d09030d07060207050401050303010302020002010100012317072354341154925a1d92935b1d935636115625190725110c031109070209050501050303010302020002020200022c1d092c70461770c57a28c5c67b28c6734a17732e20092e141004140b0a020b06060106040401040203010302020002261b0826583a125897621f9799641f995c40135c2a22092a151404150c0d030d070802080405010503030103020200021a16061a31290a314c3f104c4e43114f37360c3a22290829161f051f0d140314080b020b040601060303010302020002121404141d260726293a0a3a2c410b41273f0a3f203a083a18300630101f041f080e020e0406010602030103020200020c0f030f131e051e1a2e072e1c3407341b35073519320632142a052a0d1b041b070c020c040501050203000301020002080a020a0a1003100e1703170f1a041a0f1a041a0e1904190b150315080f020f05080108030401040202000201020002",
    ),
    (
        "hdr_add",
        "0403094008060b400c090f400d090f400a060b400803094008030840090308400a0308400b030840060104200000000005040b40110f174069686b4069686b40130f174009040b4009030a4027050640280506400b030a40060105200000000006050e4029282f40ffffff40ffffff402b282f400a050e4009030b4045070340450703400c030b40060106200000000005040f40110f1a4069686c4069686c40130f1a4009040f4009030d4027050840280508400b030d40060107200000000004030f40070612400c0915400c0915400a06124008030f4008030f4009030f400a030f400b030f40060107200000000004031040071211400a2112400a2112400a2112400a2112400b2112400a1211400a0310400b031040060108200000000003020d30040a0e3006110e3006110e3007110e3007110e3007110e30070a0e3007020d3008020d300401071800000000030211380402113804021138050211380602113807021138070211380802113809021138090211380501091c00000000",
    ),
];
