use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// A dark and a light half, each with a little noise.
fn noisy_step() -> Image {
    let (w, h) = (60, 30);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let base = if x >= 30 { 0.8 } else { 0.2 };
            let n = (((x * 37 + y * 91) % 7) as f32 - 3.0) * 0.01;
            img.data[y * w + x] = [base + n, base + n, base + n, 1.0];
        }
    }
    img
}

fn noise(img: &Image, x0: usize) -> f32 {
    let v: Vec<f32> = (x0..x0 + 10).map(|x| img.data[15 * 60 + x][0]).collect();
    v.iter().cloned().fold(0.0f32, f32::max) - v.iter().cloned().fold(1.0f32, f32::min)
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_EdgeBlur");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 5 + 11 + 3 + 4 + 5 + 6);
}

#[test]
fn box_mean_is_exact_inside() {
    let v: Vec<[f32; 1]> = (0..25).map(|i| [i as f32]).collect();
    let m = box_mean(&v, 5, 5, 1);
    assert!((m[2 * 5 + 2][0] - 12.0).abs() < 1e-5);
}

#[test]
fn edge_aware_blur_smooths_noise_and_keeps_the_step() {
    let img = noisy_step();
    let o = run(&img, &[("radius", &[4.0]), ("keep", &[15.0])]);
    assert!(noise(&o, 5) < noise(&img, 5) * 0.5, "{} vs {}", noise(&o, 5), noise(&img, 5));
    assert!(o.data[15 * 60 + 27][0] < 0.3 && o.data[15 * 60 + 32][0] > 0.7, "step kept");
}

#[test]
fn edge_blur_softens_only_the_edge_and_deband_dithers() {
    let img = noisy_step();
    let o = run(&img, &[("mode", &[1.0]), ("radius", &[6.0]), ("keep", &[5.0])]);
    let step = (o.data[15 * 60 + 30][0] - o.data[15 * 60 + 29][0]).abs();
    assert!(step < 0.6 * 0.6, "the step is softened: {step}");
    assert!((o.data[15 * 60 + 5][0] - img.data[15 * 60 + 5][0]).abs() < 0.02, "flat area barely touched");
    let flat = Image { width: 40, height: 20, data: vec![[0.5, 0.5, 0.5, 1.0]; 800] };
    let d = run(&flat, &[("mode", &[2.0])]);
    assert!(d.data.iter().any(|p| (p[0] - 0.5).abs() > 1e-4), "dithered");
    assert!(d.data.iter().all(|p| (p[0] - 0.5).abs() < 2.0 / 255.0));
    assert_eq!(run(&img, &[("amount", &[0.0])]), img);
}

#[test]
fn widths_edge_controls_and_smooth_luma_chroma() {
    let img = noisy_step();
    let across = run(&img, &[("radius", &[4.0]), ("keep", &[15.0]), ("widthX", &[0.0]), ("widthY", &[0.0])]);
    assert!(across.data.iter().zip(&img.data).all(|(a, b)| (a[0] - b[0]).abs() < 1e-5));
    let changed = |o: &Image| o.data.iter().zip(&img.data).filter(|(a, b)| (a[0] - b[0]).abs() > 0.005).count();
    let base: &[(&str, &[f64])] = &[("mode", &[1.0]), ("radius", &[6.0]), ("keep", &[5.0]), ("edgeThreshold", &[10.0])];
    let plain = run(&img, base);
    let wide = run(&img, &[base, &[("edgeWidth", &[6.0])]].concat());
    assert!(changed(&wide) > changed(&plain), "{} {}", changed(&wide), changed(&plain));
    assert_eq!(changed(&run(&img, &[base, &[("edgeThreshold", &[100.0])]].concat())), 0);
    assert_eq!(changed(&run(&img, &[base, &[("edgeStrength", &[0.0])]].concat())), 0);
    let matte = run(&img, &[base, &[("show", &[1.0])]].concat());
    assert!(matte.data[15 * 60 + 30][0] > 0.5 && matte.data[15 * 60 + 5][0] < 0.5);
    // Grey noise is all luma: none of it goes without Smooth Luma.
    let kept = run(&img, &[("radius", &[4.0]), ("keep", &[15.0]), ("smoothLuma", &[0.0])]);
    assert_eq!(changed(&kept), 0);
}

#[test]
fn skin_smooth_works_only_on_skin() {
    let (w, h) = (40, 20);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let n = ((x * 7 + y * 13) % 5) as f32 * 0.02 - 0.04;
            let c = if x < 20 { [0.749, 0.498, 0.345] } else { [0.1, 0.3, 0.8] };
            img.data[y * w + x] = [c[0] + n, c[1] + n, c[2] + n, 1.0];
        }
    }
    let o = run(&img, &[("mode", &[3.0]), ("radius", &[4.0]), ("texture", &[0.0])]);
    let rough = |img: &Image, x0: usize| (x0..x0 + 8).map(|x| (img.data[10 * w + x + 1][0] - img.data[10 * w + x][0]).abs()).sum::<f32>();
    assert!(rough(&o, 5) < rough(&img, 5) * 0.5, "skin smoothed");
    assert!((rough(&o, 28) - rough(&img, 28)).abs() < 1e-4, "blue untouched");
    let tex = run(&img, &[("mode", &[3.0]), ("radius", &[4.0]), ("texture", &[100.0])]);
    assert!(rough(&tex, 5) > rough(&o, 5));
}

#[test]
fn alpha_edges_reduce_shine_and_soften_shadows() {
    let mut shape = Image::new(32, 32);
    for (i, p) in shape.data.iter_mut().enumerate() {
        let a = if i % 32 < 16 { 1.0 } else { 0.2 };
        *p = [0.5 * a, 0.5 * a, 0.5 * a, a];
    }
    let matte = |on: f64| run(&shape, &[("mode", &[1.0]), ("show", &[1.0]), ("alphaEdges", &[on])]).data[16 * 32 + 15][0];
    assert!(matte(1.0) > matte(0.0) + 0.2);
    let skin = |v: f32, set: &[(&str, &[f64])]| {
        let img = Image { width: 8, height: 8, data: vec![[v, v * 0.66, v * 0.46, 1.0]; 64] };
        let mut all = vec![("mode", &[3.0][..]), ("skinRange", &[200.0][..])];
        all.extend_from_slice(set);
        run(&img, &all).data[0][0]
    };
    assert!(skin(1.0, &[("shine", &[100.0]), ("shineThreshold", &[50.0])]) < skin(1.0, &[]) - 0.05);
    assert!(skin(0.5, &[("shadows", &[100.0])]) > skin(0.5, &[]) + 0.05);
}

#[test]
fn matte_grow_soften_and_skin_tint() {
    let img = noisy_step();
    let base: &[(&str, &[f64])] = &[("mode", &[1.0]), ("radius", &[6.0]), ("keep", &[5.0]), ("edgeThreshold", &[10.0]), ("show", &[1.0])];
    let go = |extra: &[(&str, &[f64])]| run(&img, &[base, extra].concat());
    let on = |o: &Image| o.data.iter().filter(|p| p[0] > 0.5).count();
    let plain = go(&[]);
    assert!(on(&go(&[("growEdges", &[4.0])])) > on(&plain) && on(&go(&[("growEdges", &[-1.0])])) < on(&plain));
    let soft = go(&[("softenMatte", &[8.0])]);
    let at = |o: &Image, x: usize| o.data[15 * 60 + x][0];
    assert!(at(&soft, 30) < at(&plain, 30) && at(&soft, 25) > at(&plain, 25));
    assert_eq!(go(&[("growEdges", &[0.0]), ("softenMatte", &[0.0])]), plain);
    let skin = Image { width: 8, height: 8, data: vec![[0.749, 0.498, 0.345, 1.0]; 64] };
    let tinted = run(&skin, &[("mode", &[3.0]), ("skinTint", &[1.0, 0.5, 1.0, 1.0])]);
    assert!((tinted.data[0][1] - 0.249).abs() < 1e-3 && (tinted.data[0][0] - 0.749).abs() < 1e-3);
    for (w, h) in [(1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("mode", &[1.0]), ("growEdges", &[100.0]), ("softenMatte", &[200.0])]);
    }
}
