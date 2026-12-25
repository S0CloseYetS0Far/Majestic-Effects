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
    // 9 + 17 own values, a point, 1 + 2 colours; the blend popup and the light controls.
    assert_eq!(flat_len(PARAMS), (7 + 22 + 1 + 11) + 2 + 4 * 5);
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
    let p = prongs(90.0, 80.0, 4, 0, 1, 1.0);
    assert_eq!(p.len(), 5);
}

#[test]
fn each_later_control_changes_the_flash() {
    let go = |set: &[(&str, &[f64])], t: f64| {
        let mut v: Vec<(&str, &[f64])> = vec![("position", &[40.0, 50.0]), ("size", &[80.0]), ("every", &[6.0])];
        v.extend_from_slice(set);
        run(&dark(), &v, t)
    };
    let base = go(&[], 0.0);
    let sets: [(&str, &[f64]); 18] = [
        ("blur", &[10.0]),
        ("midAmount", &[100.0]),
        ("elevation", &[70.0]),
        ("shiftOut", &[30.0]),
        ("coreColor", &[0.0, 0.0, 1.0, 1.0]),
        ("mainLength", &[200.0]),
        ("mainWidth", &[300.0]),
        ("mainBright", &[30.0]),
        ("mainPuff", &[100.0]),
        ("sideAngle", &[30.0]),
        ("sideLength", &[200.0]),
        ("sideWidth", &[300.0]),
        ("sideBright", &[30.0]),
        ("sidePuff", &[100.0]),
        ("glowColor", &[0.0, 0.0, 1.0, 1.0]),
        ("glow", &[500.0]),
        ("glowWidth", &[250.0]),
        ("startTime", &[1.0]),
    ];
    for (id, v) in sets {
        assert_ne!(go(&[(id, v)], 0.0), base, "{id}");
    }
    let third = 3.0 / 24.0 + 1e-6;
    assert_eq!(go(&[], third), dark());
    let long = go(&[("length", &[5.0])], third);
    assert_ne!(long, dark());
    assert!(go(&[("length", &[5.0]), ("fade", &[100.0])], third).data[50 * 200 + 80][0] < long.data[50 * 200 + 80][0]);
    assert_eq!(go(&[("duration", &[0.1])], 6.0 / 24.0), dark());
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), &[("elevation", &[89.0]), ("mainPuff", &[400.0]), ("sideLength", &[0.0])], 0.0);
    }
}

#[test]
fn the_same_flash_shape_can_repeat() {
    let go = |shapes: f64, t: f64| run(&dark(), &[("position", &[40.0, 50.0]), ("size", &[80.0]), ("shapes", &[shapes])], t);
    assert_ne!(go(0.0, 0.0), go(0.0, 2.0 / 24.0));
    assert_eq!(go(1.0, 0.0), go(1.0, 2.0 / 24.0 + 1e-6));
}
