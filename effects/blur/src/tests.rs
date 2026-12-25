use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn detail(img: &Image, c: usize) -> f32 {
    let w = img.width;
    // Squared differences between neighbours along a row: a blur lowers them.
    (1..w).map(|x| (img.data[(img.height / 2) * w + x][c] - img.data[(img.height / 2) * w + x - 1][c]).powi(2)).sum()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Blur");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 36);
}

#[test]
fn zero_size_and_zero_mix_are_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("size", &[0.0])]), card);
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
    assert_eq!(run(&card, &[("mode", &[1.0]), ("red", &[0.0]), ("green", &[0.0]), ("blue", &[0.0])]), card);
}

#[test]
fn blur_softens_and_keeps_a_flat_picture_flat() {
    let card = test_card(false);
    let out = run(&card, &[("size", &[8.0])]);
    assert!(detail(&out, 0) < detail(&card, 0) * 0.7);
    let flat = Image { width: 50, height: 30, data: vec![[0.3, 0.5, 0.7, 1.0]; 1500] };
    let o = run(&flat, &[("size", &[20.0])]);
    assert!(o.data.iter().all(|p| (p[0] - 0.3).abs() < 1e-4 && (p[3] - 1.0).abs() < 1e-4), "repeat edges keep the border");
    // Aspect +100: only up and down, so a row stays as sharp.
    let a = run(&card, &[("size", &[8.0]), ("aspect", &[100.0])]);
    let b = run(&card, &[("size", &[8.0]), ("aspect", &[-100.0])]);
    assert!(detail(&a, 0) > detail(&b, 0));
}

#[test]
fn channels_blur_separately() {
    let card = test_card(false);
    let out = run(&card, &[("mode", &[1.0]), ("red", &[12.0]), ("green", &[0.0]), ("blue", &[0.0])]);
    assert!(detail(&out, 0) < detail(&card, 0) * 0.7);
    assert!((detail(&out, 1) - detail(&card, 1)).abs() < 1e-3, "green untouched");
}

#[test]
fn chroma_only_keeps_the_brightness() {
    let card = test_card(false);
    let out = run(&card, &[("mode", &[2.0]), ("size", &[12.0])]);
    let luma = |p: &[f32; 4]| LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2];
    let worst = out.data.iter().zip(&card.data).filter(|(a, _)| a.iter().all(|v| *v > 0.0)).map(|(a, b)| (luma(a) - luma(b)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.02, "{worst}");
    assert_ne!(out, card);
}

#[test]
fn soft_focus_keeps_detail_and_adds_a_halo() {
    // A thin white line on black.
    let mut img = Image::new(60, 20);
    for y in 0..20 {
        img.data[y * 60 + 30] = [1.0; 4];
        for x in 0..60 {
            img.data[y * 60 + x][3] = 1.0;
        }
    }
    let o = run(&img, &[("mode", &[3.0]), ("size", &[8.0])]);
    assert!(o.data[10 * 60 + 30][0] > 0.5, "detail kept: {}", o.data[10 * 60 + 30][0]);
    assert!(o.data[10 * 60 + 33][0] > 0.01, "halo");
    let none = run(&img, &[("mode", &[3.0]), ("size", &[8.0]), ("softAmount", &[0.0])]);
    assert_eq!(none, img);
}

#[test]
fn widths_filters_edges_and_luma_size() {
    let mut dot = Image::new(41, 41);
    dot.data[20 * 41 + 20] = [1.0; 4];
    // Width Y 0: only across.
    let o = run(&dot, &[("size", &[10.0]), ("widthY", &[0.0])]);
    assert!(o.data[20 * 41 + 24][3] > 0.001 && o.data[24 * 41 + 20][3] == 0.0);
    // A box is flat in the middle and ends sooner than a Gaussian of the same spread.
    let g = run(&dot, &[("size", &[10.0]), ("edges", &[0.0])]);
    let b = run(&dot, &[("size", &[10.0]), ("edges", &[0.0]), ("filter", &[2.0])]);
    assert!((b.data[20 * 41 + 24][3] - b.data[20 * 41 + 20][3]).abs() < 1e-6);
    assert!(g.data[20 * 41 + 24][3] < g.data[20 * 41 + 20][3] * 0.8);
    assert!(b.data[20 * 41 + 32][3] == 0.0 && g.data[20 * 41 + 32][3] > 0.0);
    // Mirrored and repeated edges keep a flat picture flat, with every filter.
    let flat = Image { width: 9, height: 7, data: vec![[0.3, 0.5, 0.7, 1.0]; 63] };
    for f in 0..3 {
        for e in 1..3 {
            let o = run(&flat, &[("size", &[30.0]), ("edges", &[e as f64]), ("filter", &[f as f64])]);
            assert!(o.data.iter().all(|p| (p[0] - 0.3).abs() < 1e-4 && (p[3] - 1.0).abs() < 1e-4), "{f} {e}");
        }
    }
    let card = test_card(false);
    assert_ne!(run(&card, &[("edges", &[2.0])]), run(&card, &[("edges", &[1.0])]));
    // Luma Size softens the brightness in Chroma Only.
    let mut stripes = Image::new(32, 8);
    for (i, p) in stripes.data.iter_mut().enumerate() {
        let v = if i % 32 % 8 < 4 { 0.2 } else { 0.8 };
        *p = [v, v, v, 1.0];
    }
    let sharp = run(&stripes, &[("mode", &[2.0])]);
    let soft = run(&stripes, &[("mode", &[2.0]), ("lumaSize", &[12.0])]);
    assert!(detail(&soft, 1) < detail(&sharp, 1) * 0.2);
}

#[test]
fn channel_scales_alpha_size_and_black_and_white() {
    let go = |set: &[(&str, &[f64])]| run(&test_card(false), set);
    let none = test_card(false);
    let red = go(&[("mode", &[1.0]), ("red", &[0.0]), ("blue", &[0.0]), ("scaleRed", &[0.0])]);
    assert!(red.data.iter().all(|p| p[0] == 0.0));
    let grey = go(&[("size", &[0.0]), ("output", &[1.0])]);
    assert!(grey.data.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    let alpha = go(&[("mode", &[1.0]), ("red", &[0.0]), ("blue", &[0.0]), ("edges", &[0.0]), ("alphaSize", &[20.0])]);
    assert!(alpha.data[0][3] < none.data[0][3]);
}

#[test]
fn channel_shifts_and_offsets() {
    let mut dot = Image::new(20, 10);
    dot.data[5 * 20 + 5] = [1.0; 4];
    let still: &[(&str, &[f64])] = &[("mode", &[1.0]), ("red", &[0.0]), ("blue", &[0.0])];
    assert_eq!(run(&dot, still), dot);
    let o = run(&dot, &[still, &[("shiftRedX", &[4.0]), ("shiftBlueY", &[2.0])]].concat());
    assert_eq!(o.data[5 * 20 + 9][0], 1.0);
    assert_eq!(o.data[5 * 20 + 9][3], 1.0, "moved light is covered");
    assert_eq!((o.data[5 * 20 + 5][0], o.data[5 * 20 + 5][1]), (0.0, 1.0));
    assert_eq!(o.data[7 * 20 + 5][2], 1.0);
    let grey = Image { width: 4, height: 4, data: vec![[0.5, 0.5, 0.5, 1.0]; 16] };
    let o = run(&grey, &[still, &[("offsetRed", &[100.0]), ("offsetBlue", &[-50.0])]].concat());
    assert_eq!(o.data[0], [1.0, 0.5, 0.25, 1.0]);
    let o = run(&Image::new(4, 4), &[still, &[("offsetAlpha", &[50.0])]].concat());
    assert_eq!(o.data[0][3], 0.5);
}
