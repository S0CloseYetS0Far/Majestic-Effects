use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn coverage(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_SwishPan");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 21);
}

#[test]
fn easing_runs_from_0_to_1_with_matching_slopes() {
    for kind in 0..3 {
        assert_eq!(ease(kind, 0.0), 0.0);
        assert!((ease(kind, 1.0) - 1.0).abs() < 1e-6);
        for i in 1..20 {
            let p = i as f32 / 20.0;
            let num = (ease(kind, p + 1e-3) - ease(kind, p - 1e-3)) / 2e-3;
            assert!((num - speed(kind, p)).abs() < 1e-2, "{kind} {p}");
        }
    }
}

#[test]
fn it_slides_off_in_the_direction_and_is_exact_at_the_ends() {
    let white = Image { width: 100, height: 50, data: vec![[1.0; 4]; 5000] };
    assert_eq!(run(&white, &[("progress", &[0.0])]), white);
    assert!(run(&white, &[("progress", &[100.0])]).data.iter().all(|p| *p == [0.0; 4]));
    let mid = run(&white, &[("progress", &[50.0]), ("blur", &[0.0]), ("direction", &[90.0])]);
    // Direction 90° (right): half way through a whip it has moved half the width right.
    assert!(mid.data[25 * 100 + 10][3] < 0.01 && mid.data[25 * 100 + 90][3] > 0.99);
    assert!((coverage(&mid) - 0.5).abs() < 0.03);
    let card = test_card(false);
    let blurred = run(&card, &[("progress", &[30.0])]);
    assert!(blurred.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    let up = run(&white, &[("progress", &[50.0]), ("direction", &[0.0]), ("blur", &[0.0])]);
    assert!(up.data[5 * 100 + 50][3] > 0.99 && up.data[45 * 100 + 50][3] < 0.01, "moves up");
}

#[test]
fn angled_pans_blur_along_the_angle_and_match_the_box() {
    let white = Image { width: 100, height: 100, data: vec![[1.0; 4]; 10_000] };
    let o = run(&white, &[("progress", &[50.0]), ("direction", &[45.0])]);
    assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)));
    // Moving up and to the right: the bottom-left corner has emptied, the top-right not.
    assert!(o.data[95 * 100 + 5][3] < 0.2 && o.data[5 * 100 + 95][3] > 0.5);
    // The running-sum box keeps the light and spreads it the right way.
    let mut line = vec![[0.0f32; 4]; 50];
    line[20] = [1.0; 4];
    let mut out = vec![[0.0f32; 4]; 50];
    let mut sum = vec![[0.0f64; 4]; 51];
    box_line(&line, &mut out, &mut sum, 2.0, 12.0);
    let total: f32 = out.iter().map(|p| p[0]).sum();
    assert!((total - 1.0).abs() < 1e-4, "keeps the light: {total}");
    assert!(out[25][0] > 0.09 && out[19][0] == 0.0, "spread to the right");
}

#[test]
fn bounce_and_snap_end_exact_and_rgb_split_tears_colour() {
    for kind in [3, 4] {
        assert!(ease(kind, 0.0).abs() < 1e-6 && (ease(kind, 1.0) - 1.0).abs() < 1e-6);
    }
    assert!((0..100).any(|i| ease(3, i as f32 / 100.0) > 1.0), "bounce overshoots");
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let plain = go(&[("progress", &[30.0])]);
    let split = go(&[("progress", &[30.0]), ("rgbSplit", &[40.0])]);
    assert_ne!(plain, split);
    let turned = go(&[("progress", &[30.0]), ("rotate", &[45.0]), ("scale", &[200.0])]);
    assert_ne!(plain, turned);
}

/// The running-sum streak gives what averaging many samples along it gives.
#[test]
fn angled_streak_matches_brute_force() {
    let (w, h) = (48, 40);
    let smooth = |x: f32, y: f32| {
        let v = 0.5 + 0.25 * (x * 0.21).sin() + 0.25 * (y * 0.17).cos();
        [v, 1.0 - v, 0.5, 1.0]
    };
    for along in [[0.8, -0.6], [0.6, 0.8], [1.0, 0.0]] {
        let mut out = vec![[0.0f32; 4]; w * h];
        streak(&mut out, w, h, along, 30.0, smooth);
        for (i, g) in out.iter().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            for c in 0..3 {
                let want = (0..300).map(|k| (k as f32 + 0.5) / 10.0 - 15.0).map(|t| smooth(x - along[0] * t, y - along[1] * t)[c]).sum::<f32>() / 300.0;
                assert!((g[c] - want).abs() < 0.02, "{along:?} pixel {i}: {} is not {want}", g[c]);
            }
        }
    }
}

#[test]
fn colour_blurs_and_offset_darks() {
    let card = test_card(false);
    let base = run(&card, &[("progress", &[30.0])]);
    assert!(run(&card, &[("progress", &[30.0]), ("redBlur", &[0.0])]) != base);
    let black = Image { width: 40, height: 20, data: vec![[0.0, 0.0, 0.0, 1.0]; 800] };
    let lifted = run(&black, &[("progress", &[50.0]), ("blur", &[0.0]), ("offsetDarks", &[20.0]), ("edges", &[1.0])]);
    assert!(lifted.data[10 * 40 + 20][0] > 0.05);
}

#[test]
fn whip_on_edges_blur_angle_brightness_and_slow_ends_work() {
    let white = Image { width: 100, height: 50, data: vec![[1.0; 4]; 5000] };
    let on: &[f64] = &[1.0];
    assert!(run(&white, &[("transition", on), ("progress", &[0.0])]).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(run(&white, &[("transition", on), ("progress", &[100.0])]), white);
    let still: &[f64] = &[0.0];
    let at = |set: &[(&str, &[f64])]| {
        let mut all = vec![("progress", &[40.0][..]), ("blur", still), ("direction", &[90.0][..])];
        all.extend_from_slice(set);
        run(&white, &all)
    };
    // Repeated edges fill what the pan uncovers.
    assert!(coverage(&at(&[])) < 0.8);
    for w in [1.0, 2.0] {
        assert!(coverage(&at(&[("edges", &[w])])) > 0.99);
    }
    // Slow ends hold the layer back early on.
    assert!(coverage(&at(&[("slowIn", &[100.0])])) > coverage(&at(&[])) + 0.01);
    // A blur turned across a sideways pan smears the top and bottom edges, not the leading one.
    let across = run(&white, &[("progress", &[50.0]), ("direction", &[90.0]), ("blurAngle", &[90.0]), ("blur", &[20.0])]);
    assert!(across.data[2 * 100 + 90][3] < 0.9 && across.data[25 * 100 + 90][3] > 0.99);
    assert!(across.data[25 * 100 + 45][3] < 0.01);
    let bright = at(&[("brightness", &[200.0])]);
    assert!(bright.data[25 * 100 + 90][0] > 1.5);
    // Center changes where a turn pivots.
    let turned: &[f64] = &[90.0];
    assert!(at(&[("rotate", turned)]) != at(&[("rotate", turned), ("center", &[0.0, 0.0])]));
}

#[test]
fn odd_sizes_and_values_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (9, 1), (1, 9)] {
        let img = Image { width: w, height: h, data: vec![[0.5, 0.5, 0.5, 1.0]; w * h] };
        for v in [f64::NAN, 1e30, -1e30] {
            let val = [v];
            let mut set: Vec<(&str, &[f64])> = PARAMS.iter().skip(1).filter(|d| d.id != "center").map(|d| (d.id, val.as_slice())).collect();
            set.push(("progress", &[50.0]));
            run(&img, &set);
            run(&img, &[("progress", &[50.0]), ("edges", &[2.0]), ("blur", &val), ("blurAngle", &val)]);
        }
    }
}

#[test]
fn blur_bias_moves_the_streak() {
    let go = |bias: f64| {
        let img = majestic_core::testing::test_card(false);
        let flat = majestic_core::params::with(PARAMS, [img.width as f64, img.height as f64], &[("progress", &[40.0]), ("blurBias", &[bias])]);
        let mut o = img.clone();
        let mut f = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut f, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    assert!(go(0.0) != go(50.0) && go(100.0) != go(50.0));
}
