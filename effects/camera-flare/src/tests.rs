use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run_at(img: &Image, scale: f64, time: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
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

fn black(w: usize, h: usize) -> Image {
    Image {
        width: w,
        height: h,
        data: vec![[0.0, 0.0, 0.0, 1.0]; w * h],
    }
}

/// Everything off except what the test turns on.
const ALL_OFF: [(&str, &[f64]); 5] = [
    ("glow", &[0.0]),
    ("rays", &[0.0]),
    ("streak", &[0.0]),
    ("halo", &[0.0]),
    ("ghosts", &[0.0]),
];

fn only(on: &[(&'static str, &'static [f64])]) -> Vec<(&'static str, &'static [f64])> {
    let mut v: Vec<(&str, &[f64])> = ALL_OFF
        .iter()
        .filter(|(id, _)| !on.iter().any(|(o, _)| o == id))
        .copied()
        .collect();
    v.extend_from_slice(on);
    v
}

fn lum(p: [f32; 4]) -> f32 {
    p[0] + p[1] + p[2]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_CameraFlare");
    assert_eq!(v["category"], "Majestic VFX");
    // 21 one-value parameters, 2 points and 2 colours; the later ones add 21 and 2 colours;
    // the shared light controls 11 and 1.
    assert_eq!(flat_len(PARAMS), (21 + 21 + 11 + 2) + 4 + 4 * (2 + 2 + 1));
}

#[test]
fn flare_gamma_cannot_overflow() {
    let out = run(&black(64, 36), &[("brightness", &[f64::INFINITY]), ("gamma", &[0.01])]);
    assert!(out.data.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn zero_brightness_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("brightness", &[0.0])]), card);
}

#[test]
fn the_glow_peaks_at_the_light_and_falls_off() {
    let img = black(200, 100);
    let out = run(
        &img,
        &only(&[("glow", &[100.0])])
            .iter()
            .copied()
            .chain([("source", &[100.0, 50.0][..])])
            .collect::<Vec<_>>(),
    );
    let row = |x: usize| lum(out.data[50 * 200 + x]);
    for x in 100..199 {
        assert!(row(x + 1) <= row(x) + 1e-6, "falls off at {x}");
    }
    assert!(row(100) > 1.0, "a bright core: {}", row(100));
    // The table matches the formula.
    let u = (200.0f64 * 200.0 + 100.0 * 100.0).sqrt() / 1000.0;
    let want = glow_profile(30.5 / u) as f32;
    let got = out.data[50 * 200 + 130][1] / 0.86;
    assert!((got - want).abs() < 2e-3, "{got} vs {want}");
}

#[test]
fn star_rays_point_along_the_rotation() {
    let img = black(201, 201);
    let set: Vec<(&str, &[f64])> = only(&[("rays", &[4.0])])
        .into_iter()
        .chain([("source", &[100.5, 100.5][..]), ("rotation", &[0.0][..])])
        .collect();
    let out = run(&img, &set);
    let at = |x: usize, y: usize| lum(out.data[y * 201 + x]);
    // Rays at 0°, 90°, 180°, 270°: along the axes, not the diagonals.
    for (x, y) in [(140, 100), (100, 140), (60, 100), (100, 60)] {
        assert!(
            at(x, y) > 10.0 * at(128, 128),
            "ray at {x},{y}: {} vs {}",
            at(x, y),
            at(128, 128)
        );
    }
    // Five rays: count the bright spots on a circle of radius 30.
    let set: Vec<(&str, &[f64])> = only(&[("rays", &[5.0])])
        .into_iter()
        .chain([("source", &[100.5, 100.5][..]), ("size", &[400.0][..])])
        .collect();
    let out = run(&img, &set);
    let ring: Vec<f32> = (0..360)
        .map(|d| {
            let a = (d as f64).to_radians();
            let (x, y) = (
                (100.5 + 30.0 * a.cos()) as usize,
                (100.5 + 30.0 * a.sin()) as usize,
            );
            lum(out.data[y * 201 + x])
        })
        .collect();
    let peak = ring.iter().cloned().fold(0.0, f32::max);
    // Count the stretches of the circle above a fifth of the peak.
    let above: Vec<bool> = ring.iter().map(|v| *v > 0.2 * peak).collect();
    let count = (0..360)
        .filter(|i| above[*i] && !above[(i + 359) % 360])
        .count();
    assert_eq!(count, 5);
}

#[test]
fn the_anamorphic_streak_is_horizontal_and_coloured() {
    let img = black(300, 100);
    let set: Vec<(&str, &[f64])> = only(&[("streak", &[100.0])])
        .into_iter()
        .chain([("source", &[150.0, 50.0][..])])
        .collect();
    let out = run(&img, &set);
    let side = out.data[50 * 300 + 250];
    let above = out.data[10 * 300 + 150];
    assert!(lum(side) > 20.0 * lum(above), "{side:?} vs {above:?}");
    assert!(side[2] > side[0], "bluish: {side:?}");
}

#[test]
fn the_halo_is_a_ring_with_red_outside() {
    let img = black(400, 400);
    let set: Vec<(&str, &[f64])> = only(&[("halo", &[100.0])])
        .into_iter()
        .chain([
            ("source", &[200.0, 200.0][..]),
            ("color", &[1.0, 1.0, 1.0, 1.0][..]),
            ("dispersion", &[200.0][..]),
        ])
        .collect();
    let out = run(&img, &set);
    let u = (2.0f32 * 400.0 * 400.0).sqrt() / 1000.0;
    let ring = HALO_RADIUS * u;
    let along = |ch: usize| {
        let mut best = (0usize, 0.0f32);
        for x in 200..400 {
            let v = out.data[200 * 400 + x][ch];
            if v > best.1 {
                best = (x, v);
            }
        }
        best.0 as f32 + 0.5 - 200.0
    };
    let (r, g, b) = (along(0), along(1), along(2));
    assert!((g - ring).abs() < 1.5, "green ring at {g}, want {ring}");
    assert!(r > g && g > b, "dispersion: {r} {g} {b}");
    assert!(
        lum(out.data[200 * 400 + 200]) < 1e-6,
        "dark inside the ring"
    );
}

#[test]
fn ghosts_line_up_on_the_lens_axis_and_follow_the_light() {
    let (w, h) = (320usize, 180usize);
    let img = black(w, h);
    let base: Vec<(&str, &[f64])> = only(&[("ghosts", &[300.0]), ("ghostCount", &[6.0])]);
    let lit = |src: [f64; 2]| -> Vec<(usize, usize)> {
        let mut set = base.clone();
        let s: &'static [f64] = Box::leak(Box::new(src));
        set.push(("source", s));
        let out = run(&img, &set);
        (0..w * h)
            .filter(|i| lum(out.data[*i]) > 0.01)
            .map(|i| (i % w, i / w))
            .collect()
    };
    let src = [40.0, 30.0];
    let pts = lit(src);
    assert!(!pts.is_empty());
    // Every lit pixel is within the largest ghost radius of the line through the light and
    // the centre.
    let c = [160.0f64, 90.0];
    let (ax, ay) = (c[0] - src[0], c[1] - src[1]);
    let len = (ax * ax + ay * ay).sqrt();
    let u = ((w * w + h * h) as f64).sqrt() / 1000.0;
    let max_r = GHOST_RADIUS as f64 * 1.75 * u * 1.2;
    for (x, y) in &pts {
        let (px, py) = (*x as f64 + 0.5 - src[0], *y as f64 + 0.5 - src[1]);
        let off = (px * ay - py * ax).abs() / len;
        assert!(off < max_r, "ghost pixel {x},{y} is {off} px off the axis");
    }
    // Moving the light moves the ghosts.
    assert_ne!(pts, lit([280.0, 150.0]));
}

#[test]
fn aperture_shapes_ghosts() {
    let layout = ghost_layout(1, 32);
    assert_eq!(layout.len(), 32);
    for (t, size, tint, strength, _) in &layout {
        assert!(
            (0.15..=2.3).contains(t)
                && (0.25..=1.75).contains(size)
                && (0.06..=0.22).contains(strength)
        );
        assert!(tint.iter().all(|c| (0.0..=1.0).contains(c)));
    }
    let img = black(200, 200);
    let shape = |ap: f64| {
        let a: &'static [f64] = Box::leak(Box::new([ap]));
        let set: Vec<(&str, &[f64])> = only(&[("ghosts", &[100.0]), ("ghostCount", &[3.0])])
            .into_iter()
            .chain([("aperture", a)])
            .collect();
        run(&img, &set)
    };
    assert_ne!(shape(0.0), shape(2.0));
}

#[test]
fn flicker_varies_over_time_only_when_on() {
    let img = black(60, 40);
    let still: Vec<f32> = (0..5)
        .map(|i| lum(run_at(&img, 1.0, i as f64 * 0.37, &[]).data[12 * 60 + 18]))
        .collect();
    assert!(still.windows(2).all(|w| w[0] == w[1]));
    let set: [(&str, &[f64]); 1] = [("flicker", &[100.0])];
    let lit: Vec<f32> = (0..8)
        .map(|i| lum(run_at(&img, 1.0, i as f64 * 0.37, &set).data[12 * 60 + 18]))
        .collect();
    assert!(lit.iter().any(|v| (v - lit[0]).abs() > 0.01), "{lit:?}");
    assert!(
        lit.iter().all(|v| *v <= still[0] + 1e-6),
        "flicker only dims"
    );
    // Smooth in time: a tiny step changes little.
    let a = lum(run_at(&img, 1.0, 1.0, &set).data[12 * 60 + 18]);
    let b = lum(run_at(&img, 1.0, 1.001, &set).data[12 * 60 + 18]);
    assert!((a - b).abs() < 0.01 * a.max(1e-3));
}

#[test]
fn half_resolution_looks_like_a_smaller_copy() {
    let (full, half) = (black(200, 120), black(100, 60));
    let f = run_at(&full, 1.0, 0.0, &[]);
    let h = run_at(&half, 0.5, 0.0, &[]);
    // Average 2 × 2 full pixels against one half pixel, away from thin lines.
    let mut worst = 0.0f32;
    let mut total = 0.0f32;
    // The default light is at (30, 18) half pixels; its hot spot is too sharp to compare.
    for y in 0..60 {
        for x in 0..100 {
            let near = (x as f32 - 30.0).powi(2) + (y as f32 - 18.0).powi(2) < 64.0;
            let avg: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|(a, b)| f.data[(2 * y + b) * 200 + 2 * x + a][1])
                .sum::<f32>()
                / 4.0;
            let d = (avg - h.data[y * 100 + x][1]).abs();
            if !near {
                worst = worst.max(d);
            }
            total += d;
        }
    }
    assert!(total / 6000.0 < 0.01, "mean {}", total / 6000.0);
    assert!(worst < 0.15, "worst {worst}");
}

#[test]
fn flare_only_and_screen() {
    let card = test_card(false);
    let only_flare = run(&card, &[("output", &[1.0])]);
    let on_black = run(&black(card.width, card.height), &[]);
    for (a, b) in only_flare.data.iter().zip(&on_black.data) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-5);
        }
    }
    // Screen never takes a 0–1 picture past white.
    let out = run(&card, &[("blend", &[1.0]), ("brightness", &[500.0])]);
    assert!(
        out.data
            .iter()
            .all(|p| p.iter().all(|v| *v <= 1.0 + 1e-5 && *v >= 0.0))
    );
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("source", &[f64::NAN, 3.0][..])][..],
        &[
            ("source", &[1e300, -1e300]),
            ("center", &[f64::INFINITY, 0.0]),
        ],
        &[
            ("size", &[1e300]),
            ("brightness", &[f64::INFINITY]),
            ("rays", &[1e9]),
        ],
        &[
            ("ghostCount", &[f64::NAN]),
            ("seed", &[-5.0]),
            ("flicker", &[100.0]),
            ("flickerSpeed", &[1e300]),
        ],
        &[
            ("color", &[f64::NAN, 1e300, -1.0, 1.0]),
            ("streakLength", &[0.0]),
            ("rayLength", &[0.0]),
        ],
        &[("size", &[0.0]), ("aperture", &[99.0])],
    ] {
        let out = run_at(&card, 1.0, 1e9, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), &[]);
    run(&Image::new(1, 1), &[]);
    run(&Image::new(1, 9), &[("output", &[1.0])]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run(&card, &[]), run(&card, &[]));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        ("defaults", summary(&run(&card, &[]), 1.0)),
        (
            "big_round_screen",
            summary(
                &run(
                    &card,
                    &[
                        ("size", &[300.0]),
                        ("aperture", &[0.0]),
                        ("blend", &[1.0]),
                        ("source", &[40.0, 6.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "only_flare_8_rays",
            summary(
                &run(
                    &card,
                    &[
                        ("output", &[1.0]),
                        ("rays", &[8.0]),
                        ("size", &[250.0]),
                        ("seed", &[42.0]),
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
        "171329ff181026ff23172cff312033ff2a172cff291429ff291329ff2a0d22ff280b22ff2b0b21ff1705118000000000161331ff251c37ffccc3c8ffffefecff543c51ff2d1833ff27102eff9b1a1fff94131aff2b0b28ff1705148000000000181740ff635f7dffffffffffffffffffbba5b6ff412c51ff2e193fffff271cffff1e14ff2d0d32ff180719810101010114123cff1c143cffcec5cfffe6d9e0ff402b4eff2e1840ff2a133dff9b1926ff941322ff2b0b35ff17051a8000000000181341ff171040ff1f1342ff261745ff2a1846ff251040ff2a1443ff2a0d3cff2f0c3eff2b0a3bff17051d8000000000120c42ff244d4aff29854dff2a834cff2c854dff32874dff308248ff414e53ff5c2268ff2b0a41ff17052180000000000b0836bf132637bf1e4639c021483bc0224739c01e4338c01e4238bf1e2536bf230938bf200835bf11041b60000000000d0944df100945df120a45df150a45df180a45df1b0945df1d0944df200944df230944df250944df1405227000000000",
    ),
    (
        "big_round_screen",
        "120e24ff160f25ff1b1126ff221429ff2f1d2fff3e2938ff4d3441ff5c4049ff62444cff93736fff82695fbc51463a51161432ff1b1534ffaba8b2ffada9b3ff2d1e3cff352440ff412d47ffac4448ffc96f68ffdccdc7ffd5cbbed6685f5768120e30ff504b65ffffffffffffffffff5d5068ff2e1a39ff38203effff3928ffff7750ff8d6c72ff856e65ad453c3145110d37ff160e37ffaca5b5ffaba6b5ff25143bff2d193eff351e41ffa8373dffa64247ff563652ff60494da92b251e2b1d1042ff39184dff431d53ff3a184aff261341ff2b1843ff392249ff43274eff41234bff46264dff493240a2211c1721351957ff535a69ff6d9175ff608c67ff418552ff35844eff3b8950ff37504dff391b4bff3d1d4dff311d3390201b1620391f54cb4d4062d06c6a6fd357585fcf3b4d47c826483dc127483dc2282e3dc22a143dc32d143ec32012256a19161219362057e5432268e74a2467e7431c5ce62b124de3200f48e0241048e0281149e02b114ae12f124ae11e0e2976110f0c11",
    ),
    (
        "only_flare_8_rays",
        "16130f16211c17214a40344a3c342b3c42392f4225201a2529231d291a17131a0b0a080b0706050705040405030304052d27212d40382e405e51435ea68f76a46e5f4e6e4d41374d211d182113100e130c0b0a0c080807080605050604040404242426293d3a39408d7f728efffffffbb79e93b368575f6b3f33404426202829141519190f1014140b0d1111090b0e0e1f1b171f433a3043554a3d55846f5d847a625e7a453736454236354238292b381e18141e110d0b110706050704040404231f19231f1b161f312a22313e352b3e55414355372c2c372a21232a30232030120d0b12100c0a10100b0910060506070f0d0b0f14110e1427221b271d19151d271d1d273a2b2e3a281a1e281e1a11211419101c090706090b07060b030408080b09080b0e0c0a0e19161219110f0c11100e0c101714101719120f190d0a080d0a07060a080605080b06060b050a0c0d080705080a08070a0f0d0a0f0b0a080b0b09070b0a09070a120f0c120e09070e0c07060c0b06050b0506090b0d0f0812",
    ),
];

#[test]
fn track_follows_the_brightest_spot_and_fades_without_one() {
    let (w, h) = (160usize, 90usize);
    let mut img = Image::new(w, h);
    img.data.fill([0.1, 0.1, 0.1, 1.0]);
    for y in 60..70 {
        for x in 120..130 {
            img.data[y * w + x] = [1.0; 4];
        }
    }
    let (spot, level) = brightest_spots(&img.data, w, h, 1, 0.0)[0];
    assert!((spot[0] - 125.0).abs() < 6.0 && (spot[1] - 65.0).abs() < 6.0, "{spot:?}");
    assert!(level > 0.5);
    let flat = with(PARAMS, [w as f64, h as f64], &[("track", &[1.0]), ("output", &[1.0])]);
    let mut lit = img.clone();
    let mut frame = Frame { width: w, height: h, pixels: &mut lit.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(lit.data[65 * w + 125][0] > lit.data[20 * w + 20][0], "flare at the spot");
    // A dull picture: nothing above the threshold, no flare.
    let mut dull = Image { width: w, height: h, data: vec![[0.1, 0.1, 0.1, 1.0]; w * h] };
    let mut frame = Frame { width: w, height: h, pixels: &mut dull.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(dull.data.iter().all(|p| p[3] == 0.0));
}

/// The flare alone over a 200 × 100 frame.
fn alone(set: &[(&'static str, &'static [f64])]) -> Image {
    let mut v = set.to_vec();
    v.push(("output", &[1.0]));
    run(&black(200, 100), &v)
}

fn total(img: &Image) -> f32 {
    img.data.iter().map(|p| lum(*p)).sum()
}

#[test]
fn later_controls_are_neutral_at_their_defaults_and_each_acts() {
    let base = alone(&[("source", &[60.0, 30.0])]);
    let sets: [(&str, &[f64]); 8] = [
        ("hotspotColor", &[0.0, 0.0, 1.0, 1.0]),
        ("hotspotSize", &[300.0]),
        ("rayThickness", &[400.0]),
        ("otherBright", &[300.0]),
        ("otherColor", &[0.0, 1.0, 0.0, 1.0]),
        ("otherWidth", &[250.0]),
        ("relHeight", &[40.0]),
        ("gamma", &[2.0]),
    ];
    for (id, v) in sets {
        let out = alone(&[("source", &[60.0, 30.0]), (id, v)]);
        assert!(out.data.iter().zip(&base.data).any(|(a, b)| (lum(*a) - lum(*b)).abs() > 0.02), "{id} did nothing");
    }
    for id in ["rayThickness", "otherBright", "hotspotSize", "gamma"] {
        let v: &[f64] = if id == "gamma" { &[2.0] } else { &[300.0] };
        assert!(total(&alone(&[(id, v)])) > total(&alone(&[])), "{id} should add light");
    }
}

#[test]
fn relative_height_squashes_the_glow() {
    let set = only(&[("glow", &[300.0]), ("source", &[100.0, 50.0]), ("output", &[1.0])]);
    let round = run(&black(200, 100), &set);
    let mut flat = set.clone();
    flat.push(("relHeight", &[30.0]));
    let squashed = run(&black(200, 100), &flat);
    let at = |i: &Image, x: usize, y: usize| lum(i.data[y * 200 + x]);
    assert!(at(&squashed, 100, 62) < 0.6 * at(&round, 100, 62));
    assert!((at(&squashed, 112, 49) - at(&round, 112, 49)).abs() < 0.02);
}

#[test]
fn blur_spreads_the_flare_without_adding_much_light() {
    let set = only(&[("rays", &[4.0]), ("source", &[100.0, 50.0]), ("output", &[1.0])]);
    let sharp = run(&black(200, 100), &set);
    let mut v = set.clone();
    v.push(("blurFlare", &[3.0]));
    let soft = run(&black(200, 100), &v);
    let peak = |i: &Image| i.data.iter().map(|p| lum(*p)).fold(0.0, f32::max);
    assert!(peak(&soft) < 0.7 * peak(&sharp), "{} {}", peak(&soft), peak(&sharp));
    assert!((total(&soft) / total(&sharp) - 1.0).abs() < 0.25, "{} {}", total(&soft), total(&sharp));
}

#[test]
fn edge_and_centre_triggers_brighten_and_grow() {
    let p = |set: &[(&str, &[f64])], s: [f64; 2]| {
        let flat = with(PARAMS, [200.0, 100.0], set);
        triggers(&Params::new(PARAMS, &flat), s, [100.0, 50.0], 200.0, 100.0)
    };
    assert_eq!(p(&[], [0.0, 0.0]), (1.0, 1.0));
    let edge: [(&str, &[f64]); 3] = [("edgeBright", &[300.0]), ("edgeScale", &[200.0]), ("edgeZone", &[10.0])];
    assert_eq!(p(&edge, [0.0, 50.0]), (3.0, 2.0));
    // Fades with the distance on both sides of the edge.
    let near = p(&edge, [10.0, 50.0]).0;
    assert!(near > 1.0 && near < 3.0);
    assert_eq!(p(&edge, [-10.0, 50.0]).0, near);
    assert_eq!(p(&edge, [-60.0, 50.0]), (1.0, 1.0));
    let mut stays = edge.to_vec();
    stays.push(("edgeOneWay", &[1.0]));
    assert_eq!(p(&stays, [-60.0, 50.0]), (3.0, 2.0));
    let centre: [(&str, &[f64]); 1] = [("centerBright", &[200.0])];
    assert_eq!(p(&centre, [100.0, 50.0]).0, 2.0);
    assert_eq!(p(&centre, [0.0, 0.0]).0, 1.0);
}

#[test]
fn flicker_randomness_turns_noise_into_a_regular_beat() {
    let at = |time: f64, random: f64| {
        let flat = with(PARAMS, [64.0, 36.0], &[("flicker", &[100.0]), ("flickerSpeed", &[1.0]), ("flickerRandom", &[random])]);
        Flare::new(&Params::new(PARAMS, &flat), 64, 36, time).map_or(0.0, |f| f.at(19.5, 11.5)[0])
    };
    assert!((at(0.25, 0.0) - at(3.25, 0.0)).abs() < 1e-3, "regular beat repeats");
    assert!((at(0.25, 100.0) - at(3.25, 100.0)).abs() > 1e-3, "noise does not");
}

#[test]
fn tracked_flare_can_take_the_spot_colour_and_shift() {
    let (w, h) = (160usize, 90usize);
    let mut img = black(w, h);
    for y in 40..50 {
        for x in 40..50 {
            img.data[y * w + x] = [1.0, 0.2, 0.2, 1.0];
        }
    }
    let go = |set: &[(&str, &[f64])]| {
        let mut v = vec![("track", &[1.0][..]), ("output", &[1.0]), ("color", &[1.0, 1.0, 1.0, 1.0])];
        v.extend_from_slice(set);
        run(&img, &v)
    };
    let (plain, tinted) = (go(&[]), go(&[("trackColor", &[1.0])]));
    let i = 45 * w + 46;
    assert!(tinted.data[i][1] < 0.5 * plain.data[i][1]);
    let moved = go(&[("trackShiftX", &[50.0])]);
    assert!(moved.data[45 * w + 125][0] > plain.data[45 * w + 125][0]);
}

#[test]
fn several_spots_each_get_a_flare_and_blur_favours_the_larger_one() {
    let (w, h) = (160usize, 96usize);
    let mut img = black(w, h);
    let mut square = |x0: usize, y0: usize, n: usize, v: f32| {
        for y in y0..y0 + n {
            for x in x0..x0 + n {
                img.data[y * w + x] = [v, v, v, 1.0];
            }
        }
    };
    square(16, 16, 8, 1.0);
    square(96, 48, 32, 0.9);
    let go = |set: &[(&str, &[f64])]| {
        let mut v = only(&[]);
        v.retain(|(id, _)| *id != "glow");
        let mut v: Vec<(&str, &[f64])> = v;
        v.extend_from_slice(&[("track", &[1.0]), ("output", &[1.0])]);
        v.extend_from_slice(set);
        run(&img, &v)
    };
    let small = 20 * w + 20;
    let large = 60 * w + 108;
    let one = go(&[]);
    let two = go(&[("trackSpots", &[2.0])]);
    assert!(lum(two.data[large]) > lum(one.data[large]) + 0.5, "second spot lit");
    assert!((lum(two.data[small]) - lum(one.data[small])).abs() < 0.1, "first spot unchanged");
    let soft = go(&[("trackBlur", &[10.0])]);
    assert!(lum(soft.data[large]) > lum(soft.data[small]), "blur passes over the small spot");
    assert!(brightest_spots(&[], 0, 0, 4, 1e9).len() <= 4);
}
