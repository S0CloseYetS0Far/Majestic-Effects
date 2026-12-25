use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run_at(img: &Image, scale: f64, time: f64, set: &[(&str, &[f64])]) -> Image {
    // The tests describe a glowing, sweeping reveal; the plain defaults are tested apart.
    let mut all: Vec<(&str, &[f64])> = vec![("edgeStyle", &[1.0]), ("biasAmount", &[50.0]), ("stretch", &[100.0])];
    all.extend_from_slice(set);
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &all);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), time).unwrap();
    out
}

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    run_at(img, 1.0, 0.0, set)
}

fn grey(w: usize, h: usize) -> Image {
    Image {
        width: w,
        height: h,
        data: vec![[0.5, 0.5, 0.5, 1.0]; w * h],
    }
}

fn leak(v: f64) -> &'static [f64] {
    Box::leak(Box::new([v]))
}

fn coverage(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_NoiseReveal");
    assert_eq!(v["category"], "Majestic VFX");
    // 21 one-value parameters, a point and a colour.
    assert_eq!(flat_len(PARAMS), 21 + 2 + 4);
}

#[test]
fn the_normal_cdf_table_is_right() {
    let t = cdf_table();
    assert!((cdf(&t, 0.0) - 0.5).abs() < 1e-4);
    assert!((cdf(&t, 1.0) - 0.841_344_7).abs() < 1e-4);
    assert!((cdf(&t, -1.96) - 0.025).abs() < 1e-4);
    assert!(cdf(&t, -10.0) < 1e-4 && cdf(&t, 10.0) > 0.9999);
    assert_eq!(cdf(&t, f32::NAN), cdf(&t, -CDF_RANGE));
}

#[test]
fn every_style_starts_untouched_and_ends_empty() {
    let card = test_card(false);
    for style in 0..4 {
        for bias in 0..3 {
            let set = |p: f64| {
                vec![
                    ("edgeStyle", leak(style as f64)),
                    ("bias", leak(bias as f64)),
                    ("progress", leak(p)),
                    ("size", leak(12.0)),
                ]
            };
            assert_eq!(run(&card, &set(0.0)), card);
            let tiny = run(&card, &set(1e-9));
            assert!(
                tiny.data
                    .iter()
                    .zip(&card.data)
                    .all(|(a, b)| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-3)),
                "style {style} bias {bias}"
            );
            assert!(run(&card, &set(100.0)).data.iter().all(|p| *p == [0.0; 4]));
            let almost = run(&card, &set(100.0 - 1e-6));
            assert!(
                almost.data.iter().all(|p| p.iter().all(|v| v.abs() < 1e-3)),
                "style {style} bias {bias}"
            );
        }
    }
}

#[test]
fn the_dissolve_removes_an_even_share_per_percent() {
    // Without direction, the CDF mapping makes the coverage fall roughly linearly.
    let img = grey(300, 200);
    for k in 1..10 {
        let p = k as f64 * 10.0;
        let c = coverage(&run(
            &img,
            &[
                ("progress", leak(p)),
                ("bias", &[0.0]),
                ("edgeStyle", &[0.0]),
                ("size", &[30.0]),
            ],
        ));
        assert!(
            (c - (1.0 - p as f32 / 100.0)).abs() < 0.08,
            "{p} %: {c} left"
        );
    }
}

#[test]
fn linear_direction_sweeps_across() {
    let img = grey(300, 100);
    let out = run(
        &img,
        &[
            ("progress", &[50.0]),
            ("edgeStyle", &[0.0]),
            ("biasAmount", &[80.0]),
            ("size", &[20.0]),
        ],
    );
    let side = |x0: usize| {
        (0..100)
            .flat_map(|y| (x0..x0 + 60).map(move |x| (x, y)))
            .map(|(x, y)| out.data[y * 300 + x][3])
            .sum::<f32>()
            / 6000.0
    };
    assert!(
        side(0) < 0.1 && side(240) > 0.9,
        "{} {}",
        side(0),
        side(240)
    );
}

#[test]
fn glow_and_burn_edges() {
    let img = grey(200, 200);
    let base: [(&str, &[f64]); 3] = [("progress", &[50.0]), ("bias", &[0.0]), ("size", &[40.0])];
    let mut glow_set = base.to_vec();
    glow_set.push(("edgeColor", &[0.0, 1.0, 0.0, 1.0]));
    let glow = run(&img, &glow_set);
    // Somewhere the green edge light shows over the grey; far from edges the grey is untouched.
    assert!(glow.data.iter().any(|p| p[1] > 1.0 && p[0] < 0.6));
    assert!(
        glow.data
            .iter()
            .filter(|p| p[3] == 1.0 && (p[1] - 0.5).abs() < 1e-6)
            .count()
            > 5000
    );
    let mut burn_set = base.to_vec();
    burn_set.push(("edgeStyle", &[2.0]));
    let burn = run(&img, &burn_set);
    // Charred: some fully kept pixels are much darker than the grey (blue: the ember adds little).
    assert!(burn.data.iter().any(|p| p[3] > 0.99 && p[2] < 0.35));
}

#[test]
fn edge_light_follows_the_layer_shape() {
    let mut shape = Image::new(100, 100);
    for y in 30..70 {
        for x in 30..70 {
            shape.data[y * 100 + x] = [1.0; 4];
        }
    }
    for style in 1..3 {
        let out = run(
            &shape,
            &[
                ("progress", &[50.0]),
                ("edgeStyle", leak(style as f64)),
                ("bias", &[0.0]),
                ("size", &[10.0]),
            ],
        );
        for y in 0..100 {
            for x in 0..100 {
                if !(30..70).contains(&x) || !(30..70).contains(&y) {
                    assert_eq!(out.data[y * 100 + x], [0.0; 4]);
                }
            }
        }
    }
}

#[test]
fn evolution_time_and_seed() {
    let card = test_card(false);
    let base = |extra: (&'static str, &'static [f64])| {
        vec![("progress", leak(50.0)), ("size", leak(10.0)), extra]
    };
    let a = run(&card, &base(("seed", &[1.0])));
    assert_ne!(a, run(&card, &base(("seed", &[2.0]))));
    assert_ne!(a, run(&card, &base(("evolution", &[90.0]))));
    let set = base(("speed", &[1.0]));
    assert_ne!(
        run_at(&card, 1.0, 0.0, &set),
        run_at(&card, 1.0, 0.25, &set)
    );
    assert_eq!(
        run_at(&card, 1.0, 0.0, &base(("seed", &[1.0]))),
        run_at(&card, 1.0, 0.25, &base(("seed", &[1.0])))
    );
}

#[test]
fn half_resolution_matches() {
    let set: [(&str, &[f64]); 3] = [
        ("progress", &[40.0]),
        ("size", &[40.0]),
        ("edgeStyle", &[0.0]),
    ];
    let full = run_at(&grey(200, 100), 1.0, 0.0, &set);
    let half = run_at(&grey(100, 50), 0.5, 0.0, &set);
    let mut total = 0.0f32;
    for y in 0..50 {
        for x in 0..100 {
            let f = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|(a, b)| full.data[(2 * y + b) * 200 + 2 * x + a][3])
                .sum::<f32>()
                / 4.0;
            total += (f - half.data[y * 100 + x][3]).abs();
        }
    }
    assert!(total / 5000.0 < 0.05, "{}", total / 5000.0);
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("progress", &[f64::NAN][..])][..],
        &[
            ("progress", &[50.0]),
            ("center", &[1e300, -1e300]),
            ("angle", &[f64::INFINITY]),
            ("bias", &[2.0]),
        ],
        &[
            ("progress", &[50.0]),
            ("size", &[0.0]),
            ("detail", &[f64::NAN]),
            ("evolution", &[1e300]),
            ("speed", &[1e300]),
        ],
        &[
            ("progress", &[50.0]),
            ("edgeColor", &[f64::NAN, 1e300, -1.0, 1.0]),
            ("edgeIntensity", &[1e300]),
            ("edgeStyle", &[2.0]),
        ],
    ] {
        let out = run_at(&card, 1.0, 1e9, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), &[("progress", &[50.0])]);
    run(&Image::new(1, 1), &[("progress", &[50.0])]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(
        run(&card, &[("progress", &[40.0])]),
        run(&card, &[("progress", &[40.0])])
    );
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "glow_linear",
            summary(
                &run(&card, &[("progress", &[45.0]), ("size", &[14.0])]),
                2.0,
            ),
        ),
        (
            "burn_radial",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[50.0]),
                        ("size", &[10.0]),
                        ("edgeStyle", &[2.0]),
                        ("bias", &[2.0]),
                        ("edgeWidth", &[12.0]),
                    ],
                ),
                2.0,
            ),
        ),
        (
            "plain_soft",
            summary(
                &run(
                    &card,
                    &[
                        ("progress", &[60.0]),
                        ("size", &[8.0]),
                        ("edgeStyle", &[0.0]),
                        ("bias", &[0.0]),
                        ("softness", &[20.0]),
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
        "glow_linear",
        "311b091d613516552e19071f5e331a7f81461b722813147f11051080422113622d19072c9f53207f0b030840000000000000000001010001140b031042240d263d210d374423176a351a125f68221380aa411a7fbb64227b17090c4000000000000000000000000000000000000000005b36287e4524186d00000000a2280d79b72f0f803e1b1d7f14070d40000000000f08020e41240a3201010001160c0311703d184f64351b5d41211a606117157f4a0911803a191f8031171340000000002314071b000000000d070208713d1f5c934f26680f051d80773e2a8012051d8014051d8015051d800b030f4000000000301b091f000000000000000000000000170c081b705b2a7f53592a781623228014052080150520800b031040000000000000000000000000000000000f08020f1e100d29512b1a5f433420600f121b600f041b6010041b6008020d30000000000000000000000000150c03102c1725740c0422700d0422700e042270100422701104227055292a701509133800000000",
    ),
    (
        "burn_radial",
        "160d1180080510800a051080381e10680e060d711e10072e00000000160a07351a0a107827130b54200f094000000000472815722f1a0f60341e0b2654463b611d100518120a030c0000000000000000030101081b0e0728180b0a4000000000070517804928136a3524162b22170e180b0704092413093108040108000000002412051701000001110806280000000007051678583112513d342c414a2b1134221306154827105741230b32300e0e5a4e111180110905180000000000000000211317680000000011090410150b0823060302092514071b2a17071b1b0c166f12051b802f190d380000000000000000170d1663211a0825163b21802f4c2280414b1e804832156017100820000000002a1415592f142280190b0f40000000000d0816601813134b2b210c35232e1c671925124a0e0a061a000000000d07020c1509103816071b630e060928000000000604227007042270130a0f350a042270341b1a5820110b2e0000000043240e3f210e1c60120421701d0e103a00000000",
    ),
    (
        "plain_soft",
        "06040c6205030a4e0502083d0d06118c0301041e000000001005107d040104200201021000000001000000000000000003020830000000002322253f0100020a0502072b0000000000000000000000003d07085d0a02093c0000000000000000060514731010111732323232474747472e213cd913061ea116071fa9240402241502011518061a910a020a380000000003020c3e00000000030107210f0d1434130724b01b092fe5210a34fe1f040a44000000000802092d14041770000000000000000003010824130936ed170a38f415082dc70201041108020d3a200933df0401061800000000010002070000000003020f3703020b2c1a5e31b2091812440301082000000000164e237c1c402faf000000000000000004010514000000000a0732b507041d690e22247d111c2b970303081d00000000030f05101d2435bb0501092007020c2b0e031751000000000a083abf0402123d120943dc100735ae000000000301091e000000000b03164906020b2610041c5d1304206900000000",
    ),
];

#[test]
fn every_extra_setting_changes_the_reveal() {
    let card = test_card(false);
    let base: &[(&str, &[f64])] = &[("progress", &[50.0]), ("size", &[14.0])];
    for (id, v) in [("edgeStyle", 3.0), ("stretch", 300.0), ("driftX", 2.0), ("driftY", 2.0), ("edgeShift", 8.0), ("shiftX", 1.5), ("shiftY", 1.5)] {
        let set = [base, &[(id, leak(v))]].concat();
        assert!(run(&card, &set) != run(&card, base), "{id}");
        assert_eq!(run(&card, &[&set[..], &[("progress", leak(0.0))]].concat()), card, "{id}");
        assert!(run(&card, &[&set[..], &[("progress", leak(100.0))]].concat()).data.iter().all(|p| *p == [0.0; 4]), "{id}");
    }
    let on: &[(&str, &[f64])] = &[("transition", &[1.0])];
    assert!(run(&card, &[on, &[("progress", leak(0.0))]].concat()).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(run(&card, &[on, &[("progress", leak(100.0))]].concat()), card);
    // The line border is solid Edge Color.
    let line = run(&grey(200, 200), &[base, &[("edgeStyle", &[3.0]), ("size", &[40.0]), ("edgeColor", &[0.0, 1.0, 0.0, 1.0])]].concat());
    assert!(line.data.contains(&[0.0, 1.0, 0.0, 1.0]));
}
