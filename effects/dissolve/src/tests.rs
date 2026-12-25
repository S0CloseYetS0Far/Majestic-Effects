use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.4).unwrap();
    out
}

fn alpha(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Dissolve");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 42);
}

#[test]
fn every_style_is_exact_at_both_ends_and_goes_away_in_between() {
    let card = test_card(false);
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    for (style, name) in STYLES.iter().enumerate() {
        let st = [style as f64];
        assert_eq!(run(&opaque, &[("style", &st), ("progress", &[0.0])]), opaque, "{}", name);
        let gone = run(&opaque, &[("style", &st), ("progress", &[100.0])]);
        assert!(gone.data.iter().all(|p| *p == [0.0; 4]), "{}", name);
        let mid = run(&opaque, &[("style", &st), ("progress", &[50.0])]);
        let a = alpha(&mid);
        assert!(a > 0.05 && a < 0.95, "{}: {a}", name);
        assert!(mid.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        // Later means less.
        let late = run(&opaque, &[("style", &st), ("progress", &[85.0])]);
        assert!(alpha(&late) < a + 1e-4, "{}", name);
    }
}

#[test]
fn luma_takes_the_darks_first() {
    let mut img = Image::new(2, 1);
    img.data = vec![[0.1, 0.1, 0.1, 1.0], [0.9, 0.9, 0.9, 1.0]];
    let o = run(&img, &[("style", &[2.0]), ("progress", &[50.0]), ("softness", &[0.0])]);
    assert_eq!(o.data[0][3], 0.0);
    assert_eq!(o.data[1][3], 1.0);
    let o = run(&img, &[("style", &[2.0]), ("progress", &[50.0]), ("softness", &[0.0]), ("lumaOrder", &[1.0])]);
    assert_eq!(o.data[0][3], 1.0);
    assert_eq!(o.data[1][3], 0.0);
}

#[test]
fn fade_runs_from_one_to_zero() {
    assert_eq!(fade(0.0), 1.0);
    assert_eq!(fade(0.25), 1.0);
    assert!(fade(0.6) < 1.0 && fade(0.6) > 0.0);
    assert_eq!(fade(1.0), 0.0);
}

/// Opaque test card with fine detail.
fn solid() -> Image {
    let card = test_card(false);
    let data = card.data.iter().enumerate().map(|(i, p)| {
        let n = unit(hash2(i as u32, 3, 9)) * 0.5;
        [p[0] * 0.5 + n, p[1] * 0.5 + n * 0.5, p[2] * 0.5 + unit(hash2(i as u32, 4, 9)) * 0.5, 1.0]
    });
    Image { width: card.width, height: card.height, data: data.collect() }
}

fn mid(style: f64, extra: &[(&str, &[f64])]) -> Image {
    let st = [style];
    let mut set: Vec<(&str, &[f64])> = vec![("style", &st), ("progress", &[50.0])];
    set.extend_from_slice(extra);
    run(&solid(), &set)
}

#[test]
fn dissolve_on_reverses_and_slow_ends_hold_back() {
    let img = solid();
    let on: &[f64] = &[1.0];
    assert!(run(&img, &[("direction", on), ("progress", &[0.0])]).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(run(&img, &[("direction", on), ("progress", &[100.0])]), img);
    let a = |set: &[(&str, &[f64])]| alpha(&run(&img, set));
    assert!(a(&[("style", &[0.0]), ("progress", &[25.0]), ("slowIn", &[100.0])]) > a(&[("style", &[0.0]), ("progress", &[25.0])]) + 0.05);
    assert!(a(&[("style", &[0.0]), ("progress", &[75.0]), ("slowOut", &[100.0])]) < a(&[("style", &[0.0]), ("progress", &[75.0])]) - 0.05);
    // A faster fade leaves the picture whole for longer.
    assert_eq!(a(&[("style", &[6.0]), ("progress", &[40.0]), ("fadeSpeed", &[5.0])]), 1.0);
    assert!(a(&[("style", &[6.0]), ("progress", &[40.0])]) < 0.99);
}

#[test]
fn every_style_setting_changes_its_style() {
    let cases: &[(f64, &str, f64)] = &[
        (1.0, "height", 0.0),
        (2.0, "lumaSmooth", 6.0),
        (3.0, "height", 400.0),
        (3.0, "frequency", 4.0),
        (4.0, "motionSpeed", 0.3),
        (5.0, "height", 300.0),
        (5.0, "pixelWipe", 50.0),
        (6.0, "wrap", 0.0),
        (6.0, "angle", 45.0),
        (6.0, "frequency", 3.0),
        (6.0, "motionSpeed", 3.0),
        (7.0, "amount", 150.0),
        (8.0, "height", 40.0),
        (9.0, "angle", 90.0),
        (10.0, "shakeBlur", 100.0),
        (10.0, "shakeSplit", 80.0),
        (11.0, "height", 250.0),
        (12.0, "angle", 30.0),
        (12.0, "angle", 90.0),
        (12.0, "sortShape", 1.0),
        (12.0, "sortShape", 2.0),
        (12.0, "sortBy", 1.0),
        (12.0, "sortOrder", 1.0),
        (13.0, "damageExtras", 0.0),
        (14.0, "height", 300.0),
        (16.0, "height", 0.0),
        (17.0, "filmGamma", 4.0),
        (1.0, "blurFilter", 2.0),
        (6.0, "waveDisplace", 0.0),
        (7.0, "vortexRotate", 90.0),
        (8.0, "puddleInner", 30.0),
        (8.0, "puddleOuter", 30.0),
        (10.0, "shakeZoom", 50.0),
        (10.0, "shakeTilt", 45.0),
        (12.0, "sortBy", 3.0),
        (12.0, "sortBy", 6.0),
        (12.0, "sortLength", 4.0),
    ];
    for &(style, id, v) in cases {
        let val = [v];
        let small: &[f64] = &[16.0];
        let changed = mid(style, &[("amount", small), (id, &val)]);
        assert!(changed != mid(style, &[("amount", small)]), "{id} {v} does nothing in {}", STYLES[style as usize]);
        assert!(changed.data.iter().all(|p| p.iter().all(|c| c.is_finite())), "{id}");
    }
}

#[test]
fn wrap_no_leaves_holes_and_the_others_do_not() {
    let shaken = |w: f64| alpha(&run(&solid(), &[("style", &[10.0]), ("progress", &[20.0]), ("amount", &[200.0]), ("wrap", &[w])]));
    assert!(shaken(0.0) < 0.99);
    assert!((1..4).all(|w| shaken(f64::from(w)) > 0.9999));
}

#[test]
fn ray_and_circle_sorts_can_be_limited() {
    for shape in [1.0, 2.0] {
        let sort = |id: &str, v: f64| run(&solid(), &[("style", &[12.0]), ("progress", &[20.0]), ("sortShape", &[shape]), (id, &[v])]);
        let all = sort("sortSweep", 360.0);
        assert!(sort("sortInner", 25.0) != all);
        assert!(sort("sortSweep", 90.0) != all);
    }
}

#[test]
fn sorting_keeps_every_pixel() {
    let img = solid();
    let total = |i: &Image| i.data.iter().map(|p| f64::from(p[0])).sum::<f64>();
    for (shape, angle) in [(0.0, 30.0), (0.0, 135.0), (1.0, 0.0), (2.0, 0.0)] {
        let o = run(&img, &[("style", &[12.0]), ("progress", &[20.0]), ("sortShape", &[shape]), ("angle", &[angle])]);
        assert!((total(&o) - total(&img)).abs() < total(&img) * 1e-4, "{shape} {angle}");
    }
}

#[test]
fn odd_sizes_and_values_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (7, 1), (1, 7)] {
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
                run(&img, &set);
            }
        }
    }
}

#[test]
fn pixelate_wipe_sweeps_along_the_angle() {
    let set = |p: f64| run(&solid(), &[("style", &[5.0]), ("pixelWipe", &[30.0]), ("amount", &[8.0]), ("angle", &[90.0]), ("progress", &[p])]);
    assert_eq!(set(0.0), solid());
    assert!(set(100.0).data.iter().all(|p| *p == [0.0; 4]));
    let half = set(50.0);
    let w = half.width;
    // Angle 90°: the left goes first, the right is still untouched.
    assert_eq!(half.data[w * 5][3], 0.0);
    assert_eq!(half.data[w * 6 - 1], solid().data[w * 6 - 1]);
}

#[test]
fn damage_sub_controls() {
    let card = test_card(false);
    let go = |extra: &[(&str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("style", &[13.0]), ("progress", &[50.0]), ("damageExtras", &[100.0]), ("amount", &[8.0])];
        set.extend_from_slice(extra);
        let flat = majestic_core::params::with(PARAMS, [card.width as f64, card.height as f64], &set);
        let mut o = card.clone();
        let mut f = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut f, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let plain = go(&[]);
    for id in ["damageInvert", "damagePixelate", "damageSplit", "damageNoise"] {
        assert_ne!(go(&[(id, &[0.0])]), plain, "{id}");
    }
    assert_ne!(go(&[("damageShift", &[0.0])]), plain);
    assert_ne!(go(&[("damageFlow", &[100.0])]), plain);
}
