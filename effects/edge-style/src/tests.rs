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

/// Black left half, white right half.
fn step() -> Image {
    let mut img = Image::new(40, 20);
    for y in 0..20 {
        for x in 0..40 {
            let v = if x >= 20 { 1.0 } else { 0.0 };
            img.data[y * 40 + x] = [v, v, v, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_EdgeStyle");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 59);
}

#[test]
fn edges_light_up_only_at_the_step() {
    let out = run(&step(), &[("width", &[0.0])]);
    assert!(out.data[10 * 40 + 19][0] > 0.4 && out.data[10 * 40 + 20][0] > 0.4);
    assert!(out.data[10 * 40 + 5][0] < 1e-4 && out.data[10 * 40 + 35][0] < 1e-4);
    let sk = run(&step(), &[("width", &[0.0]), ("mode", &[4.0])]);
    assert!(sk.data[10 * 40 + 5][0] > 0.99 && sk.data[10 * 40 + 19][0] < 0.6, "dark line on paper");
}

#[test]
fn emboss_lights_the_slope_facing_the_light() {
    // Light from the right (90°): the step rises towards the right, so it faces the light.
    let lit = run(&step(), &[("width", &[0.0]), ("mode", &[2.0]), ("light", &[90.0])]);
    let dark = run(&step(), &[("width", &[0.0]), ("mode", &[2.0]), ("light", &[270.0])]);
    assert!(lit.data[10 * 40 + 20][0] > 0.6 && dark.data[10 * 40 + 20][0] < 0.4);
    // Flat areas are mid grey.
    assert!((lit.data[10 * 40 + 5][0] - 0.5).abs() < 1e-4);
}

#[test]
fn colored_edges_keep_the_picture_away_from_edges() {
    let card = test_card(false);
    let out = run(&card, &[("mode", &[1.0])]);
    assert!(out.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
    let s = step();
    let o = run(&s, &[("mode", &[1.0]), ("width", &[0.0])]);
    assert_eq!(o.data[10 * 40 + 5], s.data[10 * 40 + 5]);
}

#[test]
fn edges_in_direction_and_double_edges() {
    // A vertical step: with the light across it (90°) the edge shows, along it (0°) it doesn't.
    let across = run(&step(), &[("width", &[0.0]), ("mode", &[5.0]), ("light", &[90.0])]);
    let along = run(&step(), &[("width", &[0.0]), ("mode", &[5.0]), ("light", &[0.0])]);
    assert!(across.data[10 * 40 + 20][0] > 0.4 && along.data[10 * 40 + 20][0] < 1e-4);
    // Double: two lines either side of the step, a gap on it.
    let d = run(&step(), &[("width", &[0.0]), ("mode", &[6.0])]);
    let row: Vec<f32> = (16..24).map(|x| d.data[10 * 40 + x][0]).collect();
    assert!(row.iter().filter(|v| **v > 0.2).count() >= 2, "{row:?}");
}

#[test]
fn glass_and_distort_shift_the_picture_by_its_slope() {
    let card = majestic_core::testing::test_card(false);
    for mode in [7.0, 8.0] {
        let o = run(&card, &[("mode", &[mode]), ("strength", &[300.0])]);
        assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        assert_ne!(o, card);
    }
    // A flat picture has no slope: nothing moves.
    let flat = Image { width: 20, height: 10, data: vec![[0.3, 0.3, 0.3, 1.0]; 200] };
    let o = run(&flat, &[("mode", &[8.0])]);
    assert!(o.data.iter().all(|p| (p[0] - 0.3).abs() < 1e-5));
}

#[test]
fn pencil_strokes_and_shiny_emboss() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])], t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    let pencil = go(&[("mode", &[9.0])], 0.0);
    // Mostly paper, with some darker strokes.
    let dark = pencil.data.iter().filter(|p| p[0] < 0.6).count();
    assert!(dark > 0 && dark < pencil.data.len() / 2, "{dark}");
    assert_eq!(go(&[("mode", &[9.0])], 0.0), go(&[("mode", &[9.0])], 0.5), "still without Jitter");
    assert_ne!(go(&[("mode", &[9.0]), ("jitter", &[1.0])], 0.0), go(&[("mode", &[9.0]), ("jitter", &[1.0])], 0.5));
    let shiny = go(&[("mode", &[10.0]), ("strength", &[300.0])], 0.0);
    assert!(shiny.data.iter().any(|p| p[0] > 0.95) && shiny.data.iter().all(|p| p[0].is_finite()));
}

#[test]
fn sobel_all_matches_sobel() {
    let (w, h) = (13usize, 9usize);
    let l: Vec<f32> = (0..w * h).map(|i| ((i * 37) % 17) as f32 / 16.0).collect();
    let all = sobel_all(&l, w, h, 1.0);
    for y in 0..h {
        for x in 0..w {
            let g = sobel(&l, w, h, x, y);
            let a = all[y * w + x];
            assert!((g[0] - a[0]).abs() < 1e-6 && (g[1] - a[1]).abs() < 1e-6, "{x},{y}");
        }
    }
}

#[test]
fn edge_types_threshold_one_way_and_colorize() {
    // A step from red to a green of the same luma: only colour edges see it.
    let mut img = Image::new(40, 20);
    for y in 0..20 {
        for x in 0..40 {
            img.data[y * 40 + x] = if x >= 20 { [0.0, 0.2126 / 0.7152, 0.0, 1.0] } else { [1.0, 0.0, 0.0, 1.0] };
        }
    }
    let at = |o: &Image, x: usize| o.data[10 * 40 + x];
    let lum = run(&img, &[("width", &[0.0])]);
    assert!(at(&lum, 20)[0] < 1e-3);
    for kind in [1.0, 2.0] {
        let o = run(&img, &[("width", &[0.0]), ("edgeType", &[kind])]);
        assert!(at(&o, 20)[0] > 0.3 && at(&o, 20)[2] < 1e-3, "{:?}", at(&o, 20));
    }
    assert!(at(&run(&step(), &[("width", &[0.0]), ("threshold", &[100.0])]), 20)[0] < 1e-4);
    let one = |light: f64| run(&step(), &[("width", &[0.0]), ("mode", &[5.0]), ("oneWay", &[1.0]), ("light", &[light])]);
    assert!(at(&one(90.0), 20)[0] > 0.4 && at(&one(270.0), 20)[0] < 1e-4);
    // Dark to light towards the right: the edge faces left.
    let c = run(&step(), &[("width", &[0.0]), ("mode", &[11.0])]);
    assert!(at(&c, 20)[0] > 0.4 && at(&c, 20)[2] < 1e-3, "left colour: {:?}", at(&c, 20));
    let turned = run(&step(), &[("width", &[0.0]), ("mode", &[11.0]), ("turnColors", &[180.0])]);
    assert!(at(&turned, 20)[2] > 0.4, "right colour: {:?}", at(&turned, 20));
}

#[test]
fn light_color_distort_dispersion_wrap_and_seed() {
    let card = test_card(false);
    let red = run(&step(), &[("width", &[0.0]), ("mode", &[2.0]), ("light", &[90.0]), ("lightColor", &[1.0, 0.0, 0.0, 1.0])]);
    let p = red.data[10 * 40 + 20];
    assert!(p[0] > 0.6 && (p[1] - 0.5).abs() < 1e-4, "{p:?}");
    let glass: &[(&str, &[f64])] = &[("mode", &[8.0]), ("strength", &[300.0])];
    let plain = run(&card, glass);
    assert_eq!(run(&card, &[glass, &[("distort", &[0.0])]].concat()).data[500], card.data[500]);
    for extra in [("dispersion", 100.0), ("wrap", 1.0), ("wrap", 2.0), ("distort", 400.0)] {
        let o = run(&card, &[glass, &[(extra.0, &[extra.1])]].concat());
        assert_ne!(o, plain, "{extra:?}");
    }
    assert_ne!(run(&card, &[("mode", &[9.0])]), run(&card, &[("mode", &[9.0]), ("seed", &[5.0])]));
}

#[test]
fn colour_weights_tint_the_edges() {
    let out = run(&step(), &[("redWeight", &[0.0])]);
    assert!(out.data.iter().all(|p| p[0] == 0.0) && out.data.iter().any(|p| p[1] > 0.1));
    let grey = run(&step(), &[("redWeight", &[0.0]), ("saturation", &[0.0])]);
    assert!(grey.data.iter().all(|p| (p[0] - p[1]).abs() < 1e-6));
}

#[test]
fn second_width_and_offset_color() {
    let base: &[(&str, &[f64])] = &[("width", &[0.0]), ("mode", &[6.0])];
    let lit = |o: &Image| (0..40).filter(|x| o.data[10 * 40 + x][0] > 0.02).count();
    let plain = run(&step(), base);
    assert!(lit(&run(&step(), &[base, &[("doubleWidth", &[3.0])]].concat())) > lit(&plain));
    for mode in [0.0, 2.0] {
        let o = run(&step(), &[("width", &[0.0]), ("mode", &[mode]), ("offsetColor", &[0.25, 0.0, 0.0, 1.0])]);
        let p = run(&step(), &[("width", &[0.0]), ("mode", &[mode])]);
        let i = 10 * 40 + 5;
        assert!((o.data[i][0] - p.data[i][0] - 0.25).abs() < 1e-5 && o.data[i][1] == p.data[i][1]);
    }
}
