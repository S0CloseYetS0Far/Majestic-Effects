use super::*;
use majestic_core::Image;
use majestic_core::noise::{hash2, unit};
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn coverage(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_MotionTransition");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 62);
}

#[test]
fn every_style_is_exact_at_the_ends_and_moves_away() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    for (st, name) in STYLES.iter().enumerate() {
        let s = [st as f64];
        assert_eq!(run(&opaque, &[("style", &s), ("progress", &[0.0])], 0.3), opaque, "{name}");
        assert!(run(&opaque, &[("style", &s), ("progress", &[100.0])], 0.3).data.iter().all(|p| *p == [0.0; 4]), "{name}");
        let late = run(&opaque, &[("style", &s), ("progress", &[90.0])], 0.3);
        assert!(late.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        if st != 7 {
            assert!(coverage(&late) < 0.9, "{name}: {}", coverage(&late));
        }
    }
}

#[test]
fn card_flip_narrows_the_card() {
    let white = Image { width: 100, height: 60, data: vec![[1.0; 4]; 6000] };
    let o = run(&white, &[("progress", &[50.0])], 0.0);
    // Half way (45°): the right side has turned away from the camera, out of the frame.
    assert_eq!(o.data[30 * 100 + 97][3], 0.0, "the far edge has turned away");
    assert!(o.data[30 * 100 + 50][3] > 0.99, "the middle is still there");
    assert!(ease(0.5) == 0.5 && ease(0.0) == 0.0 && ease(1.0) == 1.0);
}

#[test]
fn swish_3d_is_identity_at_rest_and_swings_away() {
    let rest = Pose::swish(0.0, 100.0, 120.0);
    let (a, b, shade) = rest.map(13.0, -7.0, 120.0).unwrap();
    assert!((a - 13.0).abs() < 1e-3 && (b + 7.0).abs() < 1e-3 && (shade - 1.0).abs() < 1e-6);
    let p = Pose::swish(0.4, 100.0, 120.0);
    for (sx, sy) in [(10.0, 5.0), (-30.0, 20.0), (40.0, -25.0)] {
        assert_eq!(p.map(sx, sy, 120.0).map(|m| (m.0.round(), m.1.round())), p.map_fast(p.normal(), sx, sy, 120.0).map(|m| (m.0.round(), m.1.round())));
    }
    let white = Image { width: 100, height: 60, data: vec![[1.0; 4]; 6000] };
    let mid = run(&white, &[("style", &[8.0]), ("progress", &[40.0]), ("wrap", &[0.0])], 0.0);
    let c = coverage(&mid);
    assert!(c > 0.05 && c < 0.8, "{c}");
}

/// Opaque picture with fine detail.
fn detail() -> Image {
    let data = (0..96 * 64).map(|i| {
        let n = unit(hash2(i as u32, 3, 9));
        let m = unit(hash2(i as u32, 4, 9));
        [n, m, ((i % 96) as f32) / 96.0, 1.0]
    });
    Image { width: 96, height: 64, data: data.collect() }
}

#[test]
fn every_setting_changes_its_style() {
    let cases: &[(f64, &str, f64)] = &[
        (0.0, "flipTurns", 0.5),
        (0.0, "flipDirection", 1.0),
        (0.0, "flipDirection", 2.0),
        (0.0, "flipShift", 40.0),
        (0.0, "shadow", 0.0),
        (0.0, "perspective", 3.0),
        (0.0, "amount", 50.0),
        (0.0, "slowIn", 0.0),
        (1.0, "rolls", 4.0),
        (1.0, "frameLine", 30.0),
        (2.0, "tvStatic", 0.0),
        (2.0, "tvRoll", 0.0),
        (2.0, "tvTear", 0.0),
        (2.0, "tvGhost", 0.0),
        (3.0, "angle", 30.0),
        (3.0, "order", 1.0),
        (3.0, "order", 2.0),
        (3.0, "order", 3.0),
        (3.0, "order", 4.0),
        (3.0, "slideMode", 1.0),
        (3.0, "sizeVary", 80.0),
        (3.0, "blur", 0.0),
        (4.0, "angle", 30.0),
        (4.0, "speedVary", 0.0),
        (4.0, "wrap", 1.0),
        (5.0, "wrap", 1.0),
        (5.0, "wrap", 0.0),
        (5.0, "center", 0.0),
        (5.0, "rotate", 90.0),
        (5.0, "fringe", 0.0),
        (5.0, "boost", 0.0),
        (5.0, "camShake", 100.0),
        (6.0, "amount", 40.0),
        (7.0, "flash", 2.0),
        (8.0, "swivel", 0.0),
        (8.0, "tilt", -25.0),
        (8.0, "rotate", 60.0),
        (8.0, "shiftX", 0.0),
        (8.0, "shiftY", 30.0),
        (8.0, "depth", 0.0),
        (8.0, "wrap", 1.0),
        (8.0, "fringe", 0.0),
        (0.0, "brightness", 200.0),
        (0.0, "midBrightness", 200.0),
        (0.0, "cardShadow", 80.0),
        (1.0, "filmGlow", 100.0),
        (1.0, "filmFlicker", 100.0),
        (1.0, "filmShake", 400.0),
        (2.0, "tvBars", 100.0),
        (2.0, "tvStripes", 100.0),
        (2.0, "tvJitter", 40.0),
        (3.0, "stripStagger", 80.0),
        (3.0, "stripShift", 50.0),
        (5.0, "lensDistort", -80.0),
        (5.0, "shakeRate", 0.0),
        (5.0, "boostThreshold", 10.0),
        (6.0, "darken", 100.0),
        (8.0, "swingScale", 50.0),
        (8.0, "swingShear", 60.0),
    ];
    let img = detail();
    for &(style, id, v) in cases {
        let (st, val, point) = ([style], [v], [v, v]);
        let val: &[f64] = if id == "center" { &point } else { &val };
        let pr: &[f64] = &[40.0];
        // A time at which the flutter cut is off.
        let t = (1..200)
            .map(|k| k as f64 / 24.0)
            .find(|&t| style != 7.0 || coverage(&run(&img, &[("style", &st), ("progress", pr), ("strip", &[10.0])], t)) == 0.0)
            .unwrap();
        let mut base: Vec<(&str, &[f64])> = vec![("style", &st), ("progress", pr), ("strip", &[10.0])];
        // Settings that only show with another one on.
        if id == "shakeRate" {
            base.push(("camShake", &[100.0]));
        }
        let base = &base[..];
        let mut set = base.to_vec();
        set.push((id, val));
        let t = if style == 7.0 {
            (0..200).map(|k| k as f64 / 24.0).find(|&t| run(&img, &set, t) != run(&img, base, t)).unwrap_or(t)
        } else {
            t
        };
        let out = run(&img, &set, t);
        assert!(out != run(&img, base, t), "{id} {v} does nothing in {}", STYLES[style as usize]);
        assert!(out.data.iter().all(|p| p.iter().all(|c| c.is_finite())), "{id}");
    }
}

#[test]
fn moving_on_is_the_reverse_and_almost_nothing_is_left_near_the_end() {
    let img = detail();
    for (st, name) in STYLES.iter().enumerate() {
        let s = [st as f64];
        let on: &[f64] = &[1.0];
        assert!(run(&img, &[("style", &s), ("direction", on), ("progress", &[0.0])], 0.3).data.iter().all(|p| *p == [0.0; 4]), "{name}");
        assert_eq!(run(&img, &[("style", &s), ("direction", on), ("progress", &[100.0])], 0.3), img, "{name}");
        if st == 7 || st == 2 {
            continue;
        }
        for (wrap, amount) in [(0.0, 100.0), (2.0, 100.0), (0.0, 30.0)] {
            let c = coverage(&run(&img, &[("style", &s), ("progress", &[99.5]), ("wrap", &[wrap]), ("amount", &[amount])], 0.3));
            assert!(c < 0.06, "{name} {wrap} {amount}: {c}");
        }
    }
}

#[test]
fn wrap_fills_what_a_push_uncovers() {
    let img = detail();
    let c = |w: f64| coverage(&run(&img, &[("style", &[5.0]), ("progress", &[50.0]), ("wrap", &[w])], 0.0));
    assert!(c(0.0) < 0.6);
    assert!(c(1.0) > 0.99 && c(2.0) > 0.99);
}

#[test]
fn odd_sizes_and_values_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (9, 1), (1, 9)] {
        let img = Image { width: w, height: h, data: vec![[0.5, 0.5, 0.5, 1.0]; w * h] };
        for style in 0..STYLES.len() {
            for v in [f64::NAN, 1e30, -1e30] {
                let val = [v];
                let st = [style as f64];
                let mut set: Vec<(&str, &[f64])> = PARAMS
                    .iter()
                    .skip(1)
                    .filter(|d| !matches!(d.id, "style" | "center"))
                    .map(|d| (d.id, val.as_slice()))
                    .collect();
                set.push(("style", &st));
                set.push(("progress", &[50.0]));
                run(&img, &set, v);
            }
        }
    }
}
