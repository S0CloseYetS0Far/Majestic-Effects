use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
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
    assert_eq!(flat_len(PARAMS), 2 * 2 + 7 + 2 * 4 + 3 + 3);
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
    let segs = segments([10.0, 50.0], [190.0, 50.0], 5, 0.2, 3, 0.4, 3.0, 9);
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
