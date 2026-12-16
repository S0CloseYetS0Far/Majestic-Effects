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

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PaintStyle");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 10 + 2 * 4);
}

#[test]
fn box_means_match_a_direct_average() {
    let (w, h) = (9, 7);
    let c: Vec<[f32; 3]> = (0..w * h).map(|i| [(i as f32 * 0.37).fract(), 0.5, 0.1]).collect();
    let m = box_means(&c, w, h, 3);
    let direct: f32 = (0..3).flat_map(|dy| (0..3).map(move |dx| (2 + dx, 1 + dy))).map(|(x, y)| c[y * w + x][0]).sum::<f32>() / 9.0;
    assert!((m[w + 2][0] - direct).abs() < 1e-5);
}

#[test]
fn oil_keeps_edges_and_smooths_noise() {
    // Black left, white right, with noise: Kuwahara flattens the noise but keeps the step.
    let (w, h) = (40, 20);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let base = if x >= 20 { 0.9 } else { 0.1 };
            let n = ((x * 7 + y * 13) % 5) as f32 * 0.02 - 0.04;
            img.data[y * w + x] = [base + n, base + n, base + n, 1.0];
        }
    }
    let o = run(&img, &[("radius", &[3.0])]);
    assert!(o.data[10 * w + 18][0] < 0.2 && o.data[10 * w + 21][0] > 0.8, "edge kept");
    let spread = |img: &Image, x0: usize| {
        let v: Vec<f32> = (x0..x0 + 8).map(|x| img.data[10 * w + x][0]).collect();
        v.iter().cloned().fold(0.0f32, f32::max) - v.iter().cloned().fold(1.0f32, f32::min)
    };
    assert!(spread(&o, 4) < spread(&img, 4), "noise smoothed");
}

#[test]
fn every_style_renders_and_mix_zero_is_the_identity() {
    let card = test_card(false);
    for (mode, name) in MODES.iter().enumerate() {
        let o = run(&card, &[("mode", &[mode as f64])]);
        assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        assert_ne!(o, card, "{name}");
        assert!(o.data.iter().zip(&card.data).all(|(a, b)| a[3] == b[3]));
    }
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
}

#[test]
fn crosshatch_grows_with_darkness() {
    let ink_share = |v: f32| {
        let img = Image { width: 60, height: 60, data: vec![[v, v, v, 1.0]; 3600] };
        let o = run(&img, &[("mode", &[2.0])]);
        o.data.iter().filter(|p| p[0] < 0.5).count()
    };
    assert_eq!(ink_share(0.95), 0, "white paper");
    assert!(ink_share(0.6) < ink_share(0.3) && ink_share(0.3) < ink_share(0.05));
}

#[test]
fn brush_strokes_paint_and_outlines_thicken() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let b = go(&[("mode", &[5.0]), ("radius", &[2.0]), ("strokeLength", &[6.0])]);
    assert_ne!(b, card);
    assert!(b.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    let ink = |img: &Image| img.data.iter().filter(|p| p[0] < 0.08 && p[1] < 0.08).count();
    let thin = go(&[("mode", &[1.0])]);
    let thick = go(&[("mode", &[1.0]), ("outline", &[2.0])]);
    assert!(ink(&thick) > ink(&thin), "{} vs {}", ink(&thick), ink(&thin));
}
