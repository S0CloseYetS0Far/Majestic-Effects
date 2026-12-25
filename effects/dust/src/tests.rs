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
    Image { width: 160, height: 90, data: vec![[0.05, 0.05, 0.05, 1.0]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Dust");
    assert_eq!(v["category"], "Majestic VFX");
    // The first 15 values, then 23 more and the noise colour.
    assert_eq!(flat_len(PARAMS), 15 + 25 + 4 + 1);
}

#[test]
fn motes_float_and_static_flickers() {
    let a = run(&dark(), &[("count", &[100.0])], 0.0);
    let lit = a.data.iter().filter(|p| p[0] > 0.1).count();
    assert!(lit > 50 && lit < 160 * 90 / 3, "{lit}");
    assert_ne!(a, run(&dark(), &[("count", &[100.0])], 1.0));
    assert_eq!(run(&dark(), &[("count", &[0.0])], 0.0), dark());
    let s1 = run(&dark(), &[("mode", &[1.0])], 0.0);
    let s2 = run(&dark(), &[("mode", &[1.0])], 1.0 / 24.0);
    assert_ne!(s1, s2, "new static every frame");
    assert!(s1.data.iter().all(|p| p[0] <= 0.05 * 0.65 + 0.35 + 1e-4));
}

#[test]
fn each_later_control_changes_the_dust() {
    let go = |set: &[(&str, &[f64])]| {
        let mut v: Vec<(&str, &[f64])> = vec![("count", &[100.0])];
        v.extend_from_slice(set);
        run(&dark(), &v, 1.3)
    };
    let base = go(&[]);
    let sets: [(&str, &[f64]); 18] = [
        ("varyHue", &[100.0]),
        ("varySat", &[100.0]),
        ("varyBright", &[100.0]),
        ("softness", &[0.0]),
        ("varySpeed", &[100.0]),
        ("varyAngle", &[180.0]),
        ("depthDrift", &[0.3]),
        ("nearFade", &[100.0]),
        ("turbScale", &[300.0]),
        ("turbSpeed", &[300.0]),
        ("turbX", &[0.0]),
        ("turbY", &[0.0]),
        ("turbOctaves", &[5.0]),
        ("flicker", &[100.0]),
        ("glint", &[0.0]),
        ("depthBlur", &[200.0]),
        ("combine", &[1.0]),
        ("combine", &[5.0]),
    ];
    for (id, v) in sets {
        assert_ne!(go(&[(id, v)]), base, "{id}");
    }
    for c in 2..5 {
        assert_ne!(go(&[("combine", &[c as f64])]), base, "combine {c}");
    }
    let blurred = go(&[("depthBlur", &[200.0])]);
    assert_ne!(go(&[("depthBlur", &[200.0]), ("focus", &[0.0])]), blurred);
    assert_ne!(go(&[("depthBlur", &[200.0]), ("dof", &[100.0])]), blurred);
    let noise = |set: &[(&str, &[f64])]| {
        let mut v: Vec<(&str, &[f64])> = vec![("mode", &[1.0]), ("amount", &[0.0])];
        v.extend_from_slice(set);
        run(&dark(), &v, 0.0)
    };
    assert_eq!(noise(&[]), dark());
    assert_ne!(noise(&[("monoNoise", &[20.0])]), dark());
    let tinted = noise(&[("colorNoise", &[20.0]), ("staticTint", &[1.0, 0.0, 0.0, 1.0])]);
    assert!(tinted.data.iter().any(|p| p[0] != 0.05) && tinted.data.iter().all(|p| p[1] == 0.05));
}

#[test]
fn turbulence_and_flicker_vary() {
    let img = Image { width: 120, height: 80, data: vec![[0.0, 0.0, 0.0, 1.0]; 120 * 80] };
    let run = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [120.0, 80.0], set);
        let mut out = img.clone();
        let mut frame = Frame { width: 120, height: 80, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 1.3).unwrap();
        out
    };
    assert_ne!(run(&[("varyTurb", &[100.0])]), run(&[]));
    let lit: [(&str, &[f64]); 1] = [("flicker", &[100.0])];
    assert_ne!(run(&[lit[0], ("flickerOctaves", &[4.0])]), run(&lit));
}

#[test]
fn perspective_pushes_near_motes_outwards() {
    let plain = run(&dark(), &[], 1.0);
    assert_eq!(run(&dark(), &[("perspective", &[0.0])], 1.0), plain);
    let deep = run(&dark(), &[("perspective", &[100.0])], 1.0);
    assert_ne!(deep, plain);
    assert!(deep.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
}
