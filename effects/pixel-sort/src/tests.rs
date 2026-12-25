use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn g(v: f32) -> Px {
    [v, v, v, 1.0]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PixelSort");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 12 + 4 + 2);
}

#[test]
fn runs_inside_the_range_sort_and_the_rest_stays() {
    let mut line = vec![g(0.1), g(0.7), g(0.3), g(0.5), g(0.95), g(0.6), g(0.4)];
    sort_line(&mut line, 0.25, 0.8, 0, 0, false);
    let v: Vec<f32> = line.iter().map(|p| p[0]).collect();
    assert_eq!(v, vec![0.1, 0.3, 0.5, 0.7, 0.95, 0.4, 0.6]);
    let mut line = vec![g(0.3), g(0.5), g(0.4)];
    sort_line(&mut line, 0.0, 1.0, 0, 0, true);
    assert_eq!(line.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0.5, 0.4, 0.3]);
}

#[test]
fn max_length_cuts_runs() {
    let mut line = vec![g(0.5), g(0.4), g(0.3), g(0.2)];
    sort_line(&mut line, 0.0, 1.0, 0, 2, false);
    assert_eq!(line.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0.4, 0.5, 0.2, 0.3]);
}

#[test]
fn hue_and_saturation_keys() {
    assert!(key(&[1.0, 0.0, 0.0, 1.0], 1) < key(&[0.0, 1.0, 0.0, 1.0], 1));
    assert!(key(&[0.0, 1.0, 0.0, 1.0], 1) < key(&[0.0, 0.0, 1.0, 1.0], 1));
    assert_eq!(key(&[0.5, 0.5, 0.5, 1.0], 2), 0.0);
    assert!((key(&[1.0, 0.0, 0.0, 1.0], 2) - 1.0).abs() < 1e-6);
}

#[test]
fn the_picture_keeps_its_pixels() {
    // A noisy picture (the test card is mostly sorted already).
    let mut card = Image::new(40, 30);
    for (i, p) in card.data.iter_mut().enumerate() {
        let v = ((i as f32 * 0.618).fract() * 0.9 + 0.05).min(1.0);
        *p = [v, (v * 7.0).fract(), 0.3, 1.0];
    }
    for dir in 0..4 {
        let out = run(&card, &[("direction", &[dir as f64]), ("lower", &[0.0]), ("upper", &[100.0])]);
        // Sorting only moves pixels: each row (or column) has the same total.
        let sum = |i: &Image| i.data.iter().map(|p| p[0] as f64).sum::<f64>();
        assert!((sum(&out) - sum(&card)).abs() < 1e-3, "dir {dir}");
        assert_ne!(out, card, "dir {dir}");
    }
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
}

fn noisy() -> Image {
    let mut img = Image::new(40, 30);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = (i as f32 * 0.618).fract() * 0.9 + 0.05;
        *p = [v, (v * 7.0).fract(), 0.3, 1.0];
    }
    img
}

#[test]
fn radial_circular_and_angled_lines_only_move_pixels() {
    let card = noisy();
    let all: &[(&str, &[f64])] = &[("lower", &[0.0]), ("upper", &[100.0])];
    let reds = |i: &Image| {
        let mut v: Vec<u32> = i.data.iter().map(|p| p[0].to_bits()).collect();
        v.sort_unstable();
        v
    };
    let mut seen = vec![run(&card, all)];
    for extra in [("lines", 1.0), ("lines", 2.0), ("sortAngle", 30.0)] {
        let o = run(&card, &[all, &[(extra.0, &[extra.1])]].concat());
        assert_eq!(reds(&o), reds(&card), "{extra:?}");
        assert!(!seen.contains(&o) && o != card, "{extra:?}");
        seen.push(o);
    }
    // Inner Radius and Degrees keep the rest.
    let o = run(&card, &[all, &[("lines", &[2.0]), ("inner", &[60.0])]].concat());
    assert_eq!(o.data[15 * 40 + 20], card.data[15 * 40 + 20]);
    let o = run(&card, &[all, &[("lines", &[1.0]), ("degrees", &[90.0])]].concat());
    assert_eq!(o.data[5 * 40 + 5], card.data[5 * 40 + 5]);
    assert_ne!(o, card);
}

#[test]
fn range_restarts_soften_and_keys() {
    let card = noisy();
    let base = run(&card, &[]);
    for extra in [("range", 1.0), ("restarts", 300.0), ("soften", 10.0), ("key", 3.0), ("key", 4.0), ("key", 6.0), ("key", 7.0), ("key", 8.0)] {
        assert_ne!(run(&card, &[(extra.0, &[extra.1])]), base, "{extra:?}");
    }
    assert_ne!(run(&card, &[("restarts", &[300.0])]), run(&card, &[("restarts", &[300.0]), ("seed", &[4.0])]));
    for (w, h) in [(1, 1), (1, 9), (9, 1)] {
        let img = Image { width: w, height: h, data: vec![[0.5; 4]; w * h] };
        for lines in 0..3 {
            run(&img, &[("lines", &[lines as f64]), ("sortAngle", &[45.0]), ("center", &[1e30, f64::NAN])]);
        }
    }
}

#[test]
fn vary_start_leaves_more_of_the_picture_alone() {
    let card = noisy();
    let changed = |v: f64| {
        let out = run(&card, &[("lines", &[1.0]), ("lower", &[0.0]), ("upper", &[100.0]), ("vary", &[v])]);
        card.data.iter().zip(&out.data).filter(|(a, b)| a != b).count()
    };
    assert!(changed(80.0) < changed(0.0));
}

#[test]
fn ray_thickness_and_length() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], &[&[("lower", &[0.0][..]), ("upper", &[100.0][..])], set].concat());
        let mut out = card.clone();
        let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        out
    };
    for lines in [1.0, 2.0] {
        let thin = go(&[("lines", &[lines])]);
        assert_eq!(go(&[("lines", &[lines]), ("thickness", &[1.0])]), thin);
        assert_ne!(go(&[("lines", &[lines]), ("thickness", &[6.0])]), thin);
    }
    // Rays end a quarter of the height out: the corners stay.
    let short = go(&[("lines", &[1.0]), ("rayLength", &[25.0])]);
    assert_eq!(short.data[0], card.data[0]);
    assert_ne!(short, card);
}
