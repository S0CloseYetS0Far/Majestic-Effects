use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

fn pose_at(set: &[(&str, &[f64])], t: f64) -> Pose {
    // Some rotation, at a pace 30 frames a second can follow.
    let set = [&[("rotation", &[1.5][..]), ("frequency", &[6.0][..])], set].concat();
    let flat = with(PARAMS, [200.0, 100.0], &set);
    pose(&Params::new(PARAMS, &flat), t, 1.0)
}

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Shake");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 11 + 16 + 18 + 5);
}

#[test]
fn it_shakes_smoothly_within_the_amplitude_and_repeats() {
    let set = [("amplitude", &[20.0][..])];
    let xs: Vec<f32> = (0..300).map(|i| pose_at(&set, i as f64 / 30.0).offset[0]).collect();
    let max = xs.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(max > 8.0 && max < 40.0, "{max}");
    // Smooth: neighbouring frames are close compared with the range.
    let step = xs.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(step < max * 0.8, "{step} vs {max}");
    assert_eq!(pose_at(&set, 1.234), pose_at(&set, 1.234));
    assert_ne!(pose_at(&[("seed", &[5.0])], 1.234), pose_at(&set, 1.234));
}

#[test]
fn amount_zero_is_still_and_amount_scales() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])], 0.7), card);
    let a = pose_at(&[], 0.7).offset;
    let b = pose_at(&[("amount", &[50.0])], 0.7).offset;
    assert!((b[0] - a[0] / 2.0).abs() < 1e-4 && (b[1] - a[1] / 2.0).abs() < 1e-4);
}

#[test]
fn it_moves_the_picture_and_cover_hides_the_edges() {
    let card = test_card(false);
    let moved = run(&card, &[("amplitude", &[30.0]), ("edges", &[0.0])], 0.8);
    assert_ne!(moved, card);
    // An opaque picture: with cover, no transparent pixels creep in from outside the frame.
    let opaque = Image { width: card.width, height: card.height, data: card.data.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect() };
    let open = run(&opaque, &[("amplitude", &[30.0]), ("edges", &[0.0])], 0.8);
    assert!(open.data.iter().any(|p| p[3] < 0.5), "the edge shows without cover");
    let covered = run(&opaque, &[("amplitude", &[30.0]), ("edges", &[0.0]), ("cover", &[1.0])], 0.8);
    assert!(covered.data.iter().all(|p| p[3] > 0.99));
}

#[test]
fn axes_waves_styles_and_rates_are_separate() {
    let at = |set: &[(&str, &[f64])], t: f64| pose_at(set, t);
    let base = at(&[], 0.7);
    let x = at(&[("ampY", &[0.0])], 0.7);
    assert!(x.offset[1] == 0.0 && x.offset[0] == base.offset[0] && x.turn == base.turn);
    assert_eq!(at(&[("turnFreq", &[300.0])], 0.7).offset, base.offset);
    assert_ne!(at(&[("turnFreq", &[300.0])], 0.7).turn, base.turn);
    assert_ne!(at(&[("zoom", &[20.0]), ("zoomFreq", &[300.0])], 0.7).zoom, at(&[("zoom", &[20.0])], 0.7).zoom);
    // A wave alone: a circle of radius 10.
    let wave: &[(&str, &[f64])] = &[("amplitude", &[0.0]), ("rotation", &[0.0]), ("waveX", &[10.0]), ("waveY", &[10.0])];
    for i in 0..8 {
        let o = at(wave, i as f64 * 0.07).offset;
        assert!((o[0].hypot(o[1]) - 10.0).abs() < 1e-3, "{o:?}");
    }
    assert_eq!(at(&[("phase", &[0.5])], 0.2), at(&[], 0.7));
    // Jumpy holds, then jumps; Twitchy is quiet part of the time.
    let jumpy: &[(&str, &[f64])] = &[("style", &[2.0]), ("frequency", &[2.0])];
    assert_eq!(at(jumpy, 0.05), at(jumpy, 0.45));
    assert_ne!(at(jumpy, 0.05), at(jumpy, 0.55));
    let quiet = (0..300).filter(|i| at(&[("style", &[1.0])], f64::from(*i) / 30.0).offset == [0.0, 0.0]).count();
    assert!(quiet > 40 && quiet < 270, "{quiet}");
}

#[test]
fn motion_blur_separation_and_edges() {
    let mut line = Image::new(128, 64);
    for (i, p) in line.data.iter_mut().enumerate() {
        *p = if (62..66).contains(&(i % 128)) { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] };
    }
    let set: &[(&str, &[f64])] = &[("amplitude", &[0.0]), ("rotation", &[0.0]), ("waveX", &[30.0]), ("waveFreq", &[2.0])];
    let lit = |o: &Image| (0..128).filter(|x| o.data[32 * 128 + x][0] > 0.02).count();
    let sharp = run(&line, set, 0.0);
    let mut blur = set.to_vec();
    blur.extend_from_slice(&[("motionBlur", &[1.0][..]), ("blurLength", &[100.0])]);
    assert!(lit(&run(&line, &blur, 0.0)) > lit(&sharp) + 5);
    let mut rgb = set.to_vec();
    rgb.push(("rgbSplit", &[50.0]));
    let o = run(&line, &rgb, 0.1);
    assert!(o.data.iter().any(|p| (p[0] - p[2]).abs() > 0.5) && o.data.iter().all(|p| p[3] > 0.99));
    // Mirror and tile fill what transparent edges leave empty, differently.
    let card = test_card(false);
    let shift: &[(&str, &[f64])] = &[("amplitude", &[0.0]), ("rotation", &[0.0]), ("waveX", &[20.0]), ("waveFreq", &[1.0])];
    let edge = |e: f64| {
        let v = [e];
        let mut s = shift.to_vec();
        s.push(("edges", &v[..]));
        run(&card, &s, 0.25)
    };
    assert_ne!(edge(2.0), edge(1.0));
    assert_ne!(edge(3.0), edge(2.0));
}

#[test]
fn per_axis_rates_drift_bias_distance_and_colors() {
    let at = |set: &[(&str, &[f64])], t: f64| pose_at(set, t);
    let base = at(&[], 0.7);
    let x = at(&[("xFreq", &[300.0])], 0.7);
    assert!(x.offset[0] != base.offset[0] && x.offset[1] == base.offset[1]);
    assert_ne!(at(&[("drift", &[100.0])], 0.7).offset, base.offset);
    let b = at(&[("centerBias", &[3.0])], 0.7);
    assert!(b.offset[0].abs() < base.offset[0].abs());
    assert!((at(&[("zDist", &[2.0])], 0.7).zoom - base.zoom / 2.0).abs() < 1e-5);
    let still = |s: f64| (0..300).filter(|i| at(&[("style", &[1.0]), ("stillness", &[s])], f64::from(*i) / 30.0).offset == [0.0, 0.0]).count();
    assert!(still(100.0) > still(50.0) && still(0.0) < still(50.0));
    // Each colour's amount, time offset and wander pull the channels apart.
    let card = test_card(false);
    let split = |id: &'static str, v: f64| {
        let v = [v];
        let o = run(&card, &[(id, &v[..])], 0.7);
        assert_ne!(o, run(&card, &[], 0.7), "{id}");
    };
    split("redAmp", 200.0);
    split("bluePhase", 0.2);
    split("rgbRandom", 100.0);
}

#[test]
fn turn_and_zoom_waves_and_vertical_edges() {
    let set: &[(&str, &[f64])] = &[("amplitude", &[0.0]), ("rotation", &[0.0]), ("waveTurn", &[5.0]), ("waveZoom", &[20.0])];
    let at = |extra: &[(&str, &[f64])]| pose_at(&[set, extra].concat(), 0.1);
    let plain = at(&[]);
    for (id, v) in [("waveFreqTurn", 200.0), ("wavePhaseTurn", 90.0)] {
        assert!(at(&[(id, &[v])]).turn != plain.turn && at(&[(id, &[v])]).zoom == plain.zoom, "{id}");
    }
    for (id, v) in [("waveFreqZoom", 200.0), ("wavePhaseZoom", 90.0)] {
        assert!(at(&[(id, &[v])]).zoom != plain.zoom && at(&[(id, &[v])]).turn == plain.turn, "{id}");
    }
    let shaken = |e: f64, v: f64| run(&Image { width: 64, height: 48, data: vec![[0.5, 0.5, 0.5, 1.0]; 3072] }, &[("amplitude", &[30.0]), ("edges", &[e]), ("edgesY", &[v])], 0.37);
    assert_eq!(shaken(2.0, 0.0), shaken(2.0, 3.0), "the same as Edges");
    let empty = |o: &Image| o.data.iter().filter(|p| p[3] < 0.99).count();
    let (both, one, none) = (empty(&shaken(2.0, 0.0)), empty(&shaken(2.0, 1.0)), empty(&shaken(0.0, 0.0)));
    assert!(both == 0 && one > 0 && one < none, "{both} {one} {none}");
}

#[test]
fn colours_shaken_alike_match_the_plain_average() {
    // The same moves (red's a hair larger) read colour by colour and at once, with every edge.
    let img = test_card(false);
    for edges in 0..4 {
        let e = [f64::from(edges)];
        let set: &[(&str, &[f64])] = &[("amplitude", &[25.0]), ("rotation", &[8.0]), ("motionBlur", &[1.0]), ("blurLength", &[200.0]), ("edges", &e)];
        let whole = run(&img, set, 0.37);
        let apart = run(&img, &[set, &[("redAmp", &[100.0001])]].concat(), 0.37);
        let most = whole.data.iter().zip(&apart.data).flat_map(|(a, b)| (0..4).map(move |c| (a[c] - b[c]).abs())).fold(0.0, f32::max);
        assert!(most < 0.01, "edges {edges}: {most}");
    }
}

#[test]
fn the_plain_part_of_a_row_is_inside() {
    let size = [100.0, 50.0];
    for (q, step) in [([-20.0, 10.0], [0.9, 0.1]), ([120.0, 30.0], [-1.1, 0.0]), ([5.0, 70.0], [1.0, -0.4]), ([5.0, 60.0], [1.0, 0.0])] {
        let r = inside(q, step, size, 100);
        for i in 0..100 {
            let at = [q[0] + step[0] * i as f32, q[1] + step[1] * i as f32];
            let within = (0..2).all(|k| at[k] >= 0.5 && at[k] <= size[k] - 0.5);
            assert!(!r.contains(&i) || within, "{q:?} {i}");
            let well = (0..2).all(|k| at[k] >= 1.1 && at[k] <= size[k] - 1.1);
            assert!(r.contains(&i) || !well, "{q:?} {i}");
        }
    }
}
