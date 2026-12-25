use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn ramp() -> Image {
    let mut img = Image::new(80, 40);
    for y in 0..40 {
        for x in 0..80 {
            img.data[y * 80 + x] = [x as f32 / 80.0, y as f32 / 40.0, 0.5, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Scramble");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 8 + 11 + 5 + 1);
}

#[test]
fn diffuse_stays_within_the_radius() {
    let img = ramp();
    let o = run(&img, &[("amount", &[4.0])], 0.0);
    assert_ne!(o, img);
    // Red is x / 80: a pixel can only come from within 4 px (bilinear adds half a pixel).
    for y in 0..40 {
        for x in 0..80 {
            let from = o.data[y * 80 + x][0] * 80.0;
            assert!((from - x as f32).abs() <= 5.0, "{x} {y} {from}");
        }
    }
}

#[test]
fn strips_slide_opposite_ways() {
    let img = ramp();
    let o = run(&img, &[("mode", &[2.0]), ("amount", &[5.0]), ("size", &[10.0])], 0.0);
    // Strip 0 (rows 0-9) moved right, strip 1 (rows 10-19) left.
    assert!((o.data[5 * 80 + 40][0] * 80.0 - 35.0).abs() < 1.0);
    assert!((o.data[15 * 80 + 40][0] * 80.0 - 45.0).abs() < 1.0);
}

#[test]
fn tiles_move_whole_and_speed_reshuffles() {
    let card = test_card(false);
    let a = run(&card, &[("mode", &[1.0]), ("size", &[8.0]), ("speed", &[10.0])], 0.0);
    assert_ne!(a, card);
    let b = run(&card, &[("mode", &[1.0]), ("size", &[8.0]), ("speed", &[10.0])], 0.15);
    assert_ne!(a, b);
    assert_eq!(run(&card, &[("mode", &[1.0]), ("shuffle", &[0.0])], 0.0), card);
    assert_eq!(run(&card, &[("mix", &[0.0])], 0.0), card);
}

#[test]
fn vertical_strips_and_the_extra_controls() {
    let img = ramp();
    let strips = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[2.0]), ("amount", &[5.0]), ("size", &[10.0])];
        set.extend_from_slice(extra);
        run(&img, &set, 0.0)
    };
    // Vertical: strip 0 (columns 0-9) slid down, strip 1 up, as before.
    let v = strips(&[("vertical", &[1.0])]);
    assert!((v.data[20 * 80 + 5][1] * 40.0 - 15.0).abs() < 1.0, "{}", v.data[20 * 80 + 5][1] * 40.0);
    assert!((v.data[20 * 80 + 15][1] * 40.0 - 25.0).abs() < 1.0);
    assert_eq!(strips(&[("progress", &[0.0])]), img);
    assert_ne!(strips(&[("stripAngle", &[30.0])]), strips(&[]));
    assert_ne!(strips(&[("sizeVary", &[100.0])]), strips(&[]));
    let first = strips(&[("order", &[2.0]), ("progress", &[40.0])]);
    assert!(first.data[5 * 80 + 40] != img.data[5 * 80 + 40] && first.data[35 * 80 + 40] == img.data[35 * 80 + 40]);
    for o in [1.0, 3.0, 4.0, 5.0] {
        let v = [o];
        assert_ne!(strips(&[("order", &v[..])]), img, "{o}");
    }
    assert_ne!(strips(&[("stripBlur", &[100.0])]), strips(&[]));
    let gone = strips(&[("edges", &[1.0])]);
    assert!(gone.data[5 * 80 + 1][3] < 0.5);
    assert_ne!(strips(&[("edges", &[2.0])]), strips(&[]));
    // Diffuse kept to one direction.
    let flat = run(&img, &[("amount", &[6.0]), ("amountY", &[0.0])], 0.0);
    assert!(flat.data.iter().zip(&img.data).all(|(a, b)| (a[1] - b[1]).abs() < 1e-5) && flat != img);
    let tiles = |extra: &[(&'static str, &[f64])]| {
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &[1.0]), ("size", &[10.0])];
        set.extend_from_slice(extra);
        run(&img, &set, 0.0)
    };
    assert_ne!(tiles(&[("tileAspect", &[300.0])]), tiles(&[]));
    assert_ne!(tiles(&[("gridX", &[4.0])]), tiles(&[]));
}

#[test]
fn swap_distance_z_distance_strip_shift_and_slow_start() {
    let img = ramp();
    let go = |mode: f64, extra: &[(&'static str, &[f64])]| {
        let m = [mode];
        let mut set: Vec<(&str, &[f64])> = vec![("mode", &m), ("size", &[10.0]), ("amount", &[5.0]), ("shuffle", &[100.0])];
        set.extend_from_slice(extra);
        run(&img, &set, 0.0)
    };
    // No reach: every tile swaps with itself.
    let still = go(1.0, &[("reachX", &[0.0]), ("reachY", &[0.0])]);
    assert!(still.data.iter().zip(&img.data).all(|(a, b)| (a[0] - b[0]).abs() < 1e-5));
    assert_ne!(go(1.0, &[("reachX", &[20.0])]), go(1.0, &[]));
    assert_ne!(go(1.0, &[("tileDistance", &[2.0])]), go(1.0, &[]));
    assert_ne!(go(2.0, &[("stripShift", &[5.0])]), go(2.0, &[]));
    assert_ne!(go(2.0, &[("progress", &[25.0]), ("slowStart", &[0.0])]), go(2.0, &[("progress", &[25.0])]));
}

#[test]
fn tile_swap_direction_turns() {
    let go = |turn: f64, shuffle: f64| run(&ramp(), &[("mode", &[1.0]), ("size", &[10.0]), ("shuffle", &[shuffle]), ("tileTurn", &[turn])], 0.0);
    assert_eq!(go(0.0, 50.0), run(&ramp(), &[("mode", &[1.0]), ("size", &[10.0])], 0.0));
    assert_ne!(go(90.0, 100.0), go(0.0, 100.0));
    assert_eq!(go(90.0, 0.0), ramp(), "no tiles swapped, nothing to turn");
    assert!(go(f64::NAN, 100.0).data.iter().all(|p| p.iter().all(|v| v.is_finite())));
}
