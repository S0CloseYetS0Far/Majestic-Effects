use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.5).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LightDissolve");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), (5 + 34) + 2 + 5 * 4);
}

#[test]
fn burst_and_fade_shapes() {
    assert_eq!(burst(0.0), 0.0);
    assert!((burst(0.5) - 1.0).abs() < 1e-3);
    assert!(burst(1.0).abs() < 1e-3);
    assert_eq!(fade(0.2), 1.0);
    assert_eq!(fade(0.9), 0.0);
}

#[test]
fn every_style_is_exact_at_the_ends_and_lights_up_in_the_middle() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    let energy = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    for (st, name) in STYLES.iter().enumerate() {
        let s = [st as f64];
        assert_eq!(run(&opaque, &[("style", &s), ("progress", &[0.0])]), opaque, "{name}");
        assert!(run(&opaque, &[("style", &s), ("progress", &[100.0])]).data.iter().all(|p| *p == [0.0; 4]), "{name}");
        let mid = run(&opaque, &[("style", &s), ("progress", &[45.0])]);
        assert!(mid.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        if st != 10 {
            assert!(energy(&mid) > energy(&opaque) * 1.02, "{name}: more light half way");
        }
        let late = run(&opaque, &[("style", &s), ("progress", &[95.0])]);
        let cover = late.data.iter().map(|p| p[3]).sum::<f32>() / late.data.len() as f32;
        assert!(cover < 0.7, "{name}: mostly gone near the end ({cover})");
    }
}

fn lit(style: usize, set: &[(&str, &[f64])]) -> Image {
    let card = test_card(false);
    let st = [style as f64];
    let mut v: Vec<(&str, &[f64])> = vec![("style", &st), ("progress", &[45.0])];
    v.extend_from_slice(set);
    run(&card, &v)
}

#[test]
fn each_later_control_changes_its_style() {
    let sets: [(usize, &str, &[f64]); 30] = [
        (0, "dissolveSpeed", &[8.0]),
        (0, "threshold", &[70.0]),
        (0, "thresholdAdd", &[0.5, 0.0, 0.0, 1.0]),
        (0, "fromAlpha", &[100.0]),
        (0, "lightSat", &[0.0]),
        (0, "lightHue", &[120.0]),
        (0, "lightGamma", &[2.0]),
        (0, "soften", &[5.0]),
        (0, "combine", &[1.0]),
        (0, "sourceOpacity", &[30.0]),
        (0, "shrink", &[90.0]),
        (0, "widthX", &[300.0]),
        (0, "widthBlue", &[250.0]),
        (6, "travel", &[50.0]),
        (2, "spikes", &[2.0]),
        (2, "spikeRotation", &[20.0]),
        (4, "lengthRed", &[20.0]),
        (4, "shimmer", &[100.0]),
        (9, "bolts", &[30.0]),
        (9, "branching", &[200.0]),
        (9, "boltColor", &[1.0, 0.0, 0.0, 1.0]),
        (9, "boltGlow", &[1.0, 0.0, 0.0, 1.0]),
        (8, "flashes", &[30.0]),
        (8, "flashHeight", &[30.0]),
        (8, "flashVary", &[0.0]),
        (7, "leakSizing", &[2.0]),
        (10, "burnColor", &[0.0, 0.0, 1.0, 1.0]),
        (10, "burnWidth", &[300.0]),
        (8, "seed", &[5.0]),
        (10, "size", &[40.0]),
    ];
    for (style, id, v) in sets {
        assert_ne!(lit(style, &[(id, v)]), lit(style, &[]), "{id} did nothing in {}", STYLES[style]);
    }
}

#[test]
fn dissolve_on_runs_backwards() {
    let card = test_card(false);
    assert!(run(&card, &[("direction", &[1.0]), ("progress", &[0.0])]).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(run(&card, &[("direction", &[1.0]), ("progress", &[100.0])]), card);
    assert_eq!(run(&card, &[("direction", &[1.0]), ("progress", &[30.0])]), run(&card, &[("progress", &[70.0])]));
}

#[test]
fn extreme_values_and_tiny_frames_are_fine() {
    let extreme: [(&str, &[f64]); 8] = [
        ("shrink", &[100.0]),
        ("widthX", &[0.0]),
        ("bolts", &[64.0]),
        ("branching", &[400.0]),
        ("travel", &[400.0]),
        ("soften", &[50.0]),
        ("threshold", &[400.0]),
        ("shimmer", &[400.0]),
    ];
    for style in 0..STYLES.len() {
        let st = [style as f64];
        for (w, h) in [(0, 0), (1, 1), (1, 9), (33, 5)] {
            let mut v: Vec<(&str, &[f64])> = vec![("style", &st), ("progress", &[50.0])];
            v.extend_from_slice(&extreme);
            run(&Image::new(w, h), &v);
        }
    }
}
