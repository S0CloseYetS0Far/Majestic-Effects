use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn black() -> Image {
    Image { width: 160, height: 90, data: vec![[0.0, 0.0, 0.0, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_BokehLights");
    assert_eq!(v["category"], "Majestic VFX");
    // 9 + 25 own values, the blend popup and 11 light values; 3 + 1 colours.
    assert_eq!(flat_len(PARAMS), (9 + 25 + 1 + 11) + 4 * 4);
}

#[test]
fn discs_are_flat_with_a_brighter_rim_and_a_soft_edge() {
    assert!((disc(0.2, 0.0, 0, 0.08) - 1.0).abs() < 1e-5);
    assert!(disc(0.9, 0.0, 0, 0.05) > 1.0, "rim brighter than the middle");
    assert_eq!(disc(1.1, 0.0, 0, 0.08), 0.0);
    // A hexagon's corner reaches further than its flat side.
    assert!(disc(0.97, 0.0, 6, 0.05) > disc(0.97, std::f32::consts::PI / 6.0, 6, 0.05));
}

#[test]
fn bokeh_drifts_and_flashes_pop() {
    let a = run(&black(), &[("size", &[20.0])], 0.0);
    assert!(a.data.iter().filter(|p| p[0] > 0.05).count() > 200);
    assert_ne!(a, run(&black(), &[("size", &[20.0])], 2.0));
    assert_eq!(run(&black(), &[("count", &[0.0])], 0.0), black());
    let lit = (0..40).filter(|i| run(&black(), &[("mode", &[1.0]), ("size", &[10.0])], *i as f64 / 24.0).data.iter().any(|p| p[0] > 0.5)).count();
    assert!(lit > 5 && lit < 40, "flashes come and go: {lit}");
}

#[test]
fn each_later_control_changes_the_lights() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])]| {
        let mut v: Vec<(&str, &[f64])> = vec![("size", &[20.0]), ("output", &[1.0]), ("blades", &[5.0])];
        v.extend_from_slice(set);
        run(&card, &v, 1.7)
    };
    let base = go(&[]);
    let sets: [(&str, &[f64]); 20] = [
        ("varySize", &[0.0]),
        ("varyHue", &[100.0]),
        ("varySat", &[100.0]),
        ("varyBright", &[100.0]),
        ("relHeight", &[40.0]),
        ("softness", &[80.0]),
        ("rim", &[-100.0]),
        ("roundness", &[100.0]),
        ("shapeTurn", &[30.0]),
        ("fringe", &[15.0]),
        ("lensNoise", &[200.0]),
        ("flicker", &[100.0]),
        ("wander", &[50.0]),
        ("pulse", &[80.0]),
        ("shiftX", &[40.0]),
        ("shiftY", &[40.0]),
        ("sourceColor", &[100.0]),
        ("brightness", &[200.0]),
        ("count", &[5.0]),
        ("seed", &[3.0]),
    ];
    for (id, v) in sets {
        assert_ne!(go(&[(id, v)]), base, "{id} did nothing");
    }
    let flash: [(&str, &[f64]); 4] = [("flashColor", &[0.0, 0.0, 1.0, 1.0]), ("flashDecay", &[2.0]), ("hold", &[8.0]), ("varyBright", &[100.0])];
    let changed = |id: &str, v: &[f64]| (0..40).any(|i| {
        let t = i as f64 / 24.0;
        run(&black(), &[("mode", &[1.0]), ("size", &[10.0]), (id, v)], t) != run(&black(), &[("mode", &[1.0]), ("size", &[10.0])], t)
    });
    for (id, v) in flash {
        assert!(changed(id, v), "{id} did nothing to flashes");
    }
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("sourceColor", &[100.0]), ("relHeight", &[1.0]), ("fringe", &[50.0])], 1.0);
    }
}
