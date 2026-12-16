use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn grey() -> Image {
    Image { width: 320, height: 180, data: vec![[0.5, 0.5, 0.5, 1.0]; 320 * 180] }
}

fn only(set: &[(&'static str, f64)]) -> Vec<(&'static str, Vec<f64>)> {
    let mut v: Vec<(&'static str, Vec<f64>)> =
        ["scratches", "dust", "hair", "flicker", "weave"].iter().map(|k| (*k, vec![0.0])).collect();
    for (k, x) in set {
        v.retain(|(a, _)| a != k);
        v.push((k, vec![*x]));
    }
    v
}

fn refs<'a>(v: &'a [(&'static str, Vec<f64>)]) -> Vec<(&'static str, &'a [f64])> {
    v.iter().map(|(k, x)| (*k, x.as_slice())).collect()
}

fn changed(a: &Image, b: &Image) -> usize {
    a.data.iter().zip(&b.data).filter(|(x, y)| (x[0] - y[0]).abs() > 0.02).count()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_FilmDamage");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 18);
}

#[test]
fn amount_zero_is_clean_and_a_frame_repeats() {
    assert_eq!(run(&grey(), &[("amount", &[0.0])], 1.0), grey());
    assert_eq!(run(&grey(), &[], 1.0), run(&grey(), &[], 1.0));
    assert_ne!(run(&grey(), &[], 1.0), run(&grey(), &[], 1.0 + 1.0 / 24.0));
}

#[test]
fn scratches_are_vertical_lines() {
    let set = only(&[("scratches", 3.0), ("scratchOpacity", 100.0)]);
    let out = run(&grey(), &refs(&set), 2.0);
    // Columns that changed change along most of their height.
    let cols: Vec<usize> = (0..320).filter(|&x| (0..180).filter(|&y| (out.data[y * 320 + x][0] - 0.5).abs() > 0.05).count() > 80).collect();
    assert!(!cols.is_empty() && cols.len() < 20, "{cols:?}");
}

#[test]
fn dust_specks_are_small_and_scattered() {
    let set = only(&[("dust", 40.0)]);
    let out = run(&grey(), &refs(&set), 0.5);
    let n = changed(&grey(), &out);
    assert!(n > 40 && n < 320 * 180 / 10, "{n}");
    let other = run(&grey(), &refs(&set), 0.5 + 1.0 / 24.0);
    assert_ne!(out, other, "new dust every frame");
}

#[test]
fn flicker_and_weave_move_the_whole_frame() {
    let set = only(&[("flicker", 50.0)]);
    let a = run(&grey(), &refs(&set), 0.3);
    let b = run(&grey(), &refs(&set), 0.7);
    assert!((a.data[0][0] - b.data[0][0]).abs() > 1e-4 || (a.data[0][0] - 0.5).abs() > 1e-4);
    // Weave on a gradient shifts it.
    let mut ramp = Image::new(100, 50);
    for y in 0..50 {
        for x in 0..100 {
            ramp.data[y * 100 + x] = [x as f32 / 100.0, 0.0, 0.0, 1.0];
        }
    }
    let set = only(&[("weave", 5.0)]);
    let o = run(&ramp, &refs(&set), 0.37);
    assert_ne!(o, ramp);
}

#[test]
fn hair_shows_on_some_frames() {
    let set = only(&[("hair", 100.0)]);
    let out = run(&grey(), &refs(&set), 1.5);
    assert!(changed(&grey(), &out) > 20);
}

#[test]
fn the_film_kit_changes_the_picture_and_stays_finite() {
    let grey = Image { width: 120, height: 80, data: vec![[0.5, 0.5, 0.5, 1.0]; 9600] };
    let go = |set: &[(&str, &[f64])], t: f64| {
        let mut all: Vec<(&str, &[f64])> = vec![("scratches", &[0.0]), ("dust", &[0.0]), ("hair", &[0.0]), ("flicker", &[0.0]), ("weave", &[0.0])];
        all.extend_from_slice(set);
        let flat = with(PARAMS, [120.0, 80.0], &all);
        let mut o = grey.clone();
        let mut frame = Frame { width: 120, height: 80, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    assert_eq!(go(&[], 0.3), grey, "everything off: untouched");
    let faded = go(&[("fade", &[100.0])], 0.3);
    assert!(faded.data[0][0] > faded.data[0][2], "warm cast");
    let vig = go(&[("vignette", &[100.0])], 0.3);
    assert!(vig.data[0][0] < vig.data[40 * 120 + 60][0]);
    let sp = go(&[("sprockets", &[1.0])], 0.3);
    assert!(sp.data[40 * 120 + 1][0] < 0.2 || sp.data[40 * 120 + 3][0] > 0.8, "film edge");
    let gr = go(&[("grain", &[60.0])], 0.3);
    assert_ne!(gr, grey);
    for (id, v) in [("stains", 100.0), ("flashes", 300.0), ("softness", 3.0)] {
        let val = [v];
        assert!(go(&[(id, &val[..])], 1.7).data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}
