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

fn inside_triangle(q: [f32; 2]) -> bool {
    let e = 1e-3;
    q[1] >= -e && q[0] * H - q[1] * 0.5 >= -e && -(q[0] - 1.0) * H - q[1] * 0.5 >= -e
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Kaleido");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 9 + 8);
}

#[test]
fn triangle_folding_lands_inside_and_keeps_inside_points() {
    for i in 0..400 {
        let p = [(i as f32 * 0.731).sin() * 37.0, (i as f32 * 1.37).cos() * 29.0];
        assert!(inside_triangle(fold_triangle(p)), "{p:?} -> {:?}", fold_triangle(p));
    }
    let inner = [0.5, 0.3];
    let q = fold_triangle(inner);
    assert!((q[0] - 0.5).abs() < 1e-5 && (q[1] - 0.3).abs() < 1e-5);
    // Mirror symmetry: a point and its reflection across y = 0 fold to the same place.
    let a = fold_triangle([3.3, 1.1]);
    let b = fold_triangle([3.3, -1.1]);
    assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
}

#[test]
fn squares_fold_by_mirroring() {
    assert_eq!(fold(0.25), 0.25);
    assert!((fold(1.75) - 0.25).abs() < 1e-6);
    assert!((fold(-0.25) - 0.25).abs() < 1e-6);
    // Neighbouring cells are mirror images.
    let a = folded(2, [30.0, 10.0], 100.0, 6.0);
    let b = folded(2, [170.0, 10.0], 100.0, 6.0);
    assert!((a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5);
}

#[test]
fn radial_wedges_mirror_and_keep_the_distance() {
    let a = folded(0, [10.0, 3.0], 1.0, 6.0);
    assert!(((a[0] * a[0] + a[1] * a[1]).sqrt() - (109.0f32).sqrt()).abs() < 1e-3);
    // Angles θ and −θ fold to the same point (mirror across the first wedge edge).
    let b = folded(0, [10.0, -3.0], 1.0, 6.0);
    assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3, "{a:?} {b:?}");
}

#[test]
fn renders_symmetric_pictures() {
    let card = test_card(false);
    let (w, h) = (card.width, card.height);
    // Radial, 4 segments: pixels mirrored across the horizontal through the centre match.
    let out = run(&card, &[("segments", &[4.0])]);
    let (cx, cy) = (w / 2, h / 2);
    let a = out.data[(cy - 10) * w + cx + 7];
    let b = out.data[(cy + 9) * w + cx + 7];
    assert!((0..4).all(|i| (a[i] - b[i]).abs() < 0.02), "{a:?} {b:?}");
    for mode in 1..4 {
        let o = run(&card, &[("mode", &[mode as f64]), ("size", &[40.0])]);
        assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        assert_ne!(o, card);
    }
}

#[test]
fn polar_wrap_maps_width_around_and_height_outward() {
    // Left half red, right half blue; top half bright, bottom dark.
    let (w, h) = (80usize, 80usize);
    let mut img = Image::new(w, h);
    for (i, p) in img.data.iter_mut().enumerate() {
        let (x, y) = (i % w, i / w);
        let v = if y < h / 2 { 1.0 } else { 0.3 };
        *p = if x < w / 2 { [v, 0.0, 0.0, 1.0] } else { [0.0, 0.0, v, 1.0] };
    }
    let flat = with(PARAMS, [w as f64, h as f64], &[("mode", &[5.0]), ("segments", &[2.0]), ("size", &[40.0])]);
    let mut out = img.clone();
    let mut frame = Frame { width: w, height: h, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    // Near the centre: the top rows (bright); at 30 px out: the bottom rows (dark).
    let near = out.data[40 * w + 45];
    let far = out.data[40 * w + 70];
    assert!(near[0].max(near[2]) > 0.9 && far[0].max(far[2]) < 0.5, "{near:?} {far:?}");
    // Just past 0° the wedge starts at the picture's left (red); just before 180°, its right
    // (blue), and the mirrored wedge matches across 180°.
    assert!(out.data[42 * w + 70][0] > 0.2, "{:?}", out.data[42 * w + 70]);
    let (a, b) = (out.data[42 * w + 10], out.data[38 * w + 10]);
    assert!(a[2] > 0.2 && b[2] > 0.2, "{a:?} {b:?}");
}

#[test]
fn inside_mirrors_amount_and_wrap_controls() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])]), card, "no amount, no kaleidoscope");
    let base = run(&card, &[]);
    for set in [("mirrorRotation", 20.0), ("zoom", 200.0), ("shiftX", 15.0), ("stretchX", 200.0), ("amount", 50.0)] {
        assert_ne!(run(&card, &[(set.0, &[set.1])]), base, "{}", set.0);
    }
    // Turning the mirrors by one whole wedge pair changes nothing but the turn of the inside.
    let spun = |spin: f64, t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], &[("spin", &[spin])]);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    assert_eq!(spun(0.0, 1.0), base);
    assert_ne!(spun(30.0, 1.0), base);
    // Outside the picture: transparent, or mirrored in by default.
    let far = [("shiftX", &[10_000.0][..]), ("edges", &[0.0])];
    assert!(run(&card, &far).data.iter().all(|p| p[3] == 0.0));
    assert!(run(&card, &far[..1]).data.iter().any(|p| p[3] > 0.5));
    run(&Image::new(1, 1), &[("zoom", &[f64::NAN]), ("stretchY", &[1e300])]);
}

#[test]
fn one_segment_folds_nothing_and_the_inside_spins_by_default() {
    let card = test_card(false);
    let flat = |set: &[(&str, &[f64])], t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], set);
        let mut out = card.clone();
        render(&mut Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 }, &Params::new(PARAMS, &flat), t).unwrap();
        out
    };
    let one = flat(&[("segments", &[1.0])], 0.0);
    let off: f32 = one.data.iter().zip(&card.data).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / card.data.len() as f32;
    assert!(off < 0.01, "{off}");
    assert_ne!(flat(&[], 0.0), flat(&[], 1.0));
}
