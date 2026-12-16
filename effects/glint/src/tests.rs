use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// Dark grey with one bright dot in the middle.
fn dot(w: usize, h: usize) -> Image {
    let mut img = Image { width: w, height: h, data: vec![[0.1, 0.1, 0.1, 1.0]; w * h] };
    for dy in 0..2 {
        for dx in 0..2 {
            img.data[(h / 2 + dy) * w + w / 2 + dx] = [4.0, 4.0, 4.0, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Glint");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 11 + 4);
}

#[test]
fn a_bright_dot_throws_spikes_along_the_angles_only() {
    let img = dot(120, 120);
    // Two spikes, horizontal: a streak.
    let out = run(&img, &[("spikes", &[2.0]), ("angle", &[90.0]), ("length", &[40.0])]);
    let c = 60;
    let on = out.data[c * 120 + c + 20][0];
    let off = out.data[(c + 20) * 120 + c][0];
    assert!(on > 0.15, "on the streak: {on}");
    assert!((off - 0.1).abs() < 0.01, "off the streak: {off}");
    // Fades with distance and stops at Length.
    assert!(out.data[c * 120 + c + 10][0] > on);
    assert!((out.data[c * 120 + c + 50][0] - 0.1).abs() < 0.01);
}

#[test]
fn nothing_below_the_threshold() {
    let img = Image { width: 60, height: 40, data: vec![[0.5, 0.5, 0.5, 1.0]; 2400] };
    let out = run(&img, &[("threshold", &[80.0])]);
    assert!(out.data.iter().all(|p| (p[0] - 0.5).abs() < 1e-5));
}

#[test]
fn large_bright_areas_do_not_blow_out() {
    // A big white square: the spikes add at most about SPIKE_GAIN times its light.
    let (w, h) = (300, 200);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for y in 60..140 {
        for x in 100..200 {
            img.data[y * w + x] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    let out = run(&img, &[("threshold", &[50.0]), ("output", &[1.0]), ("length", &[200.0])]);
    let top = out.data.iter().map(|p| p[0]).fold(0.0f32, f32::max);
    assert!(top < 0.5 * SPIKE_GAIN * 4.0 + 1e-3, "{top}");
    assert!(top > 0.2, "{top}");
}

#[test]
fn a_spike_keeps_its_light_on_a_smaller_copy() {
    // The same dot and length on a small frame (full-size gathering) and a big one (quarter
    // size, since the copy can be halved there): the light across the spike matches.
    assert!(level_for(200.0, 48, 48) < level_for(200.0, 800, 400));
    let cross = |w: usize, h: usize| {
        let img = dot(w, h);
        let o = run(&img, &[("spikes", &[2.0]), ("angle", &[90.0]), ("length", &[200.0]), ("output", &[1.0])]);
        (h / 2 - 20..h / 2 + 20).map(|y| o.data[y * w + w / 2 + 15][0]).sum::<f32>()
    };
    let (a, b) = (cross(48, 48), cross(800, 400));
    assert!((a - b).abs() / a.max(b) < 0.35, "{a} vs {b}");
}

#[test]
fn rainbow_colours_the_spikes_and_strength_zero_does_nothing() {
    let img = dot(120, 120);
    let out = run(&img, &[("rainbow", &[1.0]), ("spikes", &[2.0]), ("angle", &[90.0]), ("length", &[40.0])]);
    let near = out.data[60 * 120 + 64];
    let far = out.data[60 * 120 + 90];
    assert!(near[0] > near[2] && far[2] > far[0], "{near:?} {far:?}");
    assert_eq!(run(&img, &[("strength", &[0.0])]), img);
}

#[test]
fn glare_halo_rings_the_light_in_rainbow_colours() {
    let (w, h) = (160usize, 160usize);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    for y in 78..82 {
        for x in 78..82 {
            img.data[y * w + x] = [1.0; 4];
        }
    }
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [w as f64, h as f64], set);
        let mut o = img.clone();
        let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let base: &[(&str, &[f64])] = &[("spikes", &[1.0]), ("length", &[100.0]), ("strength", &[100.0]), ("threshold", &[50.0])];
    let plain = go(base);
    let halo = go(&[base, &[("halo", &[300.0])]].concat());
    // Off the spike's line, the halo adds coloured light around the point.
    let ring: f32 = (0..w * h).map(|i| (halo.data[i][0] - plain.data[i][0]).abs() + (halo.data[i][2] - plain.data[i][2]).abs()).sum();
    assert!(ring > 0.5, "{ring}");
}
