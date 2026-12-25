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

fn flat(v: f32) -> Image {
    Image { width: 120, height: 120, data: vec![[v, v, v, 1.0]; 14_400] }
}

fn mean(img: &Image, ch: usize) -> f32 {
    img.data.iter().map(|p| p[ch]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_HalfTone");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 7 + 2 * 4 + 1 + 14 + 4);
}

#[test]
fn ink_area_follows_darkness() {
    // Black ink on white paper, sharp edges: the average brightness tracks the picture's.
    let set = [("inkColor", &[0.0, 0.0, 0.0, 1.0][..]), ("paper", &[1.0, 1.0, 1.0, 1.0]), ("softness", &[0.0]), ("size", &[20.0])];
    for v in [0.2f32, 0.5, 0.8] {
        let m = mean(&run(&flat(v), &set), 0);
        assert!((m - v).abs() < 0.06, "{v}: {m}");
    }
    assert!(mean(&run(&flat(1.0), &set), 0) > 0.99);
    assert!(mean(&run(&flat(0.0), &set), 0) < 0.01);
    // Every pixel is ink or paper (or an anti-aliased edge).
    let out = run(&flat(0.5), &set);
    let mid = out.data.iter().filter(|p| p[0] > 0.1 && p[0] < 0.9).count();
    assert!(mid < out.data.len() / 4, "{mid}");
}

#[test]
fn lines_and_rings_too() {
    let base = [("inkColor", &[0.0, 0.0, 0.0, 1.0][..]), ("paper", &[1.0, 1.0, 1.0, 1.0]), ("softness", &[0.0]), ("size", &[16.0])];
    for pattern in [&[1.0][..], &[2.0][..]] {
        let mut set = base.to_vec();
        set.push(("pattern", pattern));
        let m = mean(&run(&flat(0.4), &set), 0);
        assert!((m - 0.4).abs() < 0.12, "pattern {pattern:?}: {m}");
    }
}

#[test]
fn cmy_keeps_colour() {
    let mut img = flat(0.0);
    img.data.fill([0.9, 0.1, 0.1, 1.0]);
    let out = run(&img, &[("ink", &[1.0]), ("paper", &[1.0, 1.0, 1.0, 1.0]), ("softness", &[0.0])]);
    assert!(mean(&out, 0) > mean(&out, 1) + 0.4, "red stays red");
}

#[test]
fn mix_zero_and_alpha() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("mix", &[0.0])]), card);
    let out = run(&card, &[]);
    assert!(out.data.iter().zip(&card.data).all(|(a, b)| a[3] == b[3]));
}

#[test]
fn marks_width_lighten_shift_and_rgb() {
    let card = test_card(false);
    let mean = |o: &Image| o.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() / o.data.len() as f32;
    let dim = Image { width: 48, height: 48, data: vec![[0.2, 0.2, 0.2, 1.0]; 2304] };
    let ink = run(&dim, &[]);
    let paper = run(&dim, &[("dots", &[1.0])]);
    assert!(mean(&paper) < mean(&ink) + 0.6 && mean(&paper) < 1.0, "{} {}", mean(&paper), mean(&ink));
    assert_ne!(paper, ink);
    assert!(mean(&run(&dim, &[("lighten", &[50.0])])) > mean(&ink) + 0.5);
    for extra in [("width", 250.0), ("smooth", 10.0), ("shiftX", 5.0)] {
        assert_ne!(run(&card, &[(extra.0, &[extra.1])]), run(&card, &[]), "{extra:?}");
    }
    for ink in [1.0, 3.0] {
        assert_ne!(run(&card, &[("ink", &[ink]), ("redShiftX", &[0.5])]), run(&card, &[("ink", &[ink])]), "{ink}");
    }
    assert_ne!(run(&card, &[("pattern", &[2.0]), ("ringPhase", &[0.5])]), run(&card, &[("pattern", &[2.0])]));
    let black = Image { width: 30, height: 30, data: vec![[0.0, 0.0, 0.0, 1.0]; 900] };
    assert!(mean(&run(&black, &[("ink", &[3.0])])) < 1e-6);
    let red = Image { width: 30, height: 30, data: vec![[1.0, 0.0, 0.0, 1.0]; 900] };
    let o = run(&red, &[("ink", &[3.0])]);
    assert!(o.data.iter().all(|p| (p[0] - 1.0).abs() < 1e-5 && p[1] < 1e-5));
}

#[test]
fn ring_count_ends_the_rings() {
    let out = run(&flat(0.2), &[("pattern", &[2.0]), ("size", &[6.0]), ("ringCount", &[1.0])]);
    let all = run(&flat(0.2), &[("pattern", &[2.0]), ("size", &[6.0])]);
    assert!(mean(&out, 0) > mean(&all, 0));
}
