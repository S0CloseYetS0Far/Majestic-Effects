use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(set: &[(&str, &[f64])]) -> Image {
    let mut img = Image::new(120, 80);
    &mut img.data.fill([0.0, 0.0, 0.05, 1.0]);
    let base: &[(&str, &[f64])] = &[("atmos", &[0.0]), ("halo", &[6.0]), ("haloSize", &[400.0])];
    let flat = with(PARAMS, [120.0, 80.0], &[base, set].concat());
    let mut frame = Frame { width: 120, height: 80, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    img
}

fn at(img: &Image, x: usize, y: usize) -> f32 {
    img.data[y * 120 + x][0]
}

const CENTRE: (&str, &[f64]) = ("center", &[60.0, 40.0]);
const SIZE: (&str, &[f64]) = ("size", &[30.0]);

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Luna");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 27 + 9 + 4 + 7 + 4);
}

#[test]
fn first_quarter_is_lit_on_the_right_and_full_is_even() {
    let q = run(&[CENTRE, SIZE, ("phase", &[90.0]), ("rotation", &[0.0]), ("glow", &[0.0]), ("halo", &[0.0])]);
    assert!(at(&q, 75, 40) > 0.3, "right lit {}", at(&q, 75, 40));
    assert!(at(&q, 45, 40) < 0.1, "left dark {}", at(&q, 45, 40));
    let f = run(&[CENTRE, SIZE, ("phase", &[180.0]), ("bump", &[0.0]), ("contrast", &[0.0]), ("glow", &[0.0]), ("halo", &[0.0])]);
    // Lommel–Seeliger: as bright near the limb as in the middle.
    assert!((at(&f, 60, 40) - at(&f, 86, 40)).abs() < 0.05, "{} vs {}", at(&f, 60, 40), at(&f, 86, 40));
    // The background outside, untouched without glow.
    assert_eq!(f.data[0], [0.0, 0.0, 0.05, 1.0]);
}

#[test]
fn glow_halo_and_moon_only() {
    let g = run(&[CENTRE, SIZE, ("phase", &[180.0])]);
    assert!(at(&g, 100, 40) > 0.02, "glow past the limb");
    let only = run(&[CENTRE, SIZE, ("combine", &[3.0]), ("glow", &[0.0]), ("halo", &[0.0])]);
    assert_eq!(only.data[0], [0.0; 4]);
    assert!(only.data[40 * 120 + 60][3] > 0.99);
    // New moon: no glow at all.
    let n = run(&[CENTRE, SIZE, ("phase", &[0.0]), ("earth", &[0.0])]);
    assert!(at(&n, 100, 40) < 1e-6);
}

/// `MAJESTIC_DUMP=<folder>`: writes a few moons as PPM pictures to look at.
#[test]
fn dump_moons() {
    let Ok(dir) = std::env::var("MAJESTIC_DUMP") else { return };
    for phase in [90.0, 140.0, 180.0] {
        let (w, h) = (360usize, 240usize);
        let mut img = Image::new(w, h);
        let flat = with(PARAMS, [w as f64, h as f64], &[("center", &[180.0, 120.0]), ("size", &[100.0]), ("phase", &[phase])]);
        let mut frame = Frame { width: w, height: h, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for p in &img.data {
            for c in 0..3 {
                out.push((p[c].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            }
        }
        std::fs::write(format!("{dir}/moon_{phase}.ppm"), out).unwrap();
    }
}

#[test]
fn date_phase_and_extra_controls() {
    // Full moon on 2026-01-03 about 10 UTC, new moon on 2026-01-18 about 20 UTC.
    assert!((phase_of(2026, 1, 3, 10.0) - 180.0).abs() < 10.0, "{}", phase_of(2026, 1, 3, 10.0));
    let new = phase_of(2026, 1, 18, 20.0);
    assert!(new.min(360.0 - new) < 10.0, "{new}");
    let base: &[(&str, &[f64])] = &[CENTRE, SIZE];
    let go = |set: &[(&str, &[f64])]| run(&[base, set].concat());
    assert_ne!(go(&[("useDate", &[1.0]), ("day", &[3.0]), ("month", &[1.0])]), go(&[]));
    let plain = go(&[]);
    for (id, v) in [("gamma", 2.0), ("softness", 60.0), ("fringe", 100.0), ("combine", 4.0), ("combine", 5.0)] {
        assert_ne!(go(&[(id, &[v])]), plain, "{id} {v}");
    }
    assert!(go(&[("skyColor", &[0.0, 0.0, 0.4, 1.0])]).data[0][2] > 0.4);
    assert_ne!(go(&[("atmos", &[80.0]), ("atmosSize", &[200.0]), ("turbulence", &[100.0])]), go(&[("atmos", &[80.0]), ("atmosSize", &[200.0])]));
    // Clear Shadow: the night side shows the layer.
    let q = go(&[("phase", &[90.0]), ("rotation", &[0.0]), ("earth", &[0.0]), ("combine", &[5.0]), ("glow", &[0.0]), ("halo", &[0.0])]);
    assert!((q.data[40 * 120 + 45][2] - 0.05).abs() < 0.01);
}

#[test]
fn ring_earth_colour_clock_and_alpha() {
    let base: &[(&str, &[f64])] = &[CENTRE, SIZE, ("phase", &[60.0])];
    let go = |set: &[(&str, &[f64])]| run(&[base, set].concat());
    let plain = go(&[]);
    for (id, v) in [("haloRing", &[1.0][..]), ("haloSat", &[0.0]), ("earthColor", &[0.0, 0.0, 1.0, 1.0])] {
        assert!(go(&[(id, v)]) != plain, "{id}");
    }
    let ring: &[(&str, &[f64])] = &[("haloRing", &[1.0]), ("halo", &[80.0]), ("haloSize", &[150.0])];
    for (id, v) in [("haloInner", 90.0), ("haloOuter", 150.0)] {
        assert!(go(&[ring, &[(id, &[v])]].concat()) != go(ring), "{id}");
    }
    let dated: &[(&str, &[f64])] = &[("useDate", &[1.0])];
    for (id, v) in [("minute", 3000.0), ("gmt", -12.0)] {
        assert!(go(&[dated, &[(id, &[v])]].concat()) != go(dated), "{id}");
    }
    // Affect Alpha 0: the moon on a transparent layer leaves it transparent.
    let mut img = Image::new(120, 80);
    let flat = with(PARAMS, [120.0, 80.0], &[CENTRE, SIZE, ("affectAlpha", &[0.0])]);
    let mut frame = Frame { width: 120, height: 80, pixels: &mut img.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(img.data.iter().all(|p| p[3] == 0.0));
}
