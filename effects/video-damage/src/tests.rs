use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_VideoDamage");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 19 + 4 + 24 + 23 + 1 + 2 * 4);
}

#[test]
fn amount_zero_and_repeatable_frames() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])], 0.5), card);
    for mode in 0..4 {
        let set = [("mode", &[mode as f64][..])];
        let a = run(&card, &set, 0.5);
        assert_eq!(a, run(&card, &set, 0.5), "mode {mode}");
        assert_ne!(a, card, "mode {mode}");
        assert!(a.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}

#[test]
fn scan_lines_darken_every_nth_row() {
    let flat = Image { width: 20, height: 12, data: vec![[0.8, 0.8, 0.8, 1.0]; 240] };
    let o = run(&flat, &[("mode", &[2.0]), ("spacing", &[4.0]), ("lines", &[100.0])], 0.0);
    let rows: Vec<f32> = (0..12).map(|y| o.data[y * 20][0]).collect();
    assert!((rows[0] - rows[4]).abs() < 1e-5 && (rows[1] - rows[5]).abs() < 1e-5, "{rows:?}");
    let (lo, hi) = rows.iter().fold((1.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi - lo > 0.4, "{rows:?}");
}

#[test]
fn jpeg_makes_flat_blocks_and_keeps_flat_colour() {
    // A smooth ramp at low quality becomes steps at the 8-pixel block grid.
    let mut ramp = Image::new(64, 16);
    for y in 0..16 {
        for x in 0..64 {
            let v = x as f32 / 64.0;
            ramp.data[y * 64 + x] = [v, v, v, 1.0];
        }
    }
    let o = run(&ramp, &[("mode", &[3.0]), ("quality", &[5.0])], 0.0);
    assert_ne!(o, ramp);
    let flat = Image { width: 32, height: 16, data: vec![[0.4, 0.4, 0.4, 1.0]; 512] };
    let f = run(&flat, &[("mode", &[3.0]), ("quality", &[5.0])], 0.0);
    // Flat stays flat; its level moves by at most one coarse quantisation step.
    assert!(f.data.iter().all(|p| (p[0] - f.data[0][0]).abs() < 1e-4));
    assert!((f.data[0][0] - 0.4).abs() < 0.05, "{:?}", f.data[0]);
    // High quality is close to the original.
    let hq = run(&ramp, &[("mode", &[3.0]), ("quality", &[100.0])], 0.0);
    let worst = hq.data.iter().zip(&ramp.data).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.02, "{worst}");
}

#[test]
fn quality_scaling_follows_the_ijg_rule() {
    assert_eq!(scaled_table(&QY, 50.0)[0], 16.0);
    assert!(scaled_table(&QY, 10.0)[0] > 16.0 * 4.0);
    assert_eq!(scaled_table(&QY, 100.0)[0], 1.0);
}

#[test]
fn vhs_bleeds_colour_to_the_right() {
    // A red stripe on grey: with bleed, red appears right of the stripe.
    let mut img = Image { width: 80, height: 10, data: vec![[0.5, 0.5, 0.5, 1.0]; 800] };
    for y in 0..10 {
        for x in 30..36 {
            img.data[y * 80 + x] = [1.0, 0.0, 0.0, 1.0];
        }
    }
    let o = run(&img, &[("bleed", &[12.0]), ("tracking", &[0.0]), ("noise", &[0.0]), ("lines", &[0.0])], 0.0);
    let right = o.data[5 * 80 + 40];
    assert!(right[0] > right[1] + 0.05, "{right:?}");
}

#[test]
fn digital_damage_hits_blocks_and_changes_over_time() {
    let card = majestic_core::testing::test_card(false);
    let go = |set: &[(&str, &[f64])], t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    let set: &[(&str, &[f64])] = &[("mode", &[4.0]), ("damageSize", &[4.0])];
    let a = go(set, 0.0);
    assert_ne!(a, card);
    assert_ne!(a, go(set, 0.5));
    let off: &[(&str, &[f64])] = &[("mode", &[4.0]), ("dShift", &[0.0]), ("dPixelate", &[0.0]), ("dNoise", &[0.0]), ("dInvert", &[0.0]), ("dFlow", &[0.0])];
    assert_eq!(go(off, 0.0), card);
}

fn edge_image() -> Image {
    let mut img = Image { width: 128, height: 96, data: vec![[0.0, 0.0, 0.0, 1.0]; 128 * 96] };
    for y in 0..96 {
        for x in 0..64 {
            img.data[y * 128 + x] = [0.6, 0.6, 0.6, 1.0];
        }
    }
    img
}

/// VHS with nothing but what `extra` asks for.
fn clean_vhs(extra: &[(&'static str, f64)], t: f64) -> Image {
    let mut v: Vec<(&str, f64)> = vec![("bleed", 0.0), ("tracking", 0.0), ("noise", 0.0), ("lines", 0.0), ("jitter", 0.0)];
    for (k, x) in extra {
        v.retain(|(a, _)| a != k);
        v.push((k, *x));
    }
    let vals: Vec<[f64; 1]> = v.iter().map(|(_, x)| [*x]).collect();
    let set: Vec<(&str, &[f64])> = v.iter().zip(&vals).map(|((k, _), x)| (*k, x.as_slice())).collect();
    run(&edge_image(), &set, t)
}

#[test]
fn vhs_extras_each_do_their_job() {
    let img = edge_image();
    let clean = clean_vhs(&[], 0.2);
    assert!(clean.data.iter().zip(&img.data).all(|(a, b)| (a[0] - b[0]).abs() < 1e-5));
    assert_ne!(clean_vhs(&[("jitter", 8.0)], 0.2), clean);
    let f = clean_vhs(&[("colorShift", 4.0)], 0.2);
    let px = f.data[10 * 128 + 66];
    assert!(px[0] > 0.3 && px[2] < 0.1, "red moved right: {px:?}");
    let soft = clean_vhs(&[("soften", 4.0)], 0.2).data[10 * 128 + 63][0];
    assert!(soft > 0.2 && soft < 0.5, "{soft}");
    assert!(clean_vhs(&[("sharpen", 100.0)], 0.2).data[10 * 128 + 63][0] > 0.7);
    for id in ["streaks", "sparkles", "fastForward"] {
        let o = clean_vhs(&[(id, 100.0)], 0.2);
        assert_ne!(o, clean, "{id}");
        assert_ne!(o, clean_vhs(&[(id, 100.0)], 0.3), "{id} changes with time");
    }
}

#[test]
fn tv_ghosts_hold_bar_stripes_and_switch_off() {
    let img = edge_image();
    let tv = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[1.0]), ("noise", &[0.0]), ("lines", &[0.0]), ("barBright", &[0.0]), ("ghost", &[0.0])];
        for e in extra {
            set.retain(|(a, _)| *a != e.0);
            set.push(*e);
        }
        run(&img, &set, 0.2)
    };
    let clean = tv(&[]);
    let row = 48 * 128;
    let g = tv(&[("ghost", &[40.0]), ("ghostSpacing", &[20.0]), ("ghostCount", &[2.0])]);
    assert!(g.data[row + 70][0] > 0.2 && g.data[row + 90][0] > 0.08, "two ghosts");
    for (id, v) in [("hHold", 20.0), ("vHold", 1.3), ("barBright", 50.0), ("stripes", 60.0)] {
        let val = [v];
        assert_ne!(tv(&[(id, &val[..])]), clean, "{id}");
    }
    let off = tv(&[("turnOff", &[60.0])]);
    assert!(off.data[10 * 128 + 10][0] == 0.0 && off.data[row + 10][0] > 0.6, "squeezed to the middle");
    assert!(tv(&[("turnOff", &[100.0])]).data.iter().all(|p| p[0] == 0.0 && p[3] == 1.0));
}

#[test]
fn scan_line_jpeg_and_digital_extras() {
    let img = edge_image();
    let sl = |extra: &[(&'static str, &[f64])], t: f64| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[2.0]), ("spacing", &[8.0]), ("lines", &[100.0])];
        set.extend_from_slice(extra);
        run(&img, &set, t)
    };
    let up = sl(&[("lineAngle", &[90.0])], 0.0);
    assert!((up.data[0][0] - up.data[40 * 128][0]).abs() < 1e-5 && (up.data[0][0] - up.data[4][0]).abs() > 0.2);
    assert_ne!(sl(&[("lineRoll", &[1.0])], 0.3), sl(&[], 0.3));
    let soft_rows = |o: &Image| (0..96).filter(|y| { let v = o.data[y * 128][0]; v > 0.05 && v < 0.55 }).count();
    assert!(soft_rows(&sl(&[("lineSharp", &[100.0])], 0.0)) < soft_rows(&sl(&[], 0.0)));
    assert!(sl(&[("lineFringe", &[100.0])], 0.0).data.iter().any(|p| (p[0] - p[2]).abs() > 0.05));
    let jp = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[3.0]), ("quality", &[80.0])];
        set.extend_from_slice(extra);
        run(&majestic_core::testing::test_card(false), &set, 0.0)
    };
    let base = jp(&[]);
    assert_ne!(jp(&[("jpegHigh", &[0.0])]), base);
    assert_ne!(jp(&[("jpegErrors", &[100.0])]), base);
    let dig = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[4.0]), ("damageSize", &[4.0])];
        set.extend_from_slice(extra);
        run(&majestic_core::testing::test_card(false), &set, 0.0)
    };
    assert_eq!(dig(&[("damageOften", &[0.0])]), majestic_core::testing::test_card(false));
    assert_ne!(dig(&[("damageWide", &[8.0])]), dig(&[]));
}

#[test]
fn the_later_controls_each_change_their_mode() {
    let card = test_card(false);
    let check = |mode: f64, base: &[(&'static str, &[f64])], id: &'static str, v: &[f64]| {
        let m = [mode];
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &m)];
        set.extend_from_slice(base);
        let a = run(&card, &set, 0.5);
        set.push((id, v));
        let b = run(&card, &set, 0.5);
        assert!(b != a && b.data.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0)), "mode {mode} {id}");
    };
    let hit: &[(&'static str, &[f64])] = &[("damageSize", &[8.0])];
    for (id, v) in [("dShiftAmount", 300.0), ("dShiftShare", 400.0), ("dNoiseShare", 0.0), ("dChroma", 0.0), ("dDarken", 90.0), ("dBrights", 1.0), ("dFlowAmount", 20.0)] {
        check(4.0, hit, id, &[v]);
    }
    let grey = Image { width: 64, height: 256, data: vec![[0.5, 0.5, 0.5, 1.0]; 64 * 256] };
    let streaked = |id: &str, v: f64| run(&grey, &[("streaks", &[100.0]), (id, &[v])], 0.5);
    assert_ne!(streaked("blackStreaks", 100.0), streaked("blackStreaks", 0.0));
    assert_ne!(streaked("streakOpacity", 20.0), streaked("streakOpacity", 100.0));
    for mode in [0.0, 1.0] {
        check(mode, &[], "noiseSize", &[4.0]);
        check(mode, &[], "tint", &[80.0]);
        check(mode, &[], "vignette", &[100.0]);
    }
    check(1.0, &[], "ghostNegative", &[100.0]);
    for (id, v) in [("lineNoise", 50.0), ("lineBright", 150.0), ("lineGamma", 2.0)] {
        check(2.0, &[], id, &[v]);
    }
    check(2.0, &[], "lineColor", &[0.5, 0.0, 0.0, 1.0]);
    check(2.0, &[], "gapColor", &[0.5, 1.0, 1.0, 1.0]);
    check(3.0, &[], "jpegLuma", &[0.0]);
    check(3.0, &[], "jpegChroma", &[0.0]);
    let broken: &[(&'static str, &[f64])] = &[("jpegErrors", &[30.0])];
    check(3.0, broken, "jpegHold", &[5.0]);
}

#[test]
fn fish_eye_magnifies_the_middle_of_the_tv_picture() {
    let mut img = Image { width: 64, height: 64, data: vec![[0.0, 0.0, 0.0, 1.0]; 64 * 64] };
    for y in 24..40 {
        for x in 24..40 {
            img.data[y * 64 + x] = [1.0; 4];
        }
    }
    let plain: &[(&str, &[f64])] = &[("mode", &[1.0]), ("noise", &[0.0]), ("lines", &[0.0]), ("ghost", &[0.0]), ("barBright", &[0.0])];
    let mut set = plain.to_vec();
    set.push(("fishEye", &[100.0]));
    let lit = |i: &Image| i.data.iter().filter(|p| p[0] > 0.5).count();
    assert!(lit(&run(&img, &set, 0.0)) > lit(&run(&img, plain, 0.0)) * 2);
}
