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
    assert_eq!((PARAMS.len(), flat_len(PARAMS)), (28, 34));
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
    ("defaults", "15132aff231f35ff3a3448ff3d3448ff2d1f35ff28132aff300e25ff3d0e24ff400e23ff370c22ff1b061181010000011c1a36ff524e64ffd9d7dbffdad7dbff5b4f64ff321a36ff53142effc52725ffc52624ff58102aff1f06148302000002211f41ff8f8d9dffffffffffffffffff968e9eff392041ff6f1937ffff3f21ffff3e1fff721332ff22071883030000031c1c43ff53526fffdadadfffdbdbdfff5d5670ff342144ff54193cffc52b2effc6282cff581037ff1f061b8302000002151844ff252b4fff3d4962ff404c63ff313953ff2c2c49ff332544ff3e1c41ff3f123eff370d3cff1b061e8101000001121847ff30765eff4cbb74ff4fbe76ff4ebd74ff4eba72ff4eb66eff3e7259ff2e1644ff2e0d42ff18062180000000000d1339c21f5047c82f8355ce328857cf348957d0348756cf358254ce2a5046c8201238c1210a36c011041b60000000000d0f47e0111548e1161c4ae319204be31c204be31e1f4be3201c4ae3221548e1230e46e0260b45df1405227000000000"),
    ("add_wide_haze", "4b475bff6d6477ffa293a3ffaa94a3ff866577ff733f53ff7f293cff951f31ff93192bff731327ff3d0a148f180302185b5870ffbaafc0ffffffffffffffffffd5b2c2ff8b5267ffbe3549ffff3e34ffff372dffaf1a30ff460b17921a04021a686984ffffffffffffffffffffffffffffffffff9f677bfff14456ffff5e32ffff542affde2039ff4d0d1c941d04031d5d6481ffbcbfd2ffffffffffffffffffdacfd7ff906d7dffc24c5dffff4f41ffff4139ffaf1f3fff460e1f921a04031a455773ff668491ff9bc5bfffa5d2c3ff85ac9dff74897dff7c6a67ff8d4b57ff862e4bff671c43ff350d228c13040313324f69ff59e98bff82ffb2ff8bffb9ff89ffb2ff85ffa6ff82ff96ff6ad072ff513351ff471a48ff280c24870c04020c1f3d4fcb37a066d651ff7fe258ff85e75aff84e759ff7fe656ff74e044955bd4322c43c82d163bc3190a1e6406030206172e54e41f405ae7275762eb2d6467ed316767ed326264ed32535eea2f3c56e72c244ee32b1549e1170a257202020103"),
    ("glow_only_luma_tinted", "160e04162a19082a43270c4343280c432c1b082c181005180d09030d07060207050401050303010302020002010100012316072354300e54925218929353189356330f5625180725110c031109070209050501050303010302020002020200022c1c082c70411370c56e1fc5c6701fc6734413732e1f092e141004140b0a020b06060106040401040203010302020002261a072658360f58975a1997995c19995c3d105c2a21082a151404150c0d030d070802080405010503030103020200021a16051a312709314c3b0e4c4e400e4e37340b3922270728161d051d0d130313080b020b040601060303010302020002121304131d240624293609362c3c093c273a093a20350735182c062c101c041c080d020d0406010602030103020200020c0f030f131c041c1a2a062a1c3006301b310631192e062e142705270d190319070c020c040501050203000301020002080a020a0a0f020f0e1603160f1904190f1904190e1803180b140314080e020e05080108030401040202000201020002"),
    ("hdr_add", "04040b4008070e400c0b12400d0b12400a070e4008040a4008030940090308400a0308400b030840060104200000000005050d401110194069696c4069696c401310194009050d4009030b4027050740280507400b030a4006010520000000000606104029293140ffffff40ffffff402b2931400a060f4009030c4045070440450704400c030b4006010620000000000505114011101c4069696d4069696d4013101c400905104009030e4027050940280509400b030d40060107200000000004041140070613400c0a17400c0a17400a0613400804104008030f4009030f400a030f400b030f40060107200000000004031140071212400a2214400a2214400a2213400a2113400b2112400a1211400a0310400b031040060108200000000003020e30040a0e3006110e3006110f3007110e3007110e3007110e30070a0e3007020d3008020d300401071800000000030211380402113804021138050211380602113807021138070211380802113809021138090211380501091c00000000"),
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
    let wide_blue = go(&[("widthRed", &[50.0]), ("widthBlue", &[200.0])]);
    assert!(wide_blue[2] > wide_blue[0] * 1.5 + 0.002, "{wide_blue:?}");
}
