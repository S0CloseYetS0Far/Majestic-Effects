use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn warp(set: &[(&str, &[f64])], time: f64) -> Warp {
    let flat = with(PARAMS, [200.0, 100.0], set);
    Warp::new(&Params::new(PARAMS, &flat), 200, 100, 1.0, time)
}

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LensWarp");
    assert_eq!(v["category"], "Majestic VFX");
    // 14 values up to 1.20.0, the ten adjustments and fifteen shape and wave controls, then
    // six of 1.24.
    assert_eq!(flat_len(PARAMS), 14 + 10 + 15 + 6);
}

#[test]
fn amount_zero_changes_nothing() {
    let card = test_card(false);
    for mode in 0..4 {
        assert_eq!(run(&card, &[("mode", &[mode as f64]), ("amount", &[0.0])]), card, "mode {mode}");
    }
    assert_eq!(run(&card, &[("mode", &[4.0]), ("height", &[0.0])]), card);
}

#[test]
fn bubble_magnifies_the_middle_and_leaves_the_outside() {
    let w = warp(&[("radius", &[40.0]), ("amount", &[50.0])], 0.0);
    let c = [100.0, 50.0];
    // A point 10 px out reads closer to the centre (magnified).
    assert!(dist(w.source([110.0, 50.0]), c) < 10.0);
    // Outside the radius: untouched; at the rim: continuous.
    assert_eq!(w.source([150.0, 50.0]), [150.0, 50.0]);
    assert!(dist(w.source([139.9, 50.0]), [139.9, 50.0]) < 0.05);
    let pinch = warp(&[("radius", &[40.0]), ("amount", &[-50.0])], 0.0);
    assert!(dist(pinch.source([110.0, 50.0]), c) > 10.0);
}

#[test]
fn vortex_turns_but_keeps_the_distance() {
    let w = warp(&[("mode", &[1.0]), ("radius", &[40.0]), ("amount", &[25.0])], 0.0);
    let q = w.source([110.0, 50.0]);
    assert!((dist(q, [100.0, 50.0]) - 10.0).abs() < 0.05);
    assert!((q[1] - 50.0).abs() > 2.0, "turned: {q:?}");
}

#[test]
fn fish_eye_reads_further_out_at_the_edges() {
    let w = warp(&[("mode", &[2.0]), ("amount", &[50.0])], 0.0);
    assert_eq!(w.source([100.0, 50.0]), [100.0, 50.0]);
    assert!(w.source([190.0, 50.0])[0] > 190.0);
    let pin = warp(&[("mode", &[2.0]), ("amount", &[-50.0])], 0.0);
    assert!(pin.source([190.0, 50.0])[0] < 190.0);
}

#[test]
fn waves_and_ripples_move_with_time() {
    let set = [("mode", &[4.0][..]), ("height", &[10.0]), ("wavelength", &[50.0]), ("speed", &[1.0])];
    let a = warp(&set, 0.0).source([60.0, 50.0]);
    let b = warp(&set, 0.25).source([60.0, 50.0]);
    assert_ne!(a, b);
    // Direction 0 (up): only y moves.
    assert_eq!(a[0], 60.0);
    // A full cycle later it's back.
    let c = warp(&set, 1.0).source([60.0, 50.0]);
    assert!(dist(a, c) < 1e-3);
    let r = warp(&[("mode", &[5.0]), ("radius", &[80.0]), ("height", &[10.0])], 0.3);
    let q = r.source([120.0, 50.0]);
    assert!((q[1] - 50.0).abs() < 1e-4, "radial only");
    assert_eq!(r.source([190.0, 50.0]), [190.0, 50.0]);
}

#[test]
fn magnify_scales_inside_by_amount() {
    let w = warp(&[("mode", &[6.0]), ("radius", &[50.0]), ("amount", &[50.0])], 0.0);
    // 2^(0.5*2) = 2x: 10 px out reads 5 px out.
    let q = w.source([110.0, 50.0]);
    assert!((q[0] - 105.0).abs() < 1e-3, "{q:?}");
    assert_eq!(w.source([160.0, 50.0]), [160.0, 50.0]);
}

#[test]
fn polar_maps_the_angle_across() {
    let w = warp(&[("mode", &[3.0]), ("amount", &[100.0])], 0.0);
    // Straight above the centre: angle 0 -> x = half way (the seam is straight down).
    let up = w.source([100.0, 20.0]);
    assert!((up[0] - 100.0).abs() < 0.5, "{up:?}");
    let right = w.source([150.0, 50.0]);
    assert!((right[0] - 150.0).abs() < 0.5, "{right:?}");
}

#[test]
fn waves_2_and_puddle_move_pixels_and_change_over_time() {
    let card = majestic_core::testing::test_card(false);
    let go = |mode: f64, t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], &[("mode", &[mode]), ("height", &[4.0]), ("wavelength", &[10.0]), ("radius", &[30.0])]);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    for mode in [7.0, 8.0] {
        assert_ne!(go(mode, 0.3), card, "mode {mode} moves pixels");
        assert_ne!(go(mode, 0.3), go(mode, 0.6), "mode {mode} animates");
    }
}

#[test]
fn shape_phase_and_vortex_controls_change_the_warp() {
    // An elliptical bubble half as high as wide: 30 px above the centre is now outside it.
    let w = warp(&[("radius", &[40.0]), ("shapeHeight", &[50.0])], 0.0);
    assert_eq!(w.source([100.0, 20.0]), [100.0, 20.0]);
    assert_ne!(w.source([130.0, 50.0]), [130.0, 50.0]);
    let turned = warp(&[("radius", &[40.0]), ("shapeHeight", &[50.0]), ("shapeAngle", &[90.0])], 0.0);
    assert_ne!(turned.source([100.0, 20.0]), [100.0, 20.0]);
    let set = |ph: f64| warp(&[("mode", &[4.0]), ("height", &[10.0]), ("phase", &[ph])], 0.0).source([60.0, 50.0]);
    assert!(dist(set(0.0), set(90.0)) > 5.0);
    let spin = |t: f64| warp(&[("mode", &[1.0]), ("radius", &[60.0]), ("amount", &[0.0]), ("vortexSpeed", &[0.5])], t);
    assert!(spin(0.0).source([120.0, 50.0])[1] == 50.0 && (spin(0.5).source([120.0, 50.0])[1] - 50.0).abs() > 1.0);
    // Inner radius: ripples leave the middle still.
    let r = warp(&[("mode", &[5.0]), ("radius", &[80.0]), ("height", &[10.0]), ("inner", &[30.0])], 0.3);
    assert!(dist(r.source([120.0, 50.0]), [120.0, 50.0]) < 1e-4);
    // Polar repeats: two turns of the picture go round.
    let p = warp(&[("mode", &[3.0]), ("amount", &[100.0]), ("polarRepeats", &[2.0])], 0.0);
    let (a, b) = (p.source([150.0, 50.0]), p.source([50.0, 50.0]));
    assert!((a[0] - b[0]).abs() < 0.5, "{a:?} {b:?}");
}

#[test]
fn puff_swells_bright_parts_and_edges_wrap() {
    let (w, h) = (80usize, 80usize);
    let mut img = Image::new(w, h);
    for (i, p) in img.data.iter_mut().enumerate() {
        let (x, y) = ((i % w) as f32 - 40.0, (i / w) as f32 - 40.0);
        let v = if x * x + y * y < 225.0 { 1.0 } else { 0.0 };
        *p = [v, v, v, 1.0];
    }
    let area = |o: &Image| o.data.iter().filter(|p| p[0] > 0.5).count() as i64;
    let go = |amount: f64| run(&img, &[("mode", &[9.0]), ("amount", &[amount]), ("puffSmooth", &[8.0])]);
    assert!(area(&go(100.0)) > area(&img) + 60, "{} {}", area(&go(100.0)), area(&img));
    assert!(area(&go(-100.0)) < area(&img) - 60);
    // A shifted picture: transparent, or reflected in by default.
    let empty = run(&img, &[("amount", &[0.0]), ("picShiftX", &[60.0]), ("edges", &[0.0])]);
    assert_eq!(empty.data[40 * w + 10][3], 0.0);
    let filled = run(&img, &[("amount", &[0.0]), ("picShiftX", &[60.0])]);
    assert_eq!(filled.data[40 * w + 20][0], 1.0, "mirrored back in");
    for set in [&[("mode", &[9.0][..])][..], &[("shapeHeight", &[f64::NAN]), ("polarRepeats", &[1e300]), ("picZoom", &[0.0])]] {
        assert!(run(&img, set).data.iter().all(|p| p.iter().all(|v| v.is_finite())));
        run(&Image::new(1, 1), set);
        run(&Image::new(0, 0), set);
    }
}

#[test]
fn displace_angle_turns_the_push_and_the_puddle_grid_matches_every_pixel() {
    let base: &[(&str, &[f64])] = &[("mode", &[4.0]), ("speed", &[0.0]), ("direction", &[0.0])];
    let p = [13.0, 7.0];
    let along = warp(base, 0.0).source(p);
    let turned = warp(&[base, &[("displaceAngle", &[90.0])]].concat(), 0.0).source(p);
    assert!((along[0] - p[0]).abs() < 1e-3 && (turned[1] - p[1]).abs() < 1e-3, "{along:?} {turned:?}");
    assert!(((turned[0] - p[0]).abs() - (along[1] - p[1]).abs()).abs() < 1e-3);
    // Every drop at once, on the grid, against the exact warp on a smooth ramp.
    let mut ramp = Image::new(96, 96);
    ramp.data.iter_mut().enumerate().for_each(|(i, p)| *p = [(i % 96) as f32 / 96.0, (i / 96) as f32 / 96.0, 0.0, 1.0]);
    let set: &[(&str, &[f64])] = &[("mode", &[8.0]), ("drops", &[64.0]), ("radius", &[60.0]), ("height", &[6.0]), ("wavelength", &[48.0])];
    let out = run(&ramp, set);
    let w = Warp::new(&Params::new(PARAMS, &with(PARAMS, [96.0, 96.0], set)), 96, 96, 1.0, 0.0);
    let off: f32 = (20..76)
        .flat_map(|y| (20..76).map(move |x| (x, y)))
        .map(|(x, y)| {
            let q = w.source([x as f32 + 0.5, y as f32 + 0.5]);
            (out.data[y * 96 + x][0] - (q[0] - 0.5).clamp(0.0, 95.0) / 96.0).abs()
        })
        .sum::<f32>()
        / (56.0 * 56.0);
    assert!(off < 0.004, "{off}");
}

#[test]
fn soft_radii_soft_polar_edges_and_vertical_edges() {
    let at = [170.0, 50.0];
    for mode in [5.0, 8.0] {
        let go = |set: &[(&str, &[f64])]| {
            let base: &[(&str, &[f64])] = &[("mode", &[mode]), ("radius", &[80.0]), ("height", &[10.0]), ("wavelength", &[40.0])];
            warp(&[base, set].concat(), 0.3)
        };
        let moved = |w: &Warp| (0..200).map(|x| dist(w.source([x as f32, 50.0]), [x as f32, 50.0])).sum::<f32>();
        let soft = go(&[("outerSoft", &[200.0]), ("innerSoft", &[200.0])]);
        assert!(moved(&soft) != moved(&go(&[])), "{mode}");
        assert_eq!(go(&[("outerSoft", &[0.0])]).source(at), go(&[]).source(at));
    }
    let mut img = Image::new(100, 100);
    img.data.iter_mut().enumerate().for_each(|(i, p)| *p = [(i % 100) as f32 / 100.0, (i / 100) as f32 / 100.0, 0.5, 1.0]);
    let polar: &[(&str, &[f64])] = &[("mode", &[3.0]), ("amount", &[100.0])];
    let go = |set: &[(&str, &[f64])]| run(&img, &[polar, set].concat());
    let plain = go(&[]);
    // The seam is straight down from the centre: a hard step in red without softening.
    let step = |o: &Image| (o.data[80 * 100 + 49][0] - o.data[80 * 100 + 50][0]).abs();
    assert!(step(&plain) > 0.5 && step(&go(&[("polarSoftSeam", &[10.0])])) < 0.1);
    for id in ["polarSoftOuter", "polarSoftInner"] {
        let soft = go(&[(id, &[50.0])]);
        assert!(soft.data.iter().zip(&plain.data).all(|(a, b)| a[3] <= b[3] + 1e-5), "{id}");
        assert!(soft.data.iter().any(|p| p[3] < 0.5), "{id}");
    }
    // Vertical edges: a shifted picture, transparent above and mirrored to the side.
    let shift: &[(&str, &[f64])] = &[("amount", &[0.0]), ("picShiftX", &[30.0]), ("picShiftY", &[30.0])];
    let both = run(&img, shift);
    assert_eq!(run(&img, &[shift, &[("edgesY", &[4.0])]].concat()), both, "the same as Edges");
    let o = run(&img, &[shift, &[("edgesY", &[1.0])]].concat());
    assert!(o.data[10 * 100 + 60][3] == 0.0 && o.data[60 * 100 + 10][3] == 1.0);
    let hostile: &[(&str, &[f64])] = &[("edgesY", &[1e300]), ("polarSoftSeam", &[f64::NAN]), ("outerSoft", &[1e300]), ("mode", &[3.0])];
    for (w, h) in [(0, 0), (1, 1), (3, 2)] {
        run(&Image::new(w, h), hostile);
    }
}
