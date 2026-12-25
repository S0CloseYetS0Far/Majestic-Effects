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

/// Left half mid grey, right half near white.
fn halves() -> Image {
    let mut img = Image::new(60, 30);
    for y in 0..30 {
        for x in 0..60 {
            let v = if x >= 30 { 0.98 } else { 0.5 };
            img.data[y * 60 + x] = [v, v, v, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Zebra");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 4 + 17 + 4 + 3 + 2);
}

#[test]
fn zebra_stripes_only_the_bright_side() {
    let img = halves();
    let o = run(&img, &[]);
    assert!((0..30).all(|y| (0..30).all(|x| o.data[y * 60 + x] == img.data[y * 60 + x])));
    let right: Vec<f32> = (30..60).map(|x| o.data[15 * 60 + x][0]).collect();
    assert!(right.contains(&0.0) && right.contains(&1.0), "black and white stripes");
    let hot = run(&img, &[("mode", &[2.0])]);
    assert_eq!(hot.data[15 * 60 + 45], [1.0, 0.0, 0.8, 1.0]);
}

#[test]
fn bad_colors_and_clamp() {
    assert!(is_bad([1.2, 0.5, 0.5], 0.8));
    assert!(is_bad([0.9, 0.0, 0.0], 0.8));
    assert!(!is_bad([0.6, 0.4, 0.3], 0.8));
    let c = clamp_chroma([1.0, 0.0, 0.0], 0.5);
    let chroma = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    assert!((chroma - 0.5).abs() < 1e-4 && c[0] > c[1]);
    assert_eq!(clamp_chroma([0.4, 0.4, 0.4], 0.1), [0.4, 0.4, 0.4]);
    // Alpha and transparent pixels are left alone.
    let img = Image { width: 1, height: 1, data: vec![[0.0; 4]] };
    assert_eq!(run(&img, &[("mode", &[4.0])]), img);
}

#[test]
fn contour_stripes_limits_scales_and_mix() {
    let mut ramp = Image::new(64, 4);
    for (i, p) in ramp.data.iter_mut().enumerate() {
        let v = (i % 64) as f32 / 63.0;
        *p = [v, v, v, 1.0];
    }
    let o = run(&ramp, &[("mode", &[5.0]), ("color", &[1.0, 1.0, 1.0, 1.0])]);
    let turns = (1..63).filter(|&x| (o.data[x][0] - o.data[x - 1][0]) * (o.data[x + 1][0] - o.data[x][0]) < 0.0).count();
    assert!((6..=8).contains(&turns), "four bands from black to white: {turns}");
    let c = run(&ramp, &[("mode", &[6.0]), ("color", &[1.0, 1.0, 1.0, 1.0])]);
    assert!(c.data.iter().any(|p| (p[0] - p[2]).abs() > 0.3));
    assert_ne!(run(&ramp, &[("mode", &[5.0]), ("phase", &[0.5])]), run(&ramp, &[("mode", &[5.0])]));
    let grey = halves();
    let low = run(&grey, &[("mode", &[3.0]), ("minLuma", &[60.0])]);
    assert_eq!(low.data[15 * 60 + 5], [0.0, 0.0, 1.0, 1.0]);
    let high = run(&grey, &[("mode", &[3.0]), ("maxLuma", &[60.0])]);
    assert_eq!(high.data[15 * 60 + 45], [1.0, 0.0, 0.8, 1.0]);
    let dim = run(&grey, &[("mode", &[4.0]), ("scaleLuma", &[50.0])]);
    assert!((dim.data[15 * 60 + 5][0] - 0.25).abs() < 1e-5);
    assert_eq!(run(&grey, &[("mixSource", &[100.0])]), grey);
    // Source Blur softens the hotspot mask's edge.
    let hard = run(&grey, &[("mode", &[2.0]), ("level", &[74.0])]);
    let soft = run(&grey, &[("mode", &[2.0]), ("level", &[60.0]), ("sourceBlur", &[20.0])]);
    assert_ne!(hard, soft);
}

#[test]
fn per_colour_phase_shifts_one_colour_only() {
    let card = halves();
    let a = run(&card, &[("mode", &[6.0])]);
    let b = run(&card, &[("mode", &[6.0]), ("phaseRed", &[0.5])]);
    assert!(a.data.iter().zip(&b.data).any(|(a, b)| (a[0] - b[0]).abs() > 0.1));
    assert!(a.data.iter().zip(&b.data).all(|(a, b)| a[1] == b[1] && a[2] == b[2]));
}

#[test]
fn matte_output_and_saturation() {
    let mut img = Image::new(8, 4);
    for (i, p) in img.data.iter_mut().enumerate() {
        *p = if i % 8 < 4 { [0.1, 0.1, 0.1, 1.0] } else { [1.0, 0.99, 0.98, 1.0] };
    }
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [8.0, 4.0], set);
        let mut o = img.clone();
        let mut frame = Frame { width: 8, height: 4, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let m = go(&[("mode", &[2.0]), ("output", &[1.0])]);
    assert_eq!((m.data[0], m.data[6]), ([0.0, 0.0, 0.0, 1.0], [1.0; 4]));
    for mode in 0..7 {
        let m = go(&[("mode", &[mode as f64]), ("output", &[1.0]), ("maxChroma", &[1.0])]);
        assert!(m.data.iter().all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 1.0), "{mode}");
    }
    let tinted: &[(&str, &[f64])] = &[("mode", &[5.0]), ("color", &[1.0, 0.2, 0.2, 1.0])];
    let grey = go(&[tinted, &[("saturation", &[0.0])]].concat());
    assert!(grey.data.iter().all(|p| (p[0] - p[1]).abs() < 1e-6));
    assert_ne!(grey, go(tinted));
}
