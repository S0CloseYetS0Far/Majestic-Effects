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
    assert_eq!(flat_len(PARAMS), 12 + 7);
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
