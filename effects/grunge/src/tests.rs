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

fn white() -> Image {
    Image { width: 160, height: 90, data: vec![[1.0; 4]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Grunge");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 4 + 2);
}

#[test]
fn dirt_only_darkens_and_edges_are_dirtier() {
    let o = run(&white(), &[("scale", &[30.0])], 0.0);
    assert!(o.data.iter().all(|p| p[0] <= 1.0 && p[0] >= 0.0 && p[3] == 1.0));
    let mean = |x0: usize, x1: usize| (x0..x1).map(|x| (30..60).map(|y| o.data[y * 160 + x][0]).sum::<f32>()).sum::<f32>();
    assert!(mean(0, 5) < mean(78, 83), "edge darker than middle");
    assert_eq!(run(&white(), &[("amount", &[0.0])], 0.0), white());
    assert_eq!(o, run(&white(), &[("scale", &[30.0])], 3.0), "still unless Animate");
    assert_ne!(run(&white(), &[("animate", &[1.0])], 0.0), run(&white(), &[("animate", &[1.0])], 0.5));
}
