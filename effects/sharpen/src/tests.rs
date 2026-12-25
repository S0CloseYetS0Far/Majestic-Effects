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

fn energy(img: &Image) -> f32 {
    let w = img.width;
    let y = img.height / 2;
    (1..w).map(|x| (img.data[y * w + x][0] - img.data[y * w + x - 1][0]).powi(2)).sum()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Sharpen");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 9 + 14 + 4 + 11);
}

#[test]
fn unsharp_mask_adds_contrast_at_edges_and_leaves_flat_areas() {
    let card = test_card(false);
    let out = run(&card, &[]);
    assert!(energy(&out) > energy(&card) * 1.2);
    let flat = Image { width: 40, height: 20, data: vec![[0.4, 0.4, 0.4, 1.0]; 800] };
    let o = run(&flat, &[("amount", &[300.0])]);
    assert!(o.data.iter().all(|p| (p[0] - 0.4).abs() < 1e-4));
    assert_eq!(run(&card, &[("amount", &[0.0])]), card);
}

#[test]
fn threshold_spares_small_differences() {
    let mut img = Image { width: 40, height: 20, data: vec![[0.5, 0.5, 0.5, 1.0]; 800] };
    img.data[10 * 40 + 20] = [0.52, 0.52, 0.52, 1.0];
    let o = run(&img, &[("amount", &[300.0]), ("threshold", &[5.0])]);
    assert!((o.data[10 * 40 + 20][0] - 0.52).abs() < 1e-4);
}

#[test]
fn median_removes_a_speck_but_keeps_an_edge() {
    let mut img = Image::new(30, 20);
    for y in 0..20 {
        for x in 0..30 {
            let v = if x >= 15 { 1.0 } else { 0.0 };
            img.data[y * 30 + x] = [v, v, v, 1.0];
        }
    }
    img.data[10 * 30 + 5] = [1.0, 1.0, 1.0, 1.0];
    for window in [0.0, 1.0] {
        let o = run(&img, &[("mode", &[1.0]), ("window", &[window])]);
        assert_eq!(o.data[10 * 30 + 5][0], 0.0, "speck gone");
        assert_eq!(o.data[10 * 30 + 14][0], 0.0);
        assert_eq!(o.data[10 * 30 + 15][0], 1.0, "edge kept");
    }
    // 5 x 5 removes a 2 x 2 speck too.
    let mut big = img.clone();
    for (y, x) in [(4, 4), (4, 5), (5, 4), (5, 5)] {
        big.data[y * 30 + x] = [1.0; 4];
    }
    let o = run(&big, &[("mode", &[1.0]), ("window", &[1.0])]);
    assert_eq!(o.data[4 * 30 + 4][0], 0.0);
}

#[test]
fn band_pass_is_grey_on_flat_and_marks_edges() {
    let flat = Image { width: 40, height: 20, data: vec![[0.7, 0.2, 0.1, 1.0]; 800] };
    let o = run(&flat, &[("mode", &[2.0])]);
    assert!(o.data.iter().all(|p| (p[0] - 0.5).abs() < 1e-3 && (p[1] - 0.5).abs() < 1e-3));
    let card = test_card(false);
    let b = run(&card, &[("mode", &[2.0])]);
    assert!(b.data.iter().any(|p| (p[0] - 0.5).abs() > 0.1 && p[3] > 0.5));
}

#[test]
fn detail_sizes_amounts_median_radius_and_colour_band() {
    let card = test_card(false);
    let base = run(&card, &[]);
    for id in ["tiny", "small", "medium", "large"] {
        assert_ne!(run(&card, &[(id, &[300.0])]), base, "{id}");
    }
    let no_red = run(&card, &[("redAmount", &[0.0])]);
    assert!(no_red.data.iter().zip(&card.data).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6));
    assert_ne!(no_red, card);
    assert_eq!(run(&card, &[("lumaAmount", &[0.0]), ("chromaAmount", &[0.0])]), card);
    // A 3 x 3 speck needs the free radius.
    let mut img = Image { width: 30, height: 20, data: vec![[0.0, 0.0, 0.0, 1.0]; 600] };
    for y in 8..11 {
        for x in 8..11 {
            img.data[y * 30 + x] = [1.0; 4];
        }
    }
    let o = run(&img, &[("mode", &[1.0]), ("window", &[2.0]), ("medianRadius", &[4.0])]);
    assert_eq!(o.data[9 * 30 + 9][0], 0.0);
    let each = run(&card, &[("mode", &[1.0]), ("medianBy", &[1.0])]);
    assert_ne!(each, run(&card, &[("mode", &[1.0])]));
    let band = run(&card, &[("mode", &[2.0]), ("bandColor", &[1.0])]);
    assert!(band.data.iter().any(|p| (p[0] - p[2]).abs() > 0.2));
    let dark = run(&card, &[("mode", &[2.0]), ("bandLevel", &[0.0])]);
    assert_eq!(dark.data[20 * 48 + 2][0], 0.0);
}

#[test]
fn median_sizes_per_channel() {
    // One speck in every channel.
    let mut img = Image { width: 15, height: 15, data: vec![[0.2, 0.2, 0.2, 1.0]; 225] };
    img.data[7 * 15 + 7] = [0.9, 0.9, 0.9, 1.0];
    let each: &[(&str, &[f64])] = &[("mode", &[1.0]), ("medianBy", &[1.0])];
    let plain = run(&img, each);
    let o = run(&img, &[each, &[("medianRed", &[0.0])]].concat());
    assert_eq!(o.data[7 * 15 + 7][0], 0.9, "red left alone");
    assert_eq!(o.data[7 * 15 + 7][1], plain.data[7 * 15 + 7][1]);
}

#[test]
fn grain_remove_smooths_noise_and_keeps_edges() {
    let (w, h) = (48, 24);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if x < 24 { 0.2 } else { 0.8 } + ((x * 7 + y * 13) % 5) as f32 * 0.02 - 0.04;
            img.data[y * w + x] = [v, v, v, 1.0];
        }
    }
    let go = |set: &[(&str, &[f64])]| run(&img, &[&[("mode", &[3.0][..]), ("grainLuma", &[100.0][..])], set].concat());
    let rough = |o: &Image, x0: usize| (x0..x0 + 8).map(|x| (o.data[12 * w + x + 1][0] - o.data[12 * w + x][0]).abs()).sum::<f32>();
    let o = go(&[]);
    assert!(rough(&o, 6) < rough(&img, 6) * 0.4, "{} {}", rough(&o, 6), rough(&img, 6));
    assert!(o.data[12 * w + 24][0] - o.data[12 * w + 23][0] > 0.45, "edge kept");
    assert!(rough(&go(&[("grainLuma", &[0.0])]), 6) > rough(&o, 6), "grey grain is brightness");
    let edges = go(&[("grainShow", &[1.0])]);
    assert!(edges.data[12 * w + 24][0] > 0.9 && edges.data[12 * w + 8][0] < 0.1);
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("mode", &[3.0]), ("grainWidth", &[100.0])]);
    }
}
