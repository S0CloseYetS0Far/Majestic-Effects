use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let base: &[(&str, &[f64])] = &[("curve", &[0.0]), ("taperStart", &[0.0]), ("taperEnd", &[0.0]), ("glowRadius", &[60.0])];
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[base, set].concat());
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn black() -> Image {
    Image { width: 200, height: 100, data: vec![[0.0, 0.0, 0.0, 1.0]; 20_000] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Lightning");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), flat_len(OWN) + 1 + flat_len(LIGHT) + flat_len(MORE));
}

#[test]
fn the_bolt_joins_start_and_end() {
    let pts = bolt([10.0, 50.0], [190.0, 50.0], 6, 0.2, 7);
    assert_eq!(pts.len(), 65);
    assert_eq!(pts[0], [10.0, 50.0]);
    assert_eq!(*pts.last().unwrap(), [190.0, 50.0]);
    // Jagged but within reach of the line.
    assert!(pts.iter().any(|p| (p[1] - 50.0).abs() > 2.0));
    assert!(pts.iter().all(|p| (p[1] - 50.0).abs() < 90.0));
    // No wiggle: a straight beam.
    assert!(bolt([0.0, 5.0], [100.0, 5.0], 5, 0.0, 1).iter().all(|p| p[1] == 5.0));
}

#[test]
fn it_draws_a_bright_line_with_a_glow() {
    let set = [("start", &[10.0, 50.0][..]), ("end", &[190.0, 50.0]), ("wiggle", &[0.0]), ("branches", &[0.0])];
    let o = run(&black(), &set, 0.0);
    assert!(o.data[50 * 200 + 100][0] > 0.9, "core");
    let near = o.data[60 * 200 + 100][2];
    let far = o.data[95 * 200 + 100][2];
    assert!(near > far && near > 0.01, "glow fades: {near} {far}");
    assert!(o.data[0][0] < 0.05);
}

#[test]
fn it_crackles_over_time_and_holds_still_at_speed_zero() {
    let a = run(&black(), &[], 0.0);
    let b = run(&black(), &[], 0.5);
    assert_ne!(a, b);
    assert_eq!(run(&black(), &[("speed", &[0.0])], 0.0), run(&black(), &[("speed", &[0.0])], 3.0));
    let segs = segments([10.0, 50.0], [190.0, 50.0], 5, 0.2, 3, 0.4, 3.0, 9, 35.0, 0.6);
    assert!(segs.len() > 32, "main plus branches");
}

#[test]
fn more_bolts_light_more_of_the_frame() {
    let lit = |bolts: f64| {
        let mut img = Image { width: 160, height: 100, data: vec![[0.0, 0.0, 0.0, 1.0]; 16000] };
        let flat = with(PARAMS, [160.0, 100.0], &[("bolts", &[bolts]), ("spread", &[60.0]), ("glowRadius", &[0.0])]);
        let mut frame = Frame { width: 160, height: 100, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        img.data.iter().filter(|p| p[0] > 0.3).count()
    };
    assert!(lit(5.0) > lit(1.0) * 2, "{} vs {}", lit(5.0), lit(1.0));
}

#[test]
fn length_taper_curve_colours_and_smooth_motion() {
    let set: &[(&str, &[f64])] = &[("start", &[10.0, 50.0]), ("end", &[190.0, 50.0]), ("wiggle", &[0.0]), ("branches", &[0.0])];
    let go = |more: &[(&str, &[f64])], t: f64| run(&black(), &[set, more].concat(), t);
    let core = |i: &Image, x: usize, y: usize| i.data[y * 200 + x][0];
    let half = go(&[("length", &[50.0]), ("glowRadius", &[0.0])], 0.0);
    assert!(core(&half, 50, 50) > 0.9 && core(&half, 150, 50) < 0.01);
    let late = go(&[("startOffset", &[50.0]), ("glowRadius", &[0.0])], 0.0);
    assert!(core(&late, 50, 50) < 0.01 && core(&late, 150, 50) > 0.9);
    let lit = |i: &Image, x: usize| (30..70).filter(|y| core(i, x, *y) > 0.3).count();
    let tapered = go(&[("taperEnd", &[100.0]), ("width", &[8.0]), ("glowRadius", &[0.0])], 0.0);
    assert!(lit(&tapered, 30) > lit(&tapered, 170));
    let bowed = go(&[("curve", &[100.0]), ("glowRadius", &[0.0])], 0.0);
    assert!(core(&bowed, 100, 50) < 0.3 && core(&bowed, 11, 50) > 0.3);
    let grad = go(&[("gradient", &[1.0]), ("endColor", &[1.0, 0.0, 0.0, 1.0])], 0.0);
    let (a, b) = (grad.data[62 * 200 + 30], grad.data[62 * 200 + 170]);
    assert!(b[0] / b[2] > a[0] / a[2] * 1.5, "{a:?} {b:?}");
    let wide = go(&[("widthBlue", &[300.0])], 0.0);
    assert_ne!(wide, go(&[], 0.0));
    // Smooth Motion changes between two shapes' beats.
    let s: &[(&str, &[f64])] = &[("speed", &[1.0]), ("smooth", &[1.0])];
    assert_ne!(run(&black(), s, 0.25), run(&black(), s, 0.5));
    assert_eq!(run(&black(), &[("speed", &[1.0])], 0.25), run(&black(), &[("speed", &[1.0])], 0.5));
    assert_ne!(run(&black(), &[("branchAngle", &[90.0])], 0.0), run(&black(), &[], 0.0));
}

#[test]
fn odd_sizes_and_wild_values_do_not_panic() {
    for (w, h) in [(0, 0), (1, 1), (2, 40)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        for v in [f64::NAN, 1e30, -1e30] {
            run(&img, &[("curve", &[v]), ("length", &[v]), ("taperStart", &[v]), ("branchAngle", &[v]), ("widthRed", &[v]), ("smooth", &[1.0])], 1e12);
        }
    }
}

#[test]
fn second_pass_controls() {
    let base: &[(&str, &[f64])] = &[("speed", &[0.0])];
    let plain = run(&black(), base, 0.4);
    for (id, v) in [
        ("bend1", &[100.0, 90.0][..]), ("coreBright", &[30.0]), ("coreBlur", &[6.0]), ("branchColor", &[1.0, 0.0, 0.0, 1.0]),
        ("branchesOnly", &[1.0]), ("secondary", &[5.0]), ("varyWidth", &[100.0]), ("boltNoise", &[100.0]),
        ("loopSpeed", &[50.0]), ("glowSpread", &[150.0]), ("afterGlow", &[100.0]),
    ] {
        assert!(run(&black(), &[base, &[(id, v)]].concat(), 0.4) != plain, "{id}");
    }
    let sec: &[(&str, &[f64])] = &[("speed", &[0.0]), ("secondary", &[5.0])];
    for (id, v) in [("secondaryWidth", &[300.0][..]), ("secondaryLength", &[100.0]), ("secondaryColor", &[0.0, 1.0, 0.0, 1.0])] {
        assert!(run(&black(), &[sec, &[(id, v)]].concat(), 0.4) != run(&black(), sec, 0.4), "{id}");
    }
    // Merging keeps the line: short pieces of a thick line become few.
    let s = segments([0.0, 0.0], [100.0, 0.0], 8, 0.0, 0, 0.0, 40.0, 1, 35.0, 0.6);
    let m = merge(&s, 0.0);
    assert!(m.len() < s.len() / 2 && m[0].a == [0.0, 0.0] && m[m.len() - 1].b == [100.0, 0.0]);
}

#[test]
fn hue_variation_and_leaning_in_space() {
    let base = [("bolts", &[4.0][..])];
    let go = |more: &[(&'static str, &'static [f64])]| {
        let mut v: Vec<(&str, &[f64])> = base.to_vec();
        v.extend_from_slice(more);
        run(&black(), &v, 0.0)
    };
    let plain = go(&[]);
    assert_eq!(go(&[("varyHue", &[0.0]), ("swivel", &[0.0]), ("tilt", &[0.0])]), plain);
    for id in ["varyHue", "varyBranchHue", "swivel", "tilt"] {
        let v: &[f64] = if id.starts_with("vary") { &[100.0] } else { &[60.0] };
        let out = go(&[(id, v)]);
        assert_ne!(out, plain, "{id}");
        assert!(out.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
    go(&[("swivel", &[90.0]), ("tilt", &[1e7]), ("varyHue", &[100.0]), ("coreBlur", &[500.0]), ("bolts", &[16.0])]);
}
