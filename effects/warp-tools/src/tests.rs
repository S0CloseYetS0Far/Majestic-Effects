use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn apply(m: [f64; 9], u: f64, v: f64) -> [f64; 2] {
    let z = m[6] * u + m[7] * v + m[8];
    [(m[0] * u + m[1] * v + m[2]) / z, (m[3] * u + m[4] * v + m[5]) / z]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_WarpTools");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 26 + 21 + 2 + 3 + 5 + 6);
}

#[test]
fn the_homography_hits_all_four_corners_and_inverts() {
    let q = [[10.0, 12.0], [90.0, 5.0], [95.0, 80.0], [3.0, 70.0]];
    let m = square_to_quad(q);
    for (uv, want) in [([0.0, 0.0], q[0]), ([1.0, 0.0], q[1]), ([1.0, 1.0], q[2]), ([0.0, 1.0], q[3])] {
        let got = apply(m, uv[0], uv[1]);
        assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9, "{got:?} {want:?}");
    }
    let inv = invert(m).unwrap();
    let back = apply(inv, 50.0, 40.0);
    let again = apply(m, back[0], back[1]);
    assert!((again[0] - 50.0).abs() < 1e-9 && (again[1] - 40.0).abs() < 1e-9);
}

#[test]
fn corner_pin_to_the_frame_is_the_identity_and_outside_is_empty() {
    let card = test_card(false);
    let (w, h) = (card.width as f64, card.height as f64);
    let same = run(&card, &[("tl", &[0.0, 0.0]), ("tr", &[w, 0.0]), ("bl", &[0.0, h]), ("br", &[w, h])], 0.0);
    let worst = same.data.iter().zip(&card.data).flat_map(|(a, b)| (0..4).map(move |c| (a[c] - b[c]).abs())).fold(0.0f32, f32::max);
    assert!(worst < 1e-3, "{worst}");
    let pinned = run(&card, &[], 0.0);
    assert_eq!(pinned.data[0], [0.0; 4], "outside the quad");
}

#[test]
fn every_mode_renders() {
    let card = test_card(false);
    for (mode, name) in MODES.iter().enumerate() {
        let o = run(&card, &[("mode", &[mode as f64])], 0.7);
        assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())), "{name}");
        assert_ne!(o, card, "{name}");
    }
    // Repeat fills the frame; tilted perspective leaves corners empty.
    let rep = run(&card, &[("mode", &[3.0])], 0.0);
    assert!(rep.data.iter().all(|p| p[3] > 0.0) || card.data.iter().any(|p| p[3] == 0.0));
    let zoom_a = run(&card, &[("mode", &[5.0])], 0.0);
    let zoom_b = run(&card, &[("mode", &[5.0])], 1.0);
    assert_ne!(zoom_a, zoom_b, "it zooms over time");
}

#[test]
fn parallax_strips_slide_each_strip_its_own_way() {
    let card = majestic_core::testing::test_card(false);
    let go = |t: f64| {
        let flat = with(PARAMS, [card.width as f64, card.height as f64], &[("mode", &[6.0]), ("stripSize", &[8.0])]);
        let mut o = card.clone();
        let mut frame = Frame { width: o.width, height: o.height, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
        o
    };
    let (a, b) = (go(0.0), go(0.5));
    assert_ne!(a, card);
    assert_ne!(a, b, "strips drift");
}

#[test]
fn picture_transform_wrap_and_new_controls_change_the_warps() {
    let card = test_card(false);
    let change = |mode: f64, id: &str, v: &[f64]| {
        let base = run(&card, &[("mode", &[mode])], 0.3);
        assert_ne!(run(&card, &[("mode", &[mode]), (id, v)], 0.3), base, "{id} in mode {mode}");
    };
    for mode in 0..8 {
        change(f64::from(mode), "picShiftX", &[9.0]);
        change(f64::from(mode), "picZoom", &[150.0]);
    }
    for (mode, id) in [(0.0, "bulgeX"), (1.0, "roll"), (2.0, "shearX"), (2.0, "scaleY"), (5.0, "twist"), (6.0, "stripAngle"), (6.0, "stripDepth"), (7.0, "fromRotate"), (7.0, "echoBias")] {
        change(mode, id, &[30.0]);
    }
    change(5.0, "zoomCenter", &[20.0, 20.0]);
    // Wrap: tiled corner pin fills the frame, a transform too; No empties what Repeat fills.
    for mode in [0.0, 2.0] {
        let tiled = run(&card, &[("mode", &[mode]), ("wrapMode", &[3.0])], 0.0);
        let plain = run(&card, &[("mode", &[mode])], 0.0);
        let empty = |o: &Image| o.data.iter().filter(|p| p[3] == 0.0).count();
        assert!(empty(&tiled) < empty(&plain), "mode {mode}: {} {}", empty(&tiled), empty(&plain));
    }
    run(&Image::new(1, 1), &[("mode", &[7.0]), ("fromZoom", &[f64::NAN]), ("steps", &[1e300])], 0.0);
    run(&Image::new(0, 0), &[("mode", &[5.0]), ("twist", &[1e300])], 0.0);
}

#[test]
fn many_echo_steps_render_and_the_echo_center_and_amount_count() {
    let card = test_card(false);
    let go = |set: &[(&str, &[f64])]| run(&card, &[&[("mode", &[7.0][..])], set].concat(), 0.0);
    let (a, b) = (go(&[("steps", &[20.0])]), go(&[("steps", &[100.0])]));
    let off: f32 = a.data.iter().zip(&b.data).map(|(p, q)| (p[1] - q[1]).abs()).sum::<f32>() / a.data.len() as f32;
    assert!(off < 0.05, "{off}");
    assert_ne!(go(&[]), go(&[("echoCenter", &[0.0, 0.0])]));
    assert_eq!(go(&[("echoAmount", &[0.0])]), go(&[("fromZoom", &[100.0])]));
}

#[test]
fn tilt_spiral_zoom_and_smooth_change_their_modes() {
    let card = test_card(false);
    let go = |mode: f64, set: &[(&str, &[f64])]| run(&card, &[&[("mode", &[mode][..])], set].concat(), 0.0);
    for (mode, id, v) in [(2.0, "tilt", 30.0), (2.0, "swivel", 30.0), (5.0, "spiral", 2.0), (5.0, "infZoom", 130.0), (4.0, "stretchSmooth", 100.0)] {
        assert_ne!(go(mode, &[]), go(mode, &[(id, &[v])]), "{id}");
    }
    // Zooming by one whole level is the same picture.
    let off = go(5.0, &[]).data.iter().zip(&go(5.0, &[("infZoom", &[200.0])]).data).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0f32, f32::max);
    assert!(off < 0.01, "{off}");
}


#[test]
fn strip_count_size_and_fade_stretch_border_shift_and_vertical_wrap() {
    let card = test_card(false);
    let go = |mode: f64, set: &[(&str, &[f64])]| run(&card, &[&[("mode", &[mode][..]), ("stripSize", &[5.0])], set].concat(), 0.3);
    for (id, v) in [("stripCount", 3.0), ("stripSizeVary", 100.0), ("stripFade", 100.0)] {
        assert_ne!(go(6.0, &[]), go(6.0, &[(id, &[v])]), "{id}");
        assert_ne!(go(6.0, &[("stripAngle", &[20.0])]), go(6.0, &[("stripAngle", &[20.0]), (id, &[v])]), "{id} slanted");
    }
    assert!(go(6.0, &[("stripFade", &[100.0])]).data.iter().zip(&go(6.0, &[]).data).all(|(a, b)| a[3] <= b[3] + 1e-5));
    for (id, v) in [("stretchBorder", 30.0), ("stretchShift", 30.0)] {
        assert_ne!(go(4.0, &[]), go(4.0, &[(id, &[v])]), "{id}");
    }
    // A shifted picture: each axis wraps on its own.
    let (w, h) = (card.width, card.height);
    let shifted: &[(&str, &[f64])] = &[("scale", &[100.0]), ("picShiftX", &[10.0]), ("picShiftY", &[10.0])];
    let off = |wx: f64, wy: f64| go(2.0, &[shifted, &[("wrapMode", &[wx]), ("wrapY", &[wy])]].concat());
    assert_eq!(off(2.0, 0.0), off(2.0, 2.0), "same as Wrap");
    let o = off(2.0, 1.0);
    assert!(o.data[2 * w + w / 2][3] == 0.0 && o.data[(h / 2) * w + 2][3] > 0.0);
    let o = off(1.0, 2.0);
    assert!(o.data[2 * w + w / 2][3] > 0.0 && o.data[(h / 2) * w + 2][3] == 0.0);
    for mode in 0..8 {
        run(&card, &[("mode", &[f64::from(mode)]), ("wrapY", &[3.0]), ("stripCount", &[1e300]), ("stretchShift", &[f64::NAN])], 1.0);
        run(&Image::new(1, 1), &[("mode", &[f64::from(mode)]), ("wrapY", &[2.0]), ("stripSizeVary", &[100.0])], 1.0);
    }
}
