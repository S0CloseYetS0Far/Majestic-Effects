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

fn ramp() -> Image {
    let mut img = Image::new(101, 1);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = i as f32 / 100.0;
        *p = [v, v, v, 1.0];
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_ToneMap");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 4 + 4 * 4 + 4 * 4 + 9 + 9 + 4 + 13);
}

#[test]
fn duotone_maps_black_and_white_to_the_two_colours() {
    let out = run(&ramp(), &[("color1", &[1.0, 0.0, 0.0, 1.0]), ("color2", &[0.0, 0.0, 1.0, 1.0])]);
    assert!((out.data[0][0] - 1.0).abs() < 1e-3 && out.data[0][2] < 1e-3);
    assert!((out.data[100][2] - 1.0).abs() < 1e-3 && out.data[100][0] < 1e-3);
    // Halfway between.
    assert!((out.data[50][0] - 0.5).abs() < 0.02 && (out.data[50][2] - 0.5).abs() < 0.02);
}

#[test]
fn monochrome_keeps_black_and_white_and_tints_the_middle() {
    let out = run(&ramp(), &[("tones", &[0.0]), ("color2", &[1.0, 0.0, 0.0, 1.0])]);
    assert!(out.data[0][..3].iter().all(|v| v.abs() < 1e-3));
    assert!(out.data[100][..3].iter().all(|v| (v - 1.0).abs() < 1e-3));
    assert!(out.data[50][0] > 0.9 && out.data[50][1] < 0.1);
}

#[test]
fn quadtone_and_pseudo_colour_pass_through_every_stop() {
    let set = [("tones", &[3.0][..]), ("color1", &[1.0, 0.0, 0.0, 1.0]), ("color2", &[0.0, 1.0, 0.0, 1.0]), ("color3", &[0.0, 0.0, 1.0, 1.0]), ("color4", &[1.0, 1.0, 1.0, 1.0])];
    let mut img = Image::new(4, 1);
    for (i, v) in [0.0f32, 1.0 / 3.0, 2.0 / 3.0, 1.0].iter().enumerate() {
        img.data[i] = [*v, *v, *v, 1.0];
    }
    let out = run(&img, &set);
    assert!(out.data[1][1] > 0.98 && out.data[2][2] > 0.98, "{:?}", out.data);
    let p = run(&ramp(), &[("tones", &[4.0])]);
    assert!(p.data[0][2] > p.data[0][0] && p.data[100][0] > p.data[100][2], "blue to red");
}

#[test]
fn balance_and_contrast_shape_brightness() {
    assert!(shape(0.5, 50.0, 0.0) > 0.6);
    assert!(shape(0.5, -50.0, 0.0) < 0.4);
    assert!(shape(0.25, 0.0, 1.0) < 0.25 && shape(0.75, 0.0, 1.0) > 0.75);
    assert_eq!(shape(0.5, 0.0, 0.0), 0.5);
}

#[test]
fn mix_zero_and_alpha() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
    let out = run(&card, &[]);
    assert!(out.data.iter().zip(&card.data).all(|(a, b)| a[3] == b[3]));
}

#[test]
fn multitone_places_colours_and_softness_makes_bands() {
    let red = [1.0, 0.0, 0.0];
    let blue = [0.0, 0.0, 1.0];
    let st = [(0.8, blue), (0.2, red)];
    assert_eq!(placed(&st, 0.1, 1.0), red);
    assert_eq!(placed(&st, 0.9, 1.0), blue);
    let mid = placed(&st, 0.5, 1.0);
    assert!((mid[0] - 0.5).abs() < 1e-6 && (mid[2] - 0.5).abs() < 1e-6);
    // Hard bands: a step at the middle of the gap.
    assert_eq!(placed(&st, 0.45, 0.0), red);
    assert_eq!(placed(&st, 0.55, 0.0), blue);
}

#[test]
fn brightness_controls_pseudo_extras_and_source_colour() {
    let bw: [(&str, &[f64]); 2] = [("color1", &[0.0, 0.0, 0.0, 1.0]), ("color2", &[1.0, 1.0, 1.0, 1.0])];
    let go = |img: &Image, extra: &[(&'static str, &[f64])]| {
        let mut set = bw.to_vec();
        set.extend_from_slice(extra);
        run(img, &set)
    };
    let r = ramp();
    assert!(go(&r, &[("invert", &[1.0])]).data[0][0] > 0.99);
    assert!((go(&r, &[("threshold", &[20.0])]).data[20][0] - 0.5).abs() < 0.01);
    assert!((go(&r, &[("brightness", &[200.0])]).data[25][0] - 0.5).abs() < 0.01);
    let hard = go(&r, &[("softness", &[0.0])]);
    assert!(hard.data[40][0] < 1e-3 && hard.data[60][0] > 0.99);
    let red = Image { width: 1, height: 1, data: vec![[1.0, 0.0, 0.0, 1.0]] };
    assert!((go(&red, &[("weightR", &[100.0]), ("weightG", &[0.0]), ("weightB", &[0.0])]).data[0][0] - 1.0).abs() < 1e-3);
    let kept = go(&red, &[("keepColor", &[100.0])]).data[0];
    assert!(kept[0] > 0.9 && kept[1] < 0.05, "{kept:?}");
    let pseudo = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("tones", &[4.0])];
        set.extend_from_slice(extra);
        run(&r, &set)
    };
    let twice = pseudo(&[("cycles", &[2.0])]);
    assert!(twice.data[100][2] > twice.data[100][0] && twice.data[50][0] > twice.data[50][2]);
    assert_ne!(pseudo(&[("hueShift", &[90.0])]), pseudo(&[]));
}

#[test]
fn gap_softness_middle_places_unused_colors_and_source_shading() {
    let tri: &[(&str, &[f64])] = &[("tones", &[2.0]), ("color1", &[0.0, 0.0, 0.0, 1.0]), ("color2", &[1.0, 0.0, 0.0, 1.0]), ("color3", &[1.0, 1.0, 1.0, 1.0])];
    let go = |extra: &[(&'static str, &[f64])]| {
        let mut set = tri.to_vec();
        set.extend_from_slice(extra);
        run(&ramp(), &set)
    };
    let base = go(&[]);
    let hard = go(&[("soft12", &[0.0])]);
    assert!(hard.data[20][0] < 1e-3 && base.data[20][0] > 0.3);
    assert!((hard.data[75][1] - base.data[75][1]).abs() < 1e-3, "the other gap stays soft");
    assert!((go(&[("triAt2", &[20.0])]).data[20][0] - 1.0).abs() < 2e-3);
    let multi: &[(&str, &[f64])] = &[("tones", &[5.0])];
    let mut off = multi.to_vec();
    off.push(("use2", &[0.0]));
    assert_ne!(run(&ramp(), multi), run(&ramp(), &off));
    let shaded = run(&ramp(), &[("tones", &[4.0]), ("bySource", &[100.0])]);
    assert!(shaded.data[0][2] < 1e-3 && run(&ramp(), &[("tones", &[4.0])]).data[0][2] > 0.5);
}
