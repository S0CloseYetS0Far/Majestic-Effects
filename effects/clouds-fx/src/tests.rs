use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn blank() -> Image {
    Image {
        width: 160,
        height: 90,
        data: vec![[0.0; 4]; 160 * 90],
    }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_CloudsFX");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 1 + 1 + 2 + 6 + 4 * 4 + 3);
}

#[test]
fn every_style_varies_and_fills() {
    for (st, name) in STYLES.iter().enumerate() {
        let o = run(&blank(), &[("style", &[st as f64]), ("size", &[40.0])], 1.0);
        assert!(
            o.data
                .iter()
                .all(|p| p[3] > 0.99 && p.iter().all(|v| v.is_finite())),
            "{name}"
        );
        // Some channel varies across the frame (Psyko keeps the sum of R, G, B constant).
        let range = |c: usize| {
            let (mn, mx) = o
                .data
                .iter()
                .fold((9.0f32, 0.0f32), |(a, b), p| (a.min(p[c]), b.max(p[c])));
            mx - mn
        };
        assert!(range(0).max(range(1)).max(range(2)) > 0.2, "{name}");
    }
}

#[test]
fn perspective_is_flat_below_the_horizon_and_clouds_evolve() {
    let o = run(&blank(), &[("style", &[1.0]), ("horizon", &[50.0])], 0.0);
    let c1 = [0.05f32, 0.08, 0.2];
    assert!(
        (o.data[80 * 160 + 10][0] - c1[0]).abs() < 1e-4,
        "below the horizon: Color 1"
    );
    let a = run(&blank(), &[], 0.0);
    let b = run(&blank(), &[], 5.0);
    assert_ne!(a, b);
    assert_eq!(
        ramp(&[[0.0; 4], [0.0; 4], [0.0; 4], [1.0; 4]], 1.0),
        [1.0; 4]
    );
}
