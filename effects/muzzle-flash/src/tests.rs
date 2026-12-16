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

fn dark() -> Image {
    Image { width: 200, height: 100, data: vec![[0.02, 0.02, 0.02, 1.0]; 20_000] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_MuzzleFlash");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 2 + 7 + 4);
}

#[test]
fn it_fires_forward_on_flash_frames_only() {
    let set = [("position", &[40.0, 50.0][..]), ("size", &[80.0]), ("every", &[2.0])];
    let on = run(&dark(), &set, 0.0);
    // Angle 90°: the flame goes right of the muzzle, not left.
    assert!(on.data[50 * 200 + 80][0] > 0.3, "{}", on.data[50 * 200 + 80][0]);
    assert!(on.data[50 * 200 + 80][0] > on.data[50 * 200 + 5][0] * 2.0, "brighter forward than behind (only the glow)");
    let off = run(&dark(), &set, 1.0 / 24.0 + 1e-6);
    assert_eq!(off, dark(), "the next frame is dark");
    let p = prongs(90.0, 80.0, 4, 0, 1);
    assert_eq!(p.len(), 5);
}
