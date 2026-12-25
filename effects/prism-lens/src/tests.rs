use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 120;
const H: usize = 80;

/// A dark frame with a bright spot left of centre.
fn picture() -> Image {
    let mut img = Image::new(W, H);
    for (i, p) in img.data.iter_mut().enumerate() {
        let (x, y) = (i % W, i / W);
        let spot = (x as i32 - 50).abs() < 4 && (y as i32 - 40).abs() < 4;
        *p = if spot { [1.0, 1.0, 1.0, 1.0] } else { [0.05, 0.05, 0.05, 1.0] };
    }
    img
}

/// A plain line of facets that add the bright parts; each test sets what it is about.
const PLAIN: &[(&str, &[f64])] = &[
    ("mode", &[1.0]), ("combine", &[0.0]), ("size", &[22.0]), ("softness", &[8.0]), ("sizeFade", &[12.0]), ("threshold", &[50.0]),
    ("brightness", &[150.0]), ("zoom", &[100.0]), ("bothWays", &[0.0]), ("reflectionOpacity", &[100.0]), ("sourceRotate", &[0.0]),
    ("blurSource", &[0.0]), ("thresholdSoft", &[10.0]), ("wrap", &[0.0]), ("glow", &[0.0]), ("glowWidth", &[5.0]), ("gradient", &[0.0]),
    ("sourceTilt", &[0.0]), ("sourceSwivel", &[0.0]),
];

fn run(set: &[(&str, &[f64])]) -> Image {
    let mut img = picture();
    let centre = [("source", &[W as f64 / 2.0, H as f64 / 2.0][..])];
    let flat = with(PARAMS, [W as f64, H as f64], &[PLAIN, &centre, set].concat());
    let mut frame = Frame { width: W, height: H, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PrismLens");
    assert_eq!(v["category"], "Majestic VFX");
    // 18 own values and two points, then 18 values, 3 colours and 3 points; then the light controls.
    assert_eq!(flat_len(PARAMS), 20 + (27 + 3 * 4 + 3 * 2) + 11 + 4 + 7);
}

#[test]
fn polygon_radius_is_one_at_a_corner_and_cos_mid_edge() {
    assert!((polygon_radius(1.0, 0.0, 4.0) - 1.0).abs() < 1e-3);
    let mid = polygon_radius(1.0, 1.0, 4.0);
    assert!((mid - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "{mid}");
}

#[test]
fn the_spot_is_mirrored_into_the_facet() {
    // One facet centred at (80, 40), reflecting about the frame centre (60, 40): the spot 10 px
    // left of the centre shows 10 px right of the facet centre.
    let o = run(&[("mode", &[0.0]), ("position", &[80.0, 40.0]), ("size", &[30.0]), ("chroma", &[0.0]), ("sides", &[6.0]), ("relWidth", &[100.0])]);
    assert!(o.data[40 * W + 90][0] > 0.5, "{:?}", o.data[40 * W + 90]);
    assert!(o.data[40 * W + 70][0] < 0.1);
    // Outside any facet: unchanged.
    assert_eq!(o.data[5 * W + 5], [0.05, 0.05, 0.05, 1.0]);
}

#[test]
fn linear_and_radial_make_copies_and_only_shows_them_alone() {
    let count = |img: &Image| img.data.iter().filter(|p| p[0] > 0.3).count();
    let single = run(&[("mode", &[0.0]), ("combine", &[2.0])]);
    let line = run(&[("mode", &[1.0]), ("combine", &[2.0])]);
    let ring = run(&[("mode", &[2.0]), ("combine", &[2.0]), ("position", &[60.0, 40.0]), ("size", &[15.0])]);
    assert!(count(&line) > count(&single), "{} vs {}", count(&line), count(&single));
    assert!(count(&ring) > 0);
    assert_eq!(single.data[0][3], 0.0, "reflections only: transparent elsewhere");
}

#[test]
fn each_later_control_changes_the_reflections() {
    let go = |mode: f64, set: &[(&str, &[f64])]| {
        let m = [mode];
        let mut v: Vec<(&str, &[f64])> = vec![("mode", &m), ("position", &[65.0, 40.0]), ("size", &[30.0]), ("sides", &[6.0]), ("relWidth", &[100.0])];
        v.extend_from_slice(set);
        run(&v)
    };
    let sets: [(f64, &str, &[f64]); 14] = [
        (0.0, "relWidth", &[40.0]),
        (0.0, "reflectionOpacity", &[40.0]),
        (0.0, "sourceRotate", &[70.0]),
        (0.0, "flipX", &[1.0]),
        (0.0, "flipY", &[1.0]),
        (0.0, "blurSource", &[6.0]),
        (0.0, "brightness", &[60.0]),
        (0.0, "gradient", &[100.0]),
        (1.0, "startOffset", &[20.0]),
        (1.0, "bothWays", &[1.0]),
        (1.0, "rows", &[2.0]),
        (2.0, "startAngle", &[30.0]),
        (2.0, "totalAngle", &[120.0]),
        (0.0, "zoom", &[60.0]),
    ];
    for (mode, id, v) in sets {
        assert_ne!(go(mode, &[(id, v)]), go(mode, &[]), "{id}");
    }
    // A softer threshold only shows on light near it: here the spot sits right on it.
    let knee = |k: f64| go(0.0, &[("threshold", &[100.0]), ("thresholdSoft", &[k])]);
    assert_ne!(knee(0.0), knee(50.0), "thresholdSoft");
    let tiled = |w: f64| go(0.0, &[("zoom", &[20.0]), ("wrap", &[w])]);
    assert_ne!(tiled(0.0), tiled(1.0), "wrap");
    let glow = go(0.0, &[("glow", &[300.0]), ("glowThreshold", &[0.0])]);
    assert_ne!(glow, go(0.0, &[]), "glow");
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        let mut img = Image::new(w, h);
        let flat = with(PARAMS, [w as f64, h as f64], &[("blurSource", &[50.0]), ("glow", &[100.0]), ("gradient", &[100.0]), ("wrap", &[1.0])]);
        let mut frame = Frame { width: w, height: h, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    }
}

#[test]
fn rows_rings_leaning_and_grading_act() {
    let card = majestic_core::testing::test_card(false);
    let run = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], &[PLAIN, set].concat());
        let mut out = card.clone();
        let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        out
    };
    let rows: [(&str, &[f64]); 3] = [("rows", &[3.0]), ("threshold", &[0.0]), ("size", &[40.0])];
    let ring: [(&str, &[f64]); 3] = [("mode", &[2.0]), ("threshold", &[0.0]), ("size", &[40.0])];
    let acts = |base: &[(&str, &[f64])], id: &str, v: f64| {
        let value = [v];
        let mut set = base.to_vec();
        set.push((id, &value));
        assert_ne!(run(&set), run(base), "{id}");
    };
    for id in ["rowStart", "rowOpacityFade", "rowSizeFade", "sourceTilt", "sourceSwivel", "hue"] {
        acts(&rows, id, 40.0);
    }
    acts(&rows, "saturation", 0.0);
    acts(&ring, "ringOpacityFade", 80.0);
    acts(&ring, "ringSizeFade", 50.0);
}

#[test]
fn composite_lays_the_facets_over_the_picture() {
    // Grey picture, one hard facet: its reflection replaces the picture instead of adding to it.
    let set: &[(&str, &[f64])] = &[("mode", &[0.0]), ("combine", &[6.0]), ("size", &[30.0]), ("threshold", &[0.0]), ("thresholdSoft", &[0.0]), ("brightness", &[100.0]), ("chroma", &[0.0]), ("position", &[60.0, 40.0])];
    let mut img = Image { width: W, height: H, data: vec![[0.6, 0.6, 0.6, 1.0]; W * H] };
    let flat = with(PARAMS, [W as f64, H as f64], &[PLAIN, set].concat());
    let mut frame = Frame { width: W, height: H, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(img.data.iter().all(|p| (p[0] - 0.6).abs() < 0.01 && p[3] == 1.0), "{:?}", img.data[40 * W + 60]);
    // Overlapping copies share the pixel too.
    let mut img = Image { width: W, height: H, data: vec![[0.6, 0.6, 0.6, 1.0]; W * H] };
    let flat = with(PARAMS, [W as f64, H as f64], &[PLAIN, set, &[("mode", &[1.0][..]), ("bothWays", &[1.0]), ("distance", &[5.0])]].concat());
    let mut frame = Frame { width: W, height: H, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(img.data.iter().all(|p| p[0] < 0.61), "never brighter than the picture");
}

#[test]
fn piles_of_big_facets_look_the_same_worked_out_coarser() {
    // A flat picture stays flat however coarsely the facets are worked out.
    let set: &[(&str, &[f64])] = &[("mode", &[2.0]), ("combine", &[6.0]), ("copies", &[24.0]), ("rows", &[3.0]), ("size", &[300.0]), ("threshold", &[0.0]), ("thresholdSoft", &[0.0]), ("brightness", &[100.0]), ("softness", &[0.0]), ("wrap", &[2.0])];
    let mut img = Image { width: W, height: H, data: vec![[0.6, 0.6, 0.6, 1.0]; W * H] };
    let flat = with(PARAMS, [W as f64, H as f64], &[PLAIN, set].concat());
    let mut frame = Frame { width: W, height: H, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    let bad = img.data.iter().enumerate().find(|(_, p)| (p[0] - 0.6).abs() > 0.01 || p[3] != 1.0);
    assert!(bad.is_none(), "{bad:?}");
}

#[test]
fn bias_steps_and_floating_lights() {
    let linear = [("mode", &[1.0][..])];
    let with_set = |more: &[(&'static str, &'static [f64])]| {
        let mut v: Vec<(&str, &[f64])> = linear.to_vec();
        v.extend_from_slice(more);
        run(&v)
    };
    let plain = with_set(&[]);
    assert_eq!(with_set(&[("chromaSteps", &[3.0]), ("bias", &[0.0]), ("lights", &[0.0]), ("lightsSize", &[30.0])]), plain);
    assert_ne!(with_set(&[("bias", &[100.0])]), plain);
    assert_ne!(with_set(&[("chromaSteps", &[9.0]), ("chroma", &[30.0])]), with_set(&[("chroma", &[30.0])]));
    let lit = with_set(&[("lights", &[32.0]), ("lightsSize", &[20.0])]);
    let sum = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    assert!(sum(&lit) > sum(&plain));
}
