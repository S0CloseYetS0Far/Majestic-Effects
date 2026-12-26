use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::sample::bilinear_edge;
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

/// With transparent edges, unless `set` picks others.
fn run(img: &Image, scale: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], &[&[("edges", &[0.0][..])][..], set].concat());
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

/// A transparent frame with one opaque white `r`-pixel square centred near (`x`, `y`).
fn dot(w: usize, h: usize, x: usize, y: usize, r: usize) -> Image {
    let mut img = Image::new(w, h);
    for yy in y.saturating_sub(r / 2)..(y + r.div_ceil(2)).min(h) {
        for xx in x.saturating_sub(r / 2)..(x + r.div_ceil(2)).min(w) {
            img.data[yy * w + xx] = [1.0; 4];
        }
    }
    img
}

/// Total of channel `ch` over the image.
fn total(img: &Image, ch: usize) -> f64 {
    img.data.iter().map(|p| p[ch] as f64).sum()
}

/// Centre of mass (x, y) of channel `ch`.
fn centroid(img: &Image, ch: usize) -> [f64; 2] {
    let (mut sx, mut sy, mut s) = (0.0, 0.0, 0.0);
    for (i, p) in img.data.iter().enumerate() {
        let v = p[ch] as f64;
        sx += v * ((i % img.width) as f64 + 0.5);
        sy += v * ((i / img.width) as f64 + 0.5);
        s += v;
    }
    [sx / s, sy / s]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_SpeedBlur");
    assert_eq!(v["category"], "Majestic VFX");
    // 8 one-value parameters and one point.
    assert_eq!(flat_len(PARAMS), 37);
}

#[test]
fn no_motion_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, 1.0, &[("length", &[0.0])]), card);
    assert_eq!(run(&card, 1.0, &[("mix", &[0.0])]), card);
    assert_eq!(run(&card, 1.0, &[("type", &[1.0]), ("zoom", &[0.0])]), card);
    assert_eq!(run(&card, 1.0, &[("type", &[2.0]), ("spin", &[0.0])]), card);
}

#[test]
fn passes_reproduce_the_direct_average() {
    // The pass trick must equal averaging all 4^m samples directly (away from the edges,
    // where the passes see transparency the direct sum doesn't).
    let card = test_card(false);
    for (motion, t0, span) in [
        (Motion::Directional(direction(60.0)), -6.0, 12.0),
        (Motion::Zoom([20.0, 14.0]), -0.15, 0.3),
        (Motion::Spin([24.0, 16.0]), 0.0, 0.4),
    ] {
        let passes = 2;
        let n = 16;
        let delta = span / (n - 1) as f64;
        let fast = speed_blur(&card, motion, t0, t0 + span, passes, Edge::Repeat);
        let mut worst = 0.0f32;
        for y in 10..22 {
            for x in 14..30 {
                let mut acc = [0.0f32; 4];
                for k in 0..n {
                    let m = motion.affine(t0 + k as f64 * delta);
                    let c = motion.center();
                    let (dx, dy) = (x as f64 + 0.5 - c[0], y as f64 + 0.5 - c[1]);
                    let sx = c[0] + m[0] as f64 * dx + m[1] as f64 * dy + m[4] as f64;
                    let sy = c[1] + m[2] as f64 * dx + m[3] as f64 * dy + m[5] as f64;
                    let s = bilinear_edge(&card, sx, sy, Edge::Repeat);
                    for ch in 0..4 {
                        acc[ch] += s[ch] / n as f32;
                    }
                }
                let got = fast.data[y * card.width + x];
                for ch in 0..4 {
                    worst = worst.max((got[ch] - acc[ch]).abs());
                }
            }
        }
        // Bilinear sampling of an already-sampled pass blurs a little more than one direct
        // sample, so they agree closely but not exactly.
        assert!(worst < 0.08, "{motion:?}: {worst}");
    }
}

#[test]
fn running_sums_match_dense_sampling() {
    // The sheared running-sum blur against brute force: 2000 bilinear samples along the
    // streak, for several angles (mostly horizontal, mostly vertical, diagonal, backwards).
    let mut card = test_card(false);
    majestic_core::blur::gaussian(&mut card, 0.8, 0.8); // the brute force needs smooth input
    for (deg, lo, hi) in [
        (90.0, -5.0, 5.0),
        (70.0, -6.0, 6.0),
        (135.0, 0.0, 9.0),
        (10.0, -4.0, 7.0),
        (250.0, -3.0, 3.0),
    ] {
        let d = direction(deg);
        for edge in [Edge::Transparent, Edge::Repeat] {
            let fast = directional_blur(&card, d, lo, hi, edge);
            let mut worst = 0.0f32;
            for y in 0..card.height {
                for x in 0..card.width {
                    let n = 2000;
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let t = lo + (hi - lo) * (k as f64 + 0.5) / n as f64;
                        let s = bilinear_edge(
                            &card,
                            x as f64 + 0.5 + t * d[0],
                            y as f64 + 0.5 + t * d[1],
                            edge,
                        );
                        for c in 0..4 {
                            acc[c] += s[c] / n as f32;
                        }
                    }
                    let got = fast.data[y * card.width + x];
                    // Where a streak leaves the frame the two treat the outside slightly
                    // differently (cells vs bilinear, and Repeat extends the sheared row rather
                    // than the frame's corner), so compare streaks that stay inside it.
                    let inside = |t: f64| {
                        let (px, py) = (x as f64 + 0.5 + t * d[0], y as f64 + 0.5 + t * d[1]);
                        px > 1.0
                            && py > 1.0
                            && px < card.width as f64 - 1.0
                            && py < card.height as f64 - 1.0
                    };
                    if inside(lo) && inside(hi) {
                        for c in 0..4 {
                            worst = worst.max((got[c] - acc[c]).abs());
                        }
                    }
                }
            }
            assert!(worst < 0.05, "{deg}° {edge:?}: {worst}");
        }
    }
}

#[test]
fn polar_blurs_match_dense_sampling() {
    // Zoom and Spin by rings/rays and splatting, against brute force: 2000 samples along each
    // pixel's own path (Spin uniformly in angle, Zoom uniformly in distance).
    let mut card = test_card(false);
    majestic_core::blur::gaussian(&mut card, 0.8, 0.8);
    let c = [22.0, 15.0];
    for (motion, lo, hi) in [
        (Motion::Spin(c), -0.3, 0.3),
        (Motion::Spin(c), 0.0, 1.0),
        (Motion::Zoom(c), -0.2, 0.15),
        (Motion::Zoom(c), -0.5, 0.0),
    ] {
        for edge in [Edge::Transparent, Edge::Repeat] {
            let fast = polar::blur(&card, motion, lo, hi, edge);
            let (mut worst, mut sum, mut count) = (0.0f32, 0.0f64, 0usize);
            for y in 0..card.height {
                for x in 0..card.width {
                    let (dx, dy) = (x as f64 + 0.5 - c[0], y as f64 + 0.5 - c[1]);
                    let n = 2000;
                    let point = |k: usize| {
                        let u = lo + (hi - lo) * (k as f64 + 0.5) / n as f64;
                        match motion {
                            Motion::Spin(_) => (
                                c[0] + dx * u.cos() - dy * u.sin(),
                                c[1] + dx * u.sin() + dy * u.cos(),
                            ),
                            _ => {
                                let f =
                                    lo.exp() + (hi.exp() - lo.exp()) * (k as f64 + 0.5) / n as f64;
                                (c[0] + dx * f, c[1] + dy * f)
                            }
                        }
                    };
                    // Compare where the whole path stays inside the frame.
                    let inside = |(px, py): (f64, f64)| {
                        px > 1.0
                            && py > 1.0
                            && px < card.width as f64 - 1.0
                            && py < card.height as f64 - 1.0
                    };
                    if !(0..n).step_by(50).all(|k| inside(point(k))) || (dx * dx + dy * dy) < 4.0 {
                        continue;
                    }
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let (px, py) = point(k);
                        let s = bilinear_edge(&card, px, py, edge);
                        for ch in 0..4 {
                            acc[ch] += s[ch] / n as f32;
                        }
                    }
                    let got = fast.data[y * card.width + x];
                    for ch in 0..4 {
                        let d = (got[ch] - acc[ch]).abs();
                        worst = worst.max(d);
                        sum += d as f64;
                        count += 1;
                    }
                }
            }
            assert!(count > 200, "{motion:?}: only {count} values compared");
            let mean = sum / count as f64;
            // Splatting softens about as much as one extra bilinear resampling, which shows
            // most right at the test card's hard bright edges.
            assert!(
                worst < 0.13 && mean < 0.012,
                "{motion:?} {lo}..{hi} {edge:?}: worst {worst}, mean {mean}"
            );
        }
    }
}

#[test]
fn directional_blur_streaks_along_the_direction_and_keeps_the_light() {
    let img = dot(101, 41, 50, 20, 1);
    let out = run(&img, 1.0, &[("length", &[30.0])]);
    assert!(
        (total(&out, 0) - 1.0).abs() < 1e-3,
        "light is conserved: {}",
        total(&out, 0)
    );
    // A 30 px horizontal streak centred on the dot, 1 px tall.
    let row = &out.data[20 * 101..21 * 101];
    assert!(row[50][0] > 0.0 && row[38][0] > 0.0 && row[62][0] > 0.0);
    assert_eq!(row[30][0], 0.0);
    assert_eq!(row[70][0], 0.0);
    assert!(out.data[18 * 101 + 50][0] < 1e-6, "no vertical spread");
    // Evenly spread: a shutter is open for the whole move.
    assert!((row[45][0] - row[55][0]).abs() < 0.01);
    let c = centroid(&out, 0);
    assert!(
        (c[0] - 50.5).abs() < 0.3 && (c[1] - 20.5).abs() < 0.01,
        "{c:?}"
    );
    // 0° streaks vertically.
    let up = run(&img, 1.0, &[("length", &[20.0]), ("direction", &[0.0])]);
    assert!(up.data[12 * 101 + 50][0] > 0.0 && up.data[20 * 101 + 44][0] < 1e-6);
}

#[test]
fn trailing_puts_the_streak_behind_the_motion() {
    let img = dot(101, 21, 50, 10, 1);
    // Moving right (90°): the trail is on the left.
    let out = run(&img, 1.0, &[("length", &[20.0]), ("smear", &[1.0])]);
    let c = centroid(&out, 0);
    assert!((c[0] - 40.5).abs() < 0.5, "{c:?}");
    assert_eq!(out.data[10 * 101 + 55][0], 0.0);
}

#[test]
fn zoom_streaks_radially_and_leaves_the_centre_sharp() {
    let img = dot(81, 81, 70, 40, 2);
    let out = run(
        &img,
        1.0,
        &[
            ("type", &[1.0]),
            ("zoom", &[30.0]),
            ("center", &[40.0, 40.0]),
        ],
    );
    // Spread along the line to the centre (y = 40) …
    assert!(
        out.data[40 * 81 + 66][0] > 0.0
            && out.data[40 * 81 + 75][0] > 0.0
            && out.data[40 * 81 + 62][0] < 1e-6
    );
    // … but not across it.
    assert!(out.data[34 * 81 + 70][0] < 1e-3);
    // Trailing: streaks point away from the centre, so nothing lands nearer the centre.
    let out = run(
        &img,
        1.0,
        &[
            ("type", &[1.0]),
            ("zoom", &[30.0]),
            ("center", &[40.0, 40.0]),
            ("smear", &[1.0]),
        ],
    );
    assert!(out.data[40 * 81 + 66][0] < 1e-6 && out.data[40 * 81 + 78][0] > 0.0);
    // The pixel at the centre doesn't move.
    let mid = dot(81, 81, 40, 40, 1);
    let out = run(
        &mid,
        1.0,
        &[
            ("type", &[1.0]),
            ("zoom", &[50.0]),
            ("center", &[40.5, 40.5]),
        ],
    );
    assert!(out.data[40 * 81 + 40][0] > 0.9);
}

#[test]
fn spin_streaks_along_circles_around_the_centre() {
    let img = dot(81, 81, 70, 40, 1);
    let c = [40.5, 40.5];
    let out = run(
        &img,
        1.0,
        &[("type", &[2.0]), ("spin", &[40.0]), ("center", &c[..])],
    );
    // Every lit pixel stays about 30 px from the centre.
    for (i, p) in out.data.iter().enumerate() {
        if p[0] > 0.01 {
            let (x, y) = ((i % 81) as f64 + 0.5, (i / 81) as f64 + 0.5);
            let r = ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt();
            assert!((r - 30.0).abs() < 1.6, "({x}, {y}) is {r} from the centre");
        }
    }
    // A 40° arc of radius 30 is 21 px long: it reaches well above and below the dot.
    assert!(out.data[32 * 81 + 69][0] > 0.0 && out.data[48 * 81 + 69][0] > 0.0);
    // Trailing behind a clockwise spin: at 3 o'clock, clockwise is downward, so the trail is
    // above the dot.
    let out = run(
        &img,
        1.0,
        &[
            ("type", &[2.0]),
            ("spin", &[40.0]),
            ("center", &c[..]),
            ("smear", &[1.0]),
        ],
    );
    let cy = centroid(&out, 0)[1];
    assert!(cy < 37.0, "trail centre at y = {cy}");
}

#[test]
fn long_blurs_stay_smooth() {
    // 4096 samples across a 1000 px streak behind a small soft light: no gaps or bands.
    for len in [1000.0, 300.0, 60.0] {
        let mut img = dot(1200, 3, 600, 1, 3);
        majestic_core::blur::gaussian(&mut img, 0.7, 0.0);
        let out = run(&img, 1.0, &[("length", &[len])]);
        let row = &out.data[1200..2400];
        let half = (len / 2.0) as usize;
        let lit: Vec<f32> = row[600 - half + 6..600 + half - 6]
            .iter()
            .map(|p| p[0])
            .collect();
        let (lo, hi) = lit
            .iter()
            .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(
            lo > 0.0 && hi / lo < 1.1,
            "{len} px: streak brightness {lo}..{hi}"
        );
    }
}

#[test]
fn repeat_edges_keep_full_frame_footage_opaque() {
    let full = Image {
        width: 40,
        height: 20,
        data: vec![[0.5, 0.4, 0.3, 1.0]; 800],
    };
    let out = run(&full, 1.0, &[("length", &[25.0]), ("edges", &[1.0])]);
    assert!(max_diff(&out, &full) < 1e-5);
    // Transparent edges fade the frame's sides.
    let out = run(&full, 1.0, &[("length", &[25.0])]);
    assert!(out.data[10 * 40][3] < 0.8 && (out.data[10 * 40 + 20][3] - 1.0).abs() < 1e-5);
}

#[test]
fn half_resolution_blurs_half_as_many_pixels() {
    let img = dot(81, 5, 40, 2, 1);
    let out = run(&img, 0.5, &[("length", &[40.0])]);
    let row = &out.data[2 * 81..3 * 81];
    assert!(
        row[31][0] > 0.0 && row[49][0] > 0.0,
        "20 buffer pixels at Half"
    );
    assert_eq!(row[28][0], 0.0);
    assert_eq!(row[52][0], 0.0);
}

#[test]
fn pixels_stay_valid_premultiplied() {
    let card = test_card(true);
    for set in [
        &[("length", &[17.0][..])][..],
        &[("type", &[1.0]), ("zoom", &[60.0])],
        &[("type", &[2.0]), ("spin", &[90.0]), ("mix", &[40.0])],
    ] {
        let out = run(&card, 1.0, set);
        for p in &out.data {
            assert!((0.0..=1.0 + 1e-5).contains(&p[3]), "{p:?}");
            assert!(p[0] >= 0.0 && p[1] >= 0.0 && p[2] >= 0.0);
        }
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("length", &[f64::NAN][..])][..],
        &[("length", &[1e300]), ("direction", &[f64::INFINITY])],
        &[("type", &[1.0]), ("center", &[f64::NAN, 1e300])],
        &[
            ("type", &[2.0]),
            ("spin", &[1e9]),
            ("center", &[-1e30, 1e30]),
        ],
        &[("type", &[7.0]), ("smear", &[-4.0])],
    ] {
        let out = run(&card, 1.0, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    let mut tiny = Image::new(1, 1);
    tiny.data[0] = [1.0; 4];
    run(&tiny, 1.0, &[("length", &[100.0])]);
    run(&Image::new(0, 0), 1.0, &[]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    let set: &[(&str, &[f64])] = &[("type", &[2.0]), ("spin", &[25.0])];
    assert_eq!(run(&card, 1.0, set), run(&card, 1.0, set));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn vertical_edges_wrap_on_their_own() {
    let card = test_card(false);
    let (w, h) = (card.width, card.height);
    // "Same As Edges" and the same choice spelled out are one picture.
    for (kind, e) in [(0.0, 2.0), (1.0, 1.0), (3.0, 3.0)] {
        let base: &[(&str, &[f64])] = &[("type", &[kind]), ("edges", &[e])];
        assert_eq!(run(&card, 1.0, base), run(&card, 1.0, &[base, &[("edgesY", &[e + 1.0])]].concat()));
    }
    // Sideways blur, repeated across, transparent down: the sides stay solid.
    let flat = Image { width: w, height: h, data: vec![[0.5, 0.5, 0.5, 1.0]; w * h] };
    for kind in [0.0, 1.0, 2.0, 3.0] {
        let o = run(&flat, 1.0, &[("type", &[kind]), ("direction", &[0.0]), ("edges", &[0.0]), ("edgesY", &[2.0])]);
        assert!(o.data.iter().all(|p| p[3] <= 1.001 && p.iter().all(|v| v.is_finite())), "{kind}");
    }
    // Up-down blur: the top row is solid only when the vertical edges say so.
    let top = |ey: f64| run(&flat, 1.0, &[("direction", &[0.0]), ("length", &[20.0]), ("edges", &[0.0]), ("edgesY", &[ey])]).data[w / 2][3];
    assert!(top(0.0) < 0.9 && (top(2.0) - 1.0).abs() < 1e-3 && (top(3.0) - 1.0).abs() < 1e-3, "{} {}", top(0.0), top(2.0));
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&Image::new(w, h), 1.0, &[("type", &[3.0]), ("edgesY", &[3.0])]);
        run(&Image::new(w, h), 1.0, &[("edgesY", &[4.0])]);
    }
}

#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "directional_default",
            summary(&run(&card, 1.0, &[("length", &[12.0])]), 1.0),
        ),
        (
            "directional_trailing_repeat",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("length", &[9.0]),
                        ("direction", &[135.0]),
                        ("smear", &[1.0]),
                        ("edges", &[1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "zoom",
            summary(
                &run(
                    &card,
                    1.0,
                    &[
                        ("type", &[1.0]),
                        ("zoom", &[35.0]),
                        ("center", &[14.0, 10.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "spin_mix",
            summary(
                &run(
                    &card,
                    1.0,
                    &[("type", &[2.0]), ("spin", &[30.0]), ("mix", &[70.0])],
                ),
                1.0,
            ),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "directional_default",
        "0a0716aa110a20f4140a21ff180a21ff1b0a21ff1e0a21ff210a21ff240a21ff270a21ff23081bd4160510800702052a0f0c1faa413d52f4716b7cff746b7cff4b3d54ff27102bff460d23ff680f1fff6b0f1fff470b1cd41a0513800702072a211e32aa737083f4c1bfc9ffc4bfc9ff7b7085ff3d2240ff6a0f23ffac1419ffaf1419ff6b0e1bd41f0615800702082a0f0c27aa413d5cf4716b85ff746b85ff4b3d5fff271038ff460d2eff680f28ff6b0f28ff470b25d41a0519800702092a0a0727aa110a38f4140a3aff180a3aff1b0a3aff1e0a3aff210a3aff240a3aff270a3aff230831d416051d8007020a2a0d1a2caa184441f4216b45ff257e46ff277e46ff287e46ff296b45ff294443ff291e42ff230836d41605208007020b2a090f2480102434b7153837bf194237bf1a4237bf1c4237bf1d3837bf1d2536bf1e1135bf1a062c9f10041b600601092009062d950f0941d6120944df150944df170944df1a0944df1d0944df200944df230944df1e0739ba1304227007010b25",
    ),
    (
        "directional_trailing_repeat",
        "2e2940ff767180ff736c7bff1c0d28ff1d0a26ff360c23ff72101cff620e1eff2c0a26ff1c0617a004010314000000003e3954ffc0bec6ffe8e7eaff6e637aff1d0a2cff380c29ffb71516ffd71713ff5f0e25ff1c061ba00401031400000000130d35ff888498ffb5b0beff6e637eff220f37ff230a32ff6b0f27ffad141dff6b0f28ff1c061fa00401041400000000100a39ff160d3bff3c3159ff2e204bff1d0a39ff200a39ff260a39ff380b36ff390b37ff1c0623a00401041400000000184242ff1e5943ff205943ff225943ff245943ff265943ff252141ff270a40ff2a0a40ff1c0627a004010514000000000f123ad41b583dd41e643dd420643dd421643dd422643dd4235b3dd421143ad423083ad41906279404010514000000000d083ecd100a3ecd130d3ecd160d3ecd180d3ecd1b0d3ecd1d0d3ecd200a3ecd22083ecd140522730201040e00000000100a4ffc130a4ffc170a4ffc1a0a4ffc1d0a4ffc200a4ffc230a4ffc260a4ffc2a0a4ffc1b06319e0301061300000000",
    ),
    (
        "zoom",
        "0a0718b70f091dd9130a1ed8150a1ed617091cd819091dd91c091dda1f091cd922091cd91f0819be13050f71070206290b081fca211a35ff9d99a4ffa09aa5ff251530ff1e0a27ff320b25ff76101dff79101dff470b1cd317051273070207290b0824ca4c4862fff8f8f9fffbfbfcff524560ff1e0a2eff4f0d27ffd51713ffbc1517ff5b0c1dd318051473070207290b0829ca211a42ff9d99abffa09aadff25153dff1e0a34ff320b31ff761026ff791026ff470b25d317051773070208290b082eca110a3bff160e3cff1a103cff1b0c3bff1e0c3bff210c3bff250a3bff280a3bff230830d314051a73070209290b0833ca162e42fa216d44fb236c44fa256d44fb266e44fa286844fb262541fa270a40fb230835d214051c7307020a2909072ea7153a3bcc194d3ccd1b4d3ccd1d4d3ccd1e4d3ccc204d3ccd21433ccd20113acd1c0730ad12041c6907020b290705257b0a0729890b0729890d0829890e072989100729891208298a130729891506298a160527830e03174f0501081b",
    ),
    (
        "spin_mix",
        "090716a50e091dd6170f23e0261b2eea1c0d23f31d0a21fb200a21fa22091fed23091de023081bce0f030b54000000010d0923e1140d2aff9b96a2ffa9a3adff3e3048ff1e0a28ff2b0b26ff82111bff7b101cff2c0a27fe1806148a010001070d0a2bf13f3957ffeae9edfff7f7f8ff564a64ff1e0a2eff2a0b2cffe41811fff1190fff3e0c2bff1906198e000000020e0a34fc221c44ff918da2ff918aa0ff1f0f39ff1e0a34ff230a33ff971220ffa0131fff360b32ff19061c8c000000000e0a3afc141b3cff1f2043ff1c133eff1b0b3bff1e0a3bff210a3aff250a3aff2c0b39ff2b0a3aff18051f87000000000d093ae4183e40f4216f44f9257c45fd288546ff298146ff2a7545ff283f43ff270a40ff2a0a40fd1605207d000000000a0734b8111c3acc18473ac8194438c11a3f37be1c4237c01f4938c41e1d38c71f0837c9220838cb11041b5f01000103080529890b0732a50e0835af12083abe16083fcd1a0942d81c0941d61d083ecb1e083ac11e0736b30d03174a00000001",
    ),
];

/// The centroid and light of a dot blurred From - To.
fn moved(set: &[(&str, &[f64])]) -> ([f64; 2], f64) {
    let mut all: Vec<(&str, &[f64])> = vec![("type", &[3.0]), ("toDist", &[1.0])];
    all.extend_from_slice(set);
    let out = run(&dot(101, 101, 70, 50, 2), 1.0, &all);
    (centroid(&out, 0), total(&out, 0))
}

#[test]
fn from_to_moves_the_picture_between_its_two_poses() {
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1.0 && (a[1] - b[1]).abs() < 1.0;
    let still = moved(&[]);
    // Half way along a shift, at the end of it (both poses the same), and nearer the To end.
    assert!(near(moved(&[("toX", &[20.0])]).0, [still.0[0] + 10.0, still.0[1]]));
    assert!(near(moved(&[("toX", &[20.0]), ("fromX", &[20.0])]).0, [still.0[0] + 20.0, still.0[1]]));
    assert!(moved(&[("toX", &[20.0]), ("bias", &[90.0])]).0[0] > still.0[0] + 12.0);
    // A quarter turn clockwise: right to bottom, on average between them.
    let c = moved(&[("toRotate", &[90.0])]).0;
    let r = 20.0 * std::f64::consts::FRAC_PI_4.sin() / std::f64::consts::FRAC_PI_4;
    let d = r * std::f64::consts::FRAC_PI_4.cos();
    assert!(near(c, [50.0 + d, 50.0 + d]), "{c:?}");
    // Nearer is larger: from the centre outwards, and more light.
    let (c, light) = moved(&[("fromDist", &[0.8]), ("toDist", &[0.8])]);
    assert!(near(c, [50.0 + 20.0 / 0.8, 50.0]) && light > still.1 * 1.4, "{c:?}");
}

#[test]
fn reflect_and_tile_bring_the_other_side_in() {
    // A dot at the right edge, blurred sideways: tiling brings it in on the left.
    let img = dot(64, 32, 62, 16, 1);
    let left = |e: f64| {
        let o = run(&img, 1.0, &[("length", &[20.0]), ("edges", &[e])]);
        o.data[16 * 64 + 3][0]
    };
    assert!(left(2.0) > 0.01 && left(3.0) < 1e-4 && left(0.0) < 1e-4);
}

#[test]
fn from_to_keeps_the_picture_that_comes_in_from_outside_the_from_pose() {
    let solid = Image { width: 64, height: 48, data: vec![[1.0; 4]; 64 * 48] };
    // From shifted 20 px right, to in place: the left edge is covered for part of the way.
    let o = run(&solid, 1.0, &[("type", &[3.0]), ("toDist", &[1.0]), ("fromX", &[20.0])]);
    let a = o.data[24 * 64 + 5][3];
    assert!((a - 0.275).abs() < 0.05, "covered for 5.5 of the 20 px: {a}");
    // Reflected edges fill it.
    let o = run(&solid, 1.0, &[("type", &[3.0]), ("toDist", &[1.0]), ("fromX", &[20.0]), ("edges", &[3.0])]);
    assert!((o.data[24 * 64 + 5][3] - 1.0).abs() < 1e-3);
    // A long, barely zooming path stays where a plain shift would put it.
    let near = moved(&[("toX", &[20.0]), ("toDist", &[1.000001])]);
    assert!((near.0[0] - moved(&[("toX", &[20.0])]).0[0]).abs() < 0.5, "{near:?}");
    // Very long and many turns: finite.
    let o = run(&solid, 1.0, &[("type", &[3.0]), ("toRotate", &[36000.0]), ("toX", &[30000.0]), ("toDist", &[0.01]), ("bias", &[90.0])]);
    assert!(o.data.iter().all(|p| p.iter().all(|v| v.is_finite())));
}

#[test]
fn highlight_streaks_add_light_only_from_bright_things() {
    let mut img = Image { width: 64, height: 32, data: vec![[0.3, 0.3, 0.3, 1.0]; 64 * 32] };
    img.data[16 * 64 + 32] = [1.0; 4];
    let at = |o: &Image, x: usize| o.data[16 * 64 + x][0];
    let base: &[(&str, &[f64])] = &[("length", &[20.0]), ("direction", &[90.0])];
    let plain = run(&img, 1.0, base);
    let added = run(&img, 1.0, &[base, &[("streaks", &[400.0])]].concat());
    assert!(at(&added, 38) > at(&plain, 38) + 0.01 && (at(&added, 5) - at(&plain, 5)).abs() < 1e-4);
    let screen = run(&img, 1.0, &[base, &[("streaks", &[400.0]), ("streakMode", &[1.0])]].concat());
    assert!(at(&screen, 38) > at(&plain, 38) && at(&screen, 38) < at(&added, 38));
    let sharp = run(&img, 1.0, &[base, &[("streaks", &[100.0]), ("streakOver", &[1.0])]].concat());
    assert!(at(&sharp, 32) > 0.99 && at(&sharp, 38) > 0.31);
    let none = run(&img, 1.0, &[base, &[("streaks", &[400.0]), ("streakThreshold", &[100.0])]].concat());
    assert!(max_diff(&none, &plain) < 1e-5);
}

#[test]
fn shift_per_colour_length_and_shape() {
    let img = dot(64, 32, 32, 16, 1);
    let go = |set: &[(&str, &[f64])]| run(&img, 1.0, &[&[("direction", &[90.0][..]), ("length", &[10.0])], set].concat());
    let cx = |o: &Image, c: usize| centroid(o, c)[0];
    let plain = go(&[]);
    assert!((cx(&go(&[("shift", &[8.0])]), 0) - cx(&plain, 0) - 8.0).abs() < 0.5);
    let red = go(&[("redShift", &[6.0])]);
    assert!((cx(&red, 0) - cx(&red, 1) - 6.0).abs() < 0.5);
    let long = go(&[("blueLength", &[300.0])]);
    assert!(long.data[16 * 64 + 45][2] > 0.0 && long.data[16 * 64 + 45][0] == 0.0);
    // Triangle and Gauss fall off from the middle.
    let tri = go(&[("shape", &[1.0])]);
    assert!(tri.data[16 * 64 + 32][0] > tri.data[16 * 64 + 39][0] * 2.0 && tri.data[16 * 64 + 39][0] > 0.0);
    assert_ne!(go(&[("shape", &[2.0])]), tri);
    // A shift works without any length.
    assert!((cx(&go(&[("length", &[0.0]), ("shift", &[5.0])]), 0) - cx(&img, 0) - 5.0).abs() < 0.5);
}

#[test]
fn whole_turns_keep_the_shift() {
    let img = dot(64, 64, 32, 32, 2);
    let set: &[(&str, &[f64])] = &[("type", &[3.0]), ("fromDist", &[1.0]), ("toDist", &[1.0]), ("toRotate", &[360.0]), ("toX", &[16.0])];
    let out = run(&img, 1.0, set);
    let same = run(&img, 1.0, &set[..4]);
    assert!(total(&out, 3) > 0.0 && max_diff(&out, &same) > 0.01);
    assert!(centroid(&out, 3)[0] > centroid(&same, 3)[0] + 1.0);
}

#[test]
fn black_and_white_output_has_no_colour() {
    let out = run(&test_card(false), 1.0, &[("colour", &[1.0])]);
    assert!(out.data.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
}

#[test]
fn big_long_streaks_stay_sharp_where_nothing_moves() {
    // 1.2 Mpx and a path over 400 px: made at reduced size, the still point redone in full.
    let mut img = Image::new(1200, 1000);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = ((i % 1200 + i / 1200) % 2) as f32;
        *p = [v, v, v, 1.0];
    }
    let out = run(&img, 1.0, &[("type", &[3.0]), ("toDist", &[3.0])]);
    // Near the still point, against a dense average of the zoom (distance 1 to 1/3).
    for (x, y) in [(600, 500), (602, 501), (605, 497)] {
        let (dx, dy) = (x as f64 + 0.5 - 600.0, y as f64 + 0.5 - 500.0);
        let want: f32 = (0..2000)
            .map(|k| {
                let r = 3f64.powf((f64::from(k) + 0.5) / 2000.0);
                bilinear_edge(&img, 600.0 + r * dx, 500.0 + r * dy, Edge::Transparent)[0]
            })
            .sum::<f32>()
            / 2000.0;
        let got = out.data[y * 1200 + x][0];
        assert!((got - want).abs() < 0.08, "({x}, {y}): {got} {want}");
    }
    assert!((out.data[420 * 1200 + 500][0] - 0.5).abs() < 0.1, "further out it is blurred");
}

#[test]
fn wrapped_surroundings_fit_a_plug_in() {
    // Smooth stripes: what a smaller copy can hold.
    let mut img = Image::new(320, 240);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = 0.5 + 0.4 * ((i % 320) as f32 * 0.08).sin() * ((i / 320) as f32 * 0.06).cos();
        *p = [v, v, v, 1.0];
    }
    for set in [
        &[("type", &[1.0][..]), ("zoom", &[60.0]), ("edges", &[2.0])][..],
        &[("type", &[2.0]), ("spin", &[80.0]), ("edges", &[3.0])],
        &[("length", &[200.0]), ("direction", &[30.0]), ("edges", &[2.0])],
        &[("length", &[60.0]), ("greenShift", &[40.0]), ("shape", &[2.0]), ("edges", &[1.0])],
    ] {
        let full = run(&img, 1.0, set);
        let flat = with(PARAMS, [320.0, 240.0], set);
        let p = Params::new(PARAMS, &flat);
        let mut out = img.clone();
        let mut frame = Frame { width: 320, height: 240, pixels: &mut out.data, scale: 1.0 };
        let modes = edge_modes(&p);
        let m = if modes[0] == 1 { [0, 0] } else { [320, 240] };
        smaller(&mut frame, &p, m, modes, 1).unwrap();
        assert!(max_diff(&out, &full) < 0.04, "{set:?}: {}", max_diff(&out, &full));
        // More to hold at once is made smaller, and what fits is not.
        assert_eq!(halvings(&p, 1920, 1080, [0, 0], 1.0), 0);
        assert!(halvings(&p, 3840, 2160, [2000, 2000], 1.0) > 0);
    }
}

#[test]
fn a_wrapped_picture_never_grows_past_what_a_computer_has() {
    // Little is grown: full size, also on the largest frames.
    assert_eq!(native_halvings(1920, 1080, [900, 900]), 0);
    assert_eq!(native_halvings(8192, 8192, [0, 0]), 0);
    // Four frames more on every side would be 168 million pixels.
    let (m, n) = ([7680, 4320], native_halvings(1920, 1080, [7680, 4320]));
    assert!((1920 + 2 * m[0]) * (1080 + 2 * m[1]) >> (2 * n) <= 36_000_000, "{n}");
}

#[test]
fn the_longest_wrapped_spin_blurs_instead_of_giving_up() {
    // Eighty-one frames of this one are more than an effect accepts.
    let (w, h) = (1280, 720);
    let flat = with(PARAMS, [w as f64, h as f64], &[("type", &[2.0]), ("spin", &[360.0]), ("edges", &[2.0])]);
    let mut px: Vec<[f32; 4]> = (0..w * h).map(|i| [((i % w / 80 + i / w / 80) % 2) as f32, 0.0, 0.0, 1.0]).collect();
    let before = px.clone();
    let mut frame = Frame { width: w, height: h, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    assert!(px != before);
}
