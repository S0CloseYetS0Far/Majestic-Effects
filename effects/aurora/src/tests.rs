use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn night() -> Image {
    Image { width: 200, height: 100, data: vec![[0.0, 0.0, 0.02, 1.0]; 20_000] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Aurora");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!((OWN.len(), flat_len(PARAMS)), (32, flat_len(OWN) + flat_len(LIGHT)));
}

#[test]
fn light_hangs_above_the_edge_green_low_and_violet_high() {
    let o = run(&night(), &[("curtains", &[1.0]), ("waviness", &[0.0]), ("position", &[80.0]), ("height", &[40.0])], 0.0);
    let row = |y: usize| -> [f32; 3] {
        let mut s = [0.0f32; 3];
        for x in 0..200 {
            for (j, v) in s.iter_mut().enumerate() {
                *v += o.data[y * 200 + x][j];
            }
        }
        s
    };
    let (low, high, below) = (row(76), row(45), row(95));
    assert!(low[1] > high[1], "brighter near the edge");
    assert!(low[1] > low[0], "green low down");
    assert!(high[0] / high[1].max(1e-6) > low[0] / low[1].max(1e-6), "redder higher up");
    assert!(below[1] < low[1] * 0.2, "dark below the edge");
}

#[test]
fn rays_vary_across_and_it_drifts() {
    let a = run(&night(), &[], 0.0);
    let row: Vec<f32> = (0..200).map(|x| a.data[60 * 200 + x][1]).collect();
    let (mn, mx) = row.iter().fold((9.0f32, 0.0f32), |(p, q), v| (p.min(*v), q.max(*v)));
    assert!(mx - mn > 0.05, "rays");
    assert_ne!(a, run(&night(), &[], 3.0));
    assert_eq!(run(&night(), &[("intensity", &[0.0])], 0.0), night());
}

#[test]
fn ends_swirl_softness_colour_shift_and_light_patch() {
    let plain = run(&night(), &[], 0.0);
    let sum = |i: &Image, x0: usize, x1: usize, ch: usize| (0..100).map(|y| (x0..x1).map(|x| i.data[y * 200 + x][ch]).sum::<f32>()).sum::<f32>();
    // Curtains stop past the Start and End points.
    let short = run(&night(), &[("start", &[100.0, 50.0]), ("end", &[140.0, 50.0])], 0.0);
    assert!(sum(&short, 0, 50, 1) < 0.01 && sum(&short, 100, 140, 1) > 1.0);
    // A lower End Point lowers the curtains on that side.
    let slanted = run(&night(), &[("end", &[200.0, 80.0])], 0.0);
    assert_ne!(slanted, plain);
    for set in [("swirl", 80.0), ("softness", 800.0), ("colorShift", 100.0)] {
        assert_ne!(run(&night(), &[(set.0, &[set.1])], 0.0), plain, "{}", set.0);
    }
    let lit = run(&night(), &[("lightBright", &[200.0]), ("lightPos", &[50.0, 60.0])], 0.0);
    assert!(sum(&lit, 30, 70, 1) > 1.5 * sum(&plain, 30, 70, 1));
    for (w, h) in [(0, 0), (1, 1)] {
        let img = Image { width: w, height: h, data: vec![[0.0; 4]; w * h] };
        run(&img, &[("swirl", &[f64::NAN]), ("start", &[f64::NAN, 1e30])], 0.0);
        run(&img, &[("swirl", &[50.0]), ("lightBright", &[1e30])], 0.0);
    }
}

#[test]
fn bends_swirl_shape_and_light_look() {
    let plain = run(&night(), &[], 1.0);
    let bent = run(&night(), &[("bend1", &[66.0, 80.0])], 1.0);
    assert!(bent != plain);
    let swirl: &[(&str, &[f64])] = &[("swirl", &[80.0])];
    for (id, v) in [("swirlDetail", 5.0), ("swirlY", 0.0), ("swirlSizeY", 500.0), ("swirlDriftX", 1.0), ("swirlDriftY", 1.0)] {
        assert!(run(&night(), &[swirl, &[(id, &[v])]].concat(), 1.0) != run(&night(), swirl, 1.0), "{id}");
    }
    let lamp: &[(&str, &[f64])] = &[("lightBright", &[200.0]), ("lightPos", &[50.0, 60.0])];
    let lit = run(&night(), lamp, 1.0);
    for set in [("lightColor", &[1.0, 0.0, 0.0, 1.0][..]), ("lightSoft", &[400.0]), ("ambient", &[20.0])] {
        assert!(run(&night(), &[lamp, &[set]].concat(), 1.0) != lit, "{}", set.0);
    }
    run(&Image::new(1, 1), &[("bend1", &[f64::NAN, 1e30]), ("lightSoft", &[0.0]), ("swirl", &[10.0]), ("swirlSizeY", &[f64::NAN])], 1.0);
}
