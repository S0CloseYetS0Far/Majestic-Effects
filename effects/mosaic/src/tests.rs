use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn gradient(w: usize, h: usize) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            img.data[y * w + x] = [x as f32 / w as f32, y as f32 / h as f32, 0.5, 1.0];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Mosaic");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 1 + 1 + 2 + 1 + 1 + 4 + 1 + 6 + 8 + 4 + 2);
}

#[test]
fn squares_are_flat_and_keep_the_average() {
    let img = gradient(100, 60);
    let out = run(&img, &[("size", &[20.0]), ("origin", &[0.0, 0.0])]);
    // Inside one cell every pixel is the same.
    let a = out.data[5 * 100 + 5];
    assert!((0..20).all(|x| out.data[10 * 100 + x] == a));
    assert_ne!(out.data[5 * 100 + 25], a);
    // The cell's colour is its pixels' average.
    let want: f32 = (0..20).map(|x| x as f32 / 100.0).sum::<f32>() / 20.0;
    assert!((a[0] - want).abs() < 1e-4, "{} vs {want}", a[0]);
    // Overall brightness is kept.
    let m = |i: &Image| i.data.iter().map(|p| p[0]).sum::<f32>();
    assert!((m(&out) - m(&img)).abs() / m(&img) < 1e-4);
}

#[test]
fn hex_cells_tile_the_plane() {
    for i in 0..500 {
        let p = [(i as f32 * 0.913).sin() * 300.0, (i as f32 * 0.417).cos() * 200.0];
        let (c, d) = hex_cell(p, 30.0);
        assert!(d >= -1e-3, "{p:?} is outside its cell {c:?} by {d}");
        assert!(((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt() <= 30.0 / 3f32.sqrt() + 1e-3);
    }
}

#[test]
fn every_mode_renders_and_gap_draws_lines() {
    let card = test_card(false);
    for mode in 0..5 {
        let out = run(&card, &[("mode", &[mode as f64])]);
        assert!(out.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "mode {mode}");
        assert_ne!(out, card, "mode {mode}");
    }
    let img = gradient(100, 60);
    let out = run(&img, &[("size", &[20.0]), ("origin", &[0.0, 0.0]), ("gap", &[4.0]), ("gapColor", &[0.0, 0.0, 0.0, 1.0])]);
    assert!(out.data[10 * 100 + 20][0] < 1e-3, "grout on the cell border");
    assert!(out.data[10 * 100 + 10][2] > 0.4, "cell middle untouched by grout");
}

#[test]
fn fly_eye_lens_at_100_percent_is_the_picture() {
    let img = gradient(100, 60);
    let out = run(&img, &[("mode", &[2.0]), ("lens", &[100.0])]);
    let d = out.data.iter().zip(&img.data).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0f32, f32::max);
    assert!(d < 1e-4, "{d}");
    assert_eq!(run(&img, &[("mix", &[0.0])]), img);
}

#[test]
fn roman_tiles_have_grout_lines_and_lit_bevels() {
    let grey = Image { width: 100, height: 100, data: vec![[0.6, 0.6, 0.6, 1.0]; 10_000] };
    let flat = with(PARAMS, [100.0, 100.0], &[("mode", &[5.0]), ("size", &[20.0]), ("gap", &[2.0]), ("cracks", &[0.0])]);
    let mut o = grey.clone();
    let mut frame = Frame { width: 100, height: 100, pixels: &mut o.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    let grout = o.data.iter().filter(|p| p[0] < 0.05).count();
    assert!(grout > 300 && grout < 5000, "{grout}");
    // Lit and shaded bevels: some tile pixels brighter, some darker than the picture.
    assert!(o.data.iter().any(|p| p[0] > 0.65) && o.data.iter().any(|p| p[0] > 0.1 && p[0] < 0.55));
}

#[test]
fn turned_stretched_soft_and_lens_controls() {
    let img = gradient(64, 48);
    let size: (&str, &[f64]) = ("size", &[12.0]);
    let base = run(&img, &[size]);
    for extra in [("relHeight", 200.0), ("gridAngle", 30.0), ("softness", 80.0)] {
        for mode in 0..5 {
            let m: &[f64] = &[mode as f64];
            let o = run(&img, &[size, ("mode", m), (extra.0, &[extra.1])]);
            assert_ne!(o, run(&img, &[size, ("mode", m)]), "{extra:?} {mode}");
            assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        }
    }
    // Twice as tall: a column is flat for 24 px.
    let tall = run(&img, &[size, ("relHeight", &[200.0]), ("origin", &[0.0, 0.0])]);
    assert!((1..24).all(|y| (tall.data[y * 64 + 3][1] - tall.data[3][1]).abs() < 1e-5));
    assert_ne!(run(&img, &[size, ("smooth", &[20.0])]), base);
    let fly: (&str, &[f64]) = ("mode", &[2.0]);
    for extra in [("lensTurn", 90.0), ("distance", 2.0), ("wrap", 1.0), ("wrap", 2.0)] {
        assert_ne!(run(&img, &[size, fly, (extra.0, &[extra.1])]), run(&img, &[size, fly]), "{extra:?}");
    }
    let circles: (&str, &[f64]) = ("mode", &[4.0]);
    let none = run(&img, &[size, circles, ("circle", &[0.0])]);
    assert!(none.data[20 * 64 + 20][0] < 0.05);
    for (w, h) in [(1, 1), (1, 40)] {
        run(&gradient(w, h), &[("gridAngle", &[45.0]), ("relHeight", &[5.0]), ("size", &[2.0]), ("origin", &[1e30, -1e30])]);
    }
}

#[test]
fn overlapping_circles_and_hexagon_tiles() {
    let card = test_card(false);
    let base: &[(&str, &[f64])] = &[("mode", &[4.0]), ("size", &[16.0]), ("circle", &[140.0])];
    let go = |extra: &[(&str, &[f64])]| run(&card, &[base, extra].concat());
    let clipped = go(&[]);
    assert_eq!(go(&[("overlap", &[0.0])]), clipped);
    let modes: Vec<Image> = (1..6).map(|m| go(&[("overlap", &[m as f64])])).collect();
    for (i, o) in modes.iter().enumerate() {
        assert!(*o != clipped && o.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{i}");
        assert!(modes.iter().skip(i + 1).all(|b| b != o), "{i}");
    }
    let light = |o: &Image| o.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    assert!(light(&modes[2]) > light(&modes[3]), "max above min");
    let roman: &[(&str, &[f64])] = &[("mode", &[5.0]), ("size", &[14.0]), ("cracks", &[0.0])];
    let square = run(&card, roman);
    let hex = run(&card, &[roman, &[("tileShape", &[1.0])]].concat());
    assert!(hex != square && hex.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    for (w, h) in [(1, 1), (1, 9), (9, 1)] {
        run(&Image::new(w, h), &[("mode", &[5.0]), ("tileShape", &[1.0]), ("size", &[2.0])]);
        run(&Image::new(w, h), &[("mode", &[4.0]), ("overlap", &[1.0]), ("circle", &[200.0])]);
    }
}
