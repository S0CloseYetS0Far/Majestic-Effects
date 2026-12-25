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

fn dot() -> Image {
    let mut img = Image { width: 80, height: 80, data: vec![[0.05, 0.05, 0.05, 1.0]; 6400] };
    for y in 39..41 {
        for x in 39..41 {
            img.data[y * 80 + x] = [1.0; 4];
        }
    }
    img
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Defocus");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 19 + 11 + 4 + 1 + 4);
}

#[test]
fn kernels_fill_the_disc_or_polygon() {
    let k = kernel(64, 0, 0.0);
    assert!(k.iter().all(|p| (p[0] * p[0] + p[1] * p[1]).sqrt() <= 1.0 + 1e-5));
    let mean = k.iter().fold([0.0f32; 2], |a, p| [a[0] + p[0] / 64.0, a[1] + p[1] / 64.0]);
    assert!(mean[0].abs() < 0.05 && mean[1].abs() < 0.05, "centred: {mean:?}");
    // A hexagon's samples stay inside its circumcircle and reach beyond its incircle.
    let hex = kernel(64, 6, 0.0);
    let rmax = hex.iter().map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt()).fold(0.0f32, f32::max);
    assert!(rmax <= 1.0 + 1e-4 && rmax > (std::f32::consts::PI / 6.0).cos() - 0.05);
}

#[test]
fn a_bright_point_becomes_a_disc_of_the_radius() {
    let o = run(&dot(), &[("radius", &[10.0])]);
    let lit = |x: usize, y: usize| o.data[y * 80 + x][0];
    assert!(lit(45, 40) > 0.06, "inside the disc: {}", lit(45, 40));
    assert!((lit(55, 40) - 0.05).abs() < 0.01, "outside: {}", lit(55, 40));
    // Roughly even across the disc (a disc, not a Gaussian peak).
    assert!(lit(40, 40) < lit(45, 40) * 2.5);
}

#[test]
fn zero_radius_and_tilt_shift_band_stay_sharp() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("radius", &[0.0])]), card);
    // A wide defocus (worked out on a smaller copy) still leaves the band exactly sharp.
    let t = run(&card, &[("focus", &[1.0]), ("focusY", &[50.0]), ("focusW", &[30.0]), ("radius", &[40.0])]);
    let mid = card.height / 2 * card.width;
    assert!((0..card.width).all(|x| (t.data[mid + x][0] - card.data[mid + x][0]).abs() < 1e-4), "the focus band is sharp");
    assert_ne!(t, card);
}

#[test]
fn ring_bokeh_is_dark_in_the_middle_and_free_lens_leaks_light() {
    // One bright point on black: a flat disc vs a ring.
    let (w, h) = (60usize, 60usize);
    let mut img = Image::new(w, h);
    for p in &mut img.data {
        p[3] = 1.0;
    }
    img.data[30 * w + 30] = [1.0; 4];
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [w as f64, h as f64], set);
        let mut o = img.clone();
        let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let base: &[(&str, &[f64])] = &[("radius", &[5.0]), ("boost", &[0.0])];
    let ring = go(&[base, &[("bokehStyle", &[1.0])]].concat());
    let (mid, rim) = (ring.data[30 * w + 30][0], ring.data[30 * w + 34][0]);
    assert!(rim > mid * 3.0, "ring: rim {rim} vs middle {mid}");
    // Rel Height 50 %: an oval, wider than tall.
    let oval = go(&[base, &[("relHeight", &[50.0])]].concat());
    assert!(oval.data[30 * w + 34][0] > 0.0 && oval.data[34 * w + 30][0] < 1e-6);
    // Free Lens: the defocused side picks up warm light; the band stays clean.
    let flat_black = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    let flat = with(PARAMS, [w as f64, h as f64], &[("radius", &[5.0]), ("focus", &[2.0]), ("focusY", &[20.0]), ("focusW", &[10.0])]);
    let mut o = flat_black.clone();
    let mut frame = Frame { width: w, height: h, pixels: &mut o.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(o.data[58 * w + 30][0] > o.data[58 * w + 30][2] && o.data[58 * w + 30][0] > 0.01);
    assert!(o.data[12 * w + 30][0] < 1e-6);
}

/// One white point on black, defocused by 10 px with no highlight boost.
fn disc(set: &[(&str, &[f64])]) -> Image {
    let (w, h) = (64usize, 64usize);
    let mut img = Image { width: w, height: h, data: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
    img.data[32 * w + 32] = [1.0; 4];
    run(&img, &[&[("radius", &[6.0][..]), ("boost", &[0.0])], set].concat())
}

#[test]
fn aperture_detail_controls_shape_the_disc() {
    let at = |o: &Image, x: usize, y: usize| o.data[y * 64 + x][0];
    let flat = disc(&[]);
    let rim = disc(&[("rim", &[100.0])]);
    assert!(at(&rim, 37, 32) / at(&rim, 32, 32) > at(&flat, 37, 32) / at(&flat, 32, 32) * 1.5);
    assert_ne!(disc(&[("lensNoise", &[150.0])]), flat);
    assert_ne!(disc(&[("lensNoise", &[150.0]), ("noiseSeed", &[3.0])]), disc(&[("lensNoise", &[150.0])]));
    let star = disc(&[("blades", &[5.0]), ("notch", &[80.0])]);
    let poly = disc(&[("blades", &[5.0])]);
    let area = |o: &Image| o.data.iter().filter(|p| p[0] > 1e-4).count();
    assert!(area(&star) < area(&poly), "{} {}", area(&star), area(&poly));
    let gamma = disc(&[("gamma", &[2.0])]);
    assert!(at(&gamma, 36, 32) > at(&flat, 36, 32) * 1.5, "linear light spreads bright points more");
    let soft = disc(&[("soften", &[8.0])]);
    assert!(at(&soft, 41, 32) > at(&flat, 41, 32));
}

#[test]
fn fringe_chroma_cats_eye_and_edges() {
    let green = disc(&[("prism", &[50.0]), ("fringe", &[1.0])]);
    let outer = green.data[32 * 64 + 40];
    assert!(outer[1] > outer[0] && outer[1] > outer[2], "{outer:?}");
    // A white line off centre: red and blue part ways.
    let mut img = Image { width: 80, height: 40, data: vec![[0.0, 0.0, 0.0, 1.0]; 3200] };
    for y in 0..40 {
        img.data[y * 80 + 70] = [1.0; 4];
    }
    let o = run(&img, &[("radius", &[1.0]), ("chromaDistort", &[100.0])]);
    let peak = |c: usize| (60..80).max_by(|a, b| o.data[20 * 80 + a][c].total_cmp(&o.data[20 * 80 + b][c])).unwrap();
    assert!(peak(0) > peak(2), "{} {}", peak(0), peak(2));
    // Cat's Eye clips discs away from the middle and leaves a flat picture flat.
    let flat = Image { width: 40, height: 30, data: vec![[0.4; 4]; 1200] };
    let c = run(&flat, &[("boost", &[0.0]), ("catsEye", &[80.0]), ("edges", &[2.0]), ("lensNoise", &[100.0]), ("gamma", &[2.2])]);
    assert!(c.data.iter().all(|p| (p[0] - 0.4).abs() < 1e-3 && (p[3] - 0.4).abs() < 1e-3), "{:?}", c.data[0]);
    let card = test_card(false);
    assert_ne!(run(&card, &[("catsEye", &[100.0])]), run(&card, &[]));
    // Edges: transparent lets the border fade, mirrored keeps it opaque.
    let solid = Image { width: 64, height: 64, data: vec![[1.0; 4]; 4096] };
    assert!(run(&solid, &[("edges", &[1.0]), ("radius", &[5.0])]).data[0][3] < 0.8);
    assert!((run(&solid, &[("edges", &[2.0])]).data[0][3] - 1.0).abs() < 1e-4);
    // Hostile values and tiny frames do not panic.
    for (w, h) in [(0, 0), (1, 1), (3, 40)] {
        let img = Image { width: w, height: h, data: vec![[0.5; 4]; w * h] };
        for v in [f64::NAN, 1e30, -1e30] {
            run(&img, &[("radius", &[v]), ("rim", &[v]), ("catsEye", &[v]), ("chromaDistort", &[v]), ("soften", &[v]), ("edges", &[2.0])]);
        }
    }
}

#[test]
fn black_and_white_output_has_no_colour() {
    let mut img = test_card(false);
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[("output", &[1.0])]);
    let (width, height) = (img.width, img.height);
    render(&mut Frame { width, height, pixels: &mut img.data, scale: 1.0 }, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(img.data.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
}

#[test]
fn defocus_tint_colours_the_defocused_picture() {
    let flat_img = Image { width: 32, height: 32, data: vec![[0.5, 0.5, 0.5, 1.0]; 1024] };
    let go = |r: f64, tint: [f64; 4]| {
        let flat = with(PARAMS, [32.0, 32.0], &[("radius", &[r]), ("scaleColor", &tint)]);
        let mut o = flat_img.clone();
        let mut frame = Frame { width: 32, height: 32, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o.data[16 * 32 + 16]
    };
    for r in [0.0, 12.0] {
        let p = go(r, [1.0, 0.5, 0.0, 1.0]);
        assert!((p[0] - 0.5).abs() < 1e-4 && (p[1] - 0.25).abs() < 1e-4 && p[2] == 0.0 && p[3] == 1.0, "{r}: {p:?}");
    }
    assert_eq!(go(0.0, [1.0; 4]), [0.5, 0.5, 0.5, 1.0]);
}
