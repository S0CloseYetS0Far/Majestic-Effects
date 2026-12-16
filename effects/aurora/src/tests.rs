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
    assert_eq!(flat_len(PARAMS), 7 + 2 * 4 + 3);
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
