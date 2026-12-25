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
    assert_eq!(flat_len(PARAMS), 91 + 14 + 2 * 4);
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

#[test]
fn dust_scratch_and_stain_groups_have_their_own_colour_size_and_opacity() {
    let red = [1.0, 0.0, 0.0, 1.0];
    let dust = |extra: &[(&'static str, &[f64])]| {
        let set = only(&[("dust", 40.0)]);
        let mut v = refs(&set);
        v.push(("tone", &[0.0]));
        v.extend_from_slice(extra);
        run(&grey(), &v, 0.5)
    };
    let tinted = dust(&[("dustColor", &red)]);
    assert!(tinted.data.iter().any(|p| p[0] > 0.6 && p[1] < 0.4), "red specks");
    assert_eq!(dust(&[("dustOpacity", &[0.0])]), grey());
    assert!(changed(&grey(), &dust(&[("dustSize", &[9.0])])) > 3 * changed(&grey(), &dust(&[])));
    // Scratches: kept to their area, made wide, broken by gaps.
    let scr = |extra: &[(&'static str, &[f64])]| {
        let set = only(&[("scratches", 12.0), ("scratchOpacity", 100.0)]);
        let mut v = refs(&set);
        v.extend_from_slice(extra);
        run(&grey(), &v, 2.0)
    };
    let left = scr(&[("scratchCenter", &[10.0]), ("scratchArea", &[10.0])]);
    assert!(left.data.iter().enumerate().all(|(i, p)| i % 320 < 80 || (p[0] - 0.5).abs() < 1e-4));
    assert!(changed(&grey(), &left) > 0);
    let plain = changed(&grey(), &scr(&[]));
    assert!(changed(&grey(), &scr(&[("scratchWidth", &[500.0])])) > plain * 2);
    assert!(changed(&grey(), &scr(&[("scratchGaps", &[60.0])])) < plain * 3 / 4);
    assert!(changed(&grey(), &scr(&[("scratchLength", &[20.0])])) < plain / 2);
    assert_ne!(scr(&[("scratchRough", &[6.0])]), scr(&[]));
    let stain = |extra: &[(&'static str, &[f64])]| {
        let set = only(&[("stains", 100.0)]);
        let mut v = refs(&set);
        v.extend_from_slice(extra);
        run(&grey(), &v, 1.7)
    };
    assert_eq!(stain(&[("stainOpacity", &[0.0])]), grey());
    let blue = stain(&[("stainColor", &[0.0, 0.0, 1.0, 1.0])]);
    assert!(blue.data.iter().any(|p| p[2] > p[0] + 0.05));
}

#[test]
fn hairs_grain_flicker_shake_defocus_vignette_and_tint() {
    let go = |base: &[(&'static str, f64)], extra: &[(&'static str, &[f64])], t: f64| {
        let set = only(base);
        let mut v = refs(&set);
        v.extend_from_slice(extra);
        run(&grey(), &v, t)
    };
    let one = changed(&grey(), &go(&[("hair", 100.0)], &[], 1.5));
    assert!(changed(&grey(), &go(&[("hair", 100.0)], &[("hairCount", &[6.0])], 1.5)) > one * 2);
    // A held hair is the same on two frames, unless it wiggles.
    let held: &[(&str, &[f64])] = &[("hairHold", &[10.0])];
    assert_eq!(go(&[("hair", 100.0)], held, 1.0), go(&[("hair", 100.0)], held, 1.04));
    let wig: &[(&str, &[f64])] = &[("hairHold", &[10.0]), ("hairWiggle", &[5.0])];
    assert_ne!(go(&[("hair", 100.0)], wig, 1.0), go(&[("hair", 100.0)], wig, 1.04));
    // Coarse grain: neighbours move together; colour grain: channels differ.
    let rough = |o: &Image| o.data.windows(2).map(|q| (q[0][0] - q[1][0]).abs()).sum::<f32>();
    let fine = go(&[("grain", 60.0)], &[], 0.3);
    assert!(rough(&go(&[("grain", 60.0)], &[("grainSize", &[6.0])], 0.3)) < rough(&fine) / 2.0);
    assert!(fine.data.iter().all(|p| p[0] == p[1]));
    assert!(go(&[("grain", 60.0)], &[("grainColor", &[100.0])], 0.3).data.iter().any(|p| (p[0] - p[1]).abs() > 0.02));
    // Flicker held by its rate; a wave; per colour.
    let held: &[(&str, &[f64])] = &[("flickerRate", &[1.0])];
    assert_eq!(go(&[("flicker", 50.0)], held, 0.1), go(&[("flicker", 50.0)], held, 0.6));
    let wave = go(&[], &[("flickerWave", &[50.0]), ("flickerWaveFreq", &[1.0])], 0.25);
    assert!((wave.data[0][0] - 0.75).abs() < 1e-3);
    let col = go(&[], &[("flickerColor", &[50.0])], 0.25);
    assert!((col.data[0][0] - col.data[0][2]).abs() > 1e-3);
    // Vignette radius and softness, tint.
    let v = |extra: &[(&'static str, &[f64])]| go(&[], extra, 0.0);
    let base = v(&[("vignette", &[100.0])]);
    assert!(v(&[("vignette", &[100.0]), ("vignetteRadius", &[60.0])]).data[0][0] <= base.data[0][0]);
    let mid = 90 * 320 + 40;
    assert!(v(&[("vignette", &[100.0]), ("vignetteRadius", &[200.0])]).data[mid][0] > base.data[mid][0]);
    assert!(v(&[("vignette", &[100.0]), ("vignetteSoft", &[5.0])]).data[mid][0] > 0.499);
    let tint = v(&[("tintDarks", &[0.0, 0.0, 0.4, 1.0])]);
    assert!((tint.data[0][2] - 0.7).abs() < 1e-4 && (tint.data[0][0] - 0.5).abs() < 1e-4);
    // Shake and the defocus flutter on a sharp edge.
    let mut edge = Image::new(64, 64);
    for (i, p) in edge.data.iter_mut().enumerate() {
        *p = if i / 64 < 32 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] };
    }
    let e = |extra: &[(&'static str, &[f64])], t: f64| {
        let set = only(&[]);
        let mut v = refs(&set);
        v.extend_from_slice(extra);
        run(&edge, &v, t)
    };
    let sh: &[(&str, &[f64])] = &[("shake", &[20.0])];
    assert_ne!(e(sh, 0.0), edge);
    assert_ne!(e(sh, 0.0), e(sh, 0.5));
    let soft_px = |o: &Image| o.data.iter().filter(|p| p[0] > 0.05 && p[0] < 0.95).count();
    assert!(soft_px(&e(&[("shake", &[20.0]), ("shakeBlur", &[100.0])], 0.0)) > soft_px(&e(sh, 0.0)));
    assert!(soft_px(&e(&[("defocusRand", &[6.0])], 0.0)) > 0);
}

#[test]
fn taper_stain_colour_border_grain_colour_gamma_and_glow() {
    let go = |base: &[(&'static str, f64)], extra: &[(&'static str, f64)], t: f64| {
        let mut all = base.to_vec();
        all.extend_from_slice(extra);
        let set = only(&all);
        run(&grey(), &refs(&set), t)
    };
    let scratch: &[(&'static str, f64)] = &[("scratches", 8.0), ("scratchOpacity", 100.0)];
    assert!(changed(&go(scratch, &[("scratchTaper", 100.0)], 2.0), &grey()) < changed(&go(scratch, &[], 2.0), &grey()));
    let stains: &[(&'static str, f64)] = &[("stains", 100.0)];
    assert_ne!(go(stains, &[("stainMix", 100.0)], 2.0), go(stains, &[], 2.0));
    let border = go(&[("shake", 400.0)], &[("frameBorder", 20.0)], 1.0);
    assert!(border.data.iter().any(|p| p[0] == 0.0));
    let g = go(&[("grain", 100.0)], &[("grainRed", 0.0), ("grainColor", 100.0)], 1.0);
    assert!(g.data.iter().all(|p| p[0] == 0.5) && g.data.iter().any(|p| p[1] != 0.5));
    let held: &[(&'static str, f64)] = &[("grain", 100.0), ("grainHold", 1.0)];
    assert_eq!(go(held, &[], 1.1), go(held, &[], 1.2));
    assert!((go(&[], &[("gamma", 2.0)], 1.0).data[0][0] - 0.5f32.sqrt()).abs() < 1e-4);
    let lit = go(&[], &[("glow", 100.0), ("glowThreshold", 20.0)], 1.0);
    assert!(lit.data[0][0] > 0.55);
}

#[test]
fn damage_steps_hold_frames() {
    let card = majestic_core::testing::test_card(false);
    let at = |mode: f64, frame: f64| run(&card, &[("damageStep", &[mode])], frame / 30.0 + 1e-4);
    // 3:2 pulldown: 30 video frames show 24 different pictures, one of every five is a repeat.
    let same = (0..5).filter(|&i| at(1.0, f64::from(i)) == at(1.0, f64::from(i) + 1.0)).count();
    assert_eq!(same, 1);
    assert_eq!(at(3.0, 0.0), at(3.0, 1.0));
    assert_ne!(at(0.0, 0.0), at(0.0, 1.0));
}
