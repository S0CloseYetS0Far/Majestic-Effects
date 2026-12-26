use super::*;
use majestic_core::Px;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

/// `img` moved by `(dx, dy)` whole pixels, transparent where nothing moved in.
fn shifted(img: &Image, dx: isize, dy: isize) -> Image {
    let mut out = Image::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            out.data[y * img.width + x] = img.get(x as isize - dx, y as isize - dy);
        }
    }
    out
}

/// Render with the previous and next frames at `±1/30 s` around time 1.
fn run(cur: &Image, prev: Option<&Image>, next: Option<&Image>, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [cur.width as f64, cur.height as f64], set);
    let mut out = cur.clone();
    let n = Neighbours {
        prev: prev.map(|i| Side {
            time: 1.0 - 1.0 / 30.0,
            pixels: &i.data,
        }),
        next: next.map(|i| Side {
            time: 1.0 + 1.0 / 30.0,
            pixels: &i.data,
        }),
    };
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    blur(&mut frame, &Params::new(PARAMS, &flat), 1.0, &n, None).unwrap();
    out
}

/// A soft-edged white square on black, `size` px, centred at `cx`.
fn square(w: usize, h: usize, cx: f32, size: f32) -> Image {
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dx = ((x as f32 + 0.5 - cx).abs() - size / 2.0).max(0.0);
            let dy = ((y as f32 + 0.5 - h as f32 / 2.0).abs() - size / 2.0).max(0.0);
            let v = (1.0 - (dx + dy)).clamp(0.0, 1.0);
            // A little texture inside so the square is trackable everywhere, not just at its rim.
            let t = 0.85 + 0.15 * (((x as f32 + 0.5 - cx) * 0.9).sin() * (y as f32 * 0.7).cos());
            img.data[y * w + x] = [v * t, v * t, v * t, 1.0];
        }
    }
    img
}

fn row_sum(img: &Image, y: usize) -> f32 {
    (0..img.width).map(|x| img.data[y * img.width + x][0]).sum()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_FlowMotionBlur");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 15);
    assert_eq!(v["api"], 2, "a layer parameter needs plug-in API 2");
    assert_eq!(v["params"][7]["type"], "layer");
    assert_eq!(v["params"][8]["id"], "paths");
}

#[test]
fn without_other_frames_or_shutter_nothing_changes() {
    let card = test_card(false);
    assert_eq!(run(&card, None, None, &[]), card);
    let moved = shifted(&card, 3, 0);
    assert_eq!(
        run(&card, Some(&moved), Some(&moved), &[("shutter", &[0.0])]),
        card
    );
}

#[test]
fn a_still_picture_stays_exactly_sharp() {
    let card = test_card(false);
    assert_eq!(run(&card, Some(&card), Some(&card), &[]), card);
}

#[test]
fn a_moving_square_streaks_along_its_motion_only() {
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let (prev, next) = (square(w, h, 54.0, 24.0), square(w, h, 74.0, 24.0));
    let out = run(&cur, Some(&prev), Some(&next), &[("detail", &[0.0])]);
    let y = h / 2;
    // The light is spread, not created or lost (the streak stays inside the frame).
    assert!((row_sum(&out, y) - row_sum(&cur, y)).abs() / row_sum(&cur, y) < 0.03);
    // 10 px a frame at 180°: a 5 px ramp each side of the square instead of a hard edge.
    let edge_l = out.data[y * w + 64 - 12 - 2][0];
    let edge_r = out.data[y * w + 64 + 12 + 1][0];
    assert!(edge_l > 0.1 && edge_r > 0.1, "{edge_l} {edge_r}");
    assert!(out.data[y * w + 64 - 12 - 5][0] < 0.12, "streak too long");
    // No vertical smear: the rows above and below the square stay black.
    let above = (0..w)
        .map(|x| out.data[(y - 14) * w + x][0])
        .fold(0.0f32, f32::max);
    assert!(above < 0.02, "{above}");
}

#[test]
fn a_wider_shutter_blurs_more_and_alpha_follows() {
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let (prev, next) = (square(w, h, 56.0, 24.0), square(w, h, 72.0, 24.0));
    let y = h / 2;
    let probe = |deg: f64| {
        run(
            &cur,
            Some(&prev),
            Some(&next),
            &[("shutter", &[deg]), ("detail", &[0.0])],
        )
        .data[y * w + 64 - 12 - 4][0]
    };
    let (a, b) = (probe(90.0), probe(360.0));
    assert!(b > a + 0.05, "{a} {b}");
}

#[test]
fn one_missing_neighbour_is_mirrored() {
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let next = square(w, h, 74.0, 24.0);
    let both = run(
        &cur,
        Some(&square(w, h, 54.0, 24.0)),
        Some(&next),
        &[("detail", &[0.0])],
    );
    let only_next = run(&cur, None, Some(&next), &[("detail", &[0.0])]);
    let y = h / 2;
    for x in 40..88 {
        let (a, b) = (both.data[y * w + x][0], only_next.data[y * w + x][0]);
        assert!((a - b).abs() < 0.06, "x {x}: {a} vs {b}");
    }
}

#[test]
fn vectors_between_frames_are_rescaled_to_one_frame() {
    // Between frames the neighbours bracket the time: a quarter frame back, three quarters on.
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let flat = with(
        PARAMS,
        [w as f64, h as f64],
        &[("view", &[1.0]), ("detail", &[0.0])],
    );
    let (p, q) = (
        square(w, h, 64.0 - 2.5, 24.0),
        square(w, h, 64.0 + 7.5, 24.0),
    );
    let n = Neighbours {
        prev: Some(Side {
            time: 1.0,
            pixels: &p.data,
        }),
        next: Some(Side {
            time: 1.0 + 1.0 / 30.0,
            pixels: &q.data,
        }),
    };
    let s = Settings::from_params(0, 3.0, 500.0, 1.0);
    let t = 1.0 + 0.25 / 30.0;
    let (ahead, behind) = motion(&cur.data, w, h, &n, t, &s).unwrap();
    let c = (h / 2) * w + 64;
    // 7.5 px over ¾ frame and 2.5 px over ¼ frame are both 10 px a frame.
    assert!((ahead.d[c][0] - 10.0).abs() < 1.0, "{:?}", ahead.d[c]);
    assert!((behind.d[c][0] + 10.0).abs() < 1.0, "{:?}", behind.d[c]);
    // The vector view colours the moving square and leaves the still black background white.
    let mut out = cur.clone();
    let mut frame = Frame {
        width: w,
        height: h,
        pixels: &mut out.data,
        scale: 1.0,
    };
    blur(&mut frame, &Params::new(PARAMS, &flat), t, &n, None).unwrap();
    assert_eq!(out.data[2 * w + 2], [1.0, 1.0, 1.0, 1.0]);
    let px: Px = out.data[c];
    assert!(px[0] > px[2] + 0.2, "rightward motion is reddish: {px:?}");
}

#[test]
fn half_and_quarter_detail_give_nearly_the_same_blur() {
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let (prev, next) = (square(w, h, 56.0, 24.0), square(w, h, 72.0, 24.0));
    let full = run(&cur, Some(&prev), Some(&next), &[("detail", &[0.0])]);
    for d in [1.0, 2.0] {
        let other = run(&cur, Some(&prev), Some(&next), &[("detail", &[d])]);
        let y = h / 2;
        let diff = (0..w)
            .map(|x| (full.data[y * w + x][0] - other.data[y * w + x][0]).abs())
            .fold(0.0f32, f32::max);
        assert!(diff < 0.15, "detail {d}: {diff}");
    }
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let (prev, next) = (shifted(&card, -3, -1), shifted(&card, 3, 1));
    let got = vec![
        (
            "defaults",
            summary(&run(&card, Some(&prev), Some(&next), &[]), 1.0),
        ),
        (
            "wide_shutter_full_detail",
            summary(
                &run(
                    &card,
                    Some(&prev),
                    Some(&next),
                    &[("shutter", &[360.0]), ("detail", &[0.0])],
                ),
                1.0,
            ),
        ),
        (
            "vectors",
            summary(
                &run(&card, Some(&prev), Some(&next), &[("view", &[1.0])]),
                1.0,
            ),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "defaults",
        "0e0a21ff110a21ff140a21ff170a21ff1b0a21ff1e0a21ff210a21ff240a21ff270a21ff2b0a21ff1605107f000000000e0a27ff18112dffa19da8ffa29da8ff20102dff1e0a27ff260b27ff8d121aff8f121aff300b27ff1605147f000000000e0a2eff494460ffffffffffffffffff524560ff1e0a2eff2a0b2cfff4190efff5190eff350b2cff1605177f000000000e0a34ff171039ffa19daeffa39dafff21113aff1e0a34ff250a33ff8a1123ff8e1122ff300b33ff16051a7f000000000e0a3aff110a3bff140a3bff170a3bff1b0a3bff1e0a3bff210a3bff240a3bff270a3bff2b0a3bff16051d7f000000000e0a41ff194443ff247f46ff257f46ff277f46ff287f46ff2a7f46ff284243ff270a41ff2b0a41ff17052180000000000a0835bf112336bf174137bf184137bf1a4137bf1c4137bf1d4137bf1d2536bf1e0835bf200835bf11041a5e000000000c0944e00f0944df120944df140944df170944df1a0944df1d0944df200944df220944de250944de1304206900000000",
    ),
    (
        "wide_shutter_full_detail",
        "0e0a21ff110a21ff140a21ff180a21ff1b0a21ff1e0a21ff210a21ff240a21ff280a21ff2b0a21ff1605107f000000000e0a27ff1f1934ff9e9aa5ff9e98a3ff241430ff1e0a27ff2c0b26ff8a111aff88111bff330b26ff1605137f000000000e0a2eff4a4560fffcfcfcfffcfcfcff544762ff1e0a2eff350c2bffed180fffea1810ff3f0c2bff1605177e000000000e0a34ff1b143cff9c98aaffa09aacff291941ff1e0a34ff290b33ff881123ff8b1123ff360b32ff16051a7d000000000e0a3aff110a3bff140a3aff170a3aff1b0a3bff1e0a3bff210a3aff240a3aff270a3aff2b0a3bff16051d7f000000000e0a41ff1a4843ff247e46ff257e46ff277e46ff287e46ff2a7e46ff284243ff270a41ff2b0a41ff1605207f000000000a0835bf102236bf174237bf194237bf1a4237bf1c4237bf1d4137bf1d2836bf1e0835bf200835bf11041b61000000000c0944df0f0944df120944df140944df170944df1a0944df1d0944df200944df230944de250944df1304216b00000000",
    ),
    (
        "vectors",
        "f8681ffff5701affef7e12fff27716fff17915ffed8210ffdb9d06ffcfad02ffceae03ffe58f0affe09707ffe68f11fff96322fff86720fff5701afff7691efff66d1bfff8671ffff56d1cfff66920fff76721fff86621fff37319fff77128fffd562cfff96322fff76b1dfff8681ffff76c1cfffa6024fffd522ffffe5130fffe5130fffd552dfffe4e33ffff534afffa6223fffa6223fff8671ffff96322fff86720fffb5d27fffd542efffc592bfffb5e26fff8671ffffd5331ffff5350fff96620fffa6223fff96521fffa6024fff96322fff96421fff96522fff86a23fff76c21fff96322fffe4a37ffff4b4dfff86620fff76c1cfff66f1cfff76c1fffef9a46ffeaae56fff3791cfff37519fff3771afffa6124fffd562cfffc582cfffb5f25fff8671ffff58230fff29944ffd4f19bffc4f9a2fff3842afff4761dfff47e26fff7782efff77830fff3832afffc582afff96521fff58231ffedab53ffc9f79cffc8f79afff18d30fff47f27fff1963dfff2ad5ffff3ae63ffeab552ff",
    ),
];

/// EffectCraft as a time host: a square moving 8 px a frame at 30 fps, as this layer's own
/// frames or (an adjustment layer) only through the Motion Source.
struct Host {
    adjustment: bool,
    flat: Vec<f64>,
}

fn moving(t: f64) -> Image {
    square(128, 64, 64.0 + ((t - 1.0) * 30.0 * 8.0) as f32, 24.0)
}

impl TimeHost for Host {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        (!self.adjustment).then(|| moving(t).data)
    }
    fn layer_at(&mut self, param: &str, t: f64) -> Option<Vec<Px>> {
        let chosen = Params::new(PARAMS, &self.flat).layer(param).is_some();
        (param == "source" && chosen).then(|| moving(t).data)
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        Some(self.flat.clone())
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

fn run_host(adjustment: bool, set: &[(&str, &[f64])]) -> (Image, Result<(), Error>) {
    let cur = moving(1.0);
    let flat = with(PARAMS, [128.0, 64.0], set);
    let mut host = Host {
        adjustment,
        flat: flat.clone(),
    };
    let mut out = cur.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    let r = render(&mut frame, &Params::new(PARAMS, &flat), 1.0, &mut host);
    (out, r)
}

#[test]
fn the_host_render_reads_the_neighbouring_frames() {
    let (out, r) = run_host(false, &[]);
    r.unwrap();
    let cur = moving(1.0);
    let n = Neighbours {
        prev: Some(Side {
            time: 1.0 - 1.0 / 30.0,
            pixels: &moving(1.0 - 1.0 / 30.0).data,
        }),
        next: Some(Side {
            time: 1.0 + 1.0 / 30.0,
            pixels: &moving(1.0 + 1.0 / 30.0).data,
        }),
    };
    let mut want = cur.clone();
    let flat = with(PARAMS, [128.0, 64.0], &[]);
    let mut frame = Frame {
        width: want.width,
        height: want.height,
        pixels: &mut want.data,
        scale: 1.0,
    };
    blur(&mut frame, &Params::new(PARAMS, &flat), 1.0, &n, None).unwrap();
    assert_eq!(out, want);
    assert_ne!(out, cur, "it blurs");
}

#[test]
fn on_an_adjustment_layer_the_motion_source_gives_the_vectors() {
    // Without a Motion Source there is nothing to track: unchanged, and the effect says why.
    let (out, r) = run_host(true, &[]);
    assert_eq!(out, moving(1.0));
    assert_eq!(r, Err(Error::Message(NEEDS_SOURCE)));
    // With the clip chosen it blurs exactly as on the clip itself.
    let (own, _) = run_host(false, &[]);
    let (picked, r) = run_host(true, &[("source", &[3.0])]);
    r.unwrap();
    assert_eq!(picked, own);
}

/// A host that counts the frames asked for.
struct Counting {
    asked: Vec<f64>,
    last: f64,
}

impl TimeHost for Counting {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        self.asked.push(t);
        (t <= self.last).then(|| moving(t).data)
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        None
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

fn run_counting(paths: f64, last: f64) -> (Image, Vec<f64>) {
    let flat = with(PARAMS, [128.0, 64.0], &[("paths", &[paths])]);
    let mut host = Counting { asked: vec![], last };
    let mut out = moving(1.0);
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), 1.0, &mut host).unwrap();
    (out, host.asked)
}

#[test]
fn straight_paths_read_only_the_next_frame_and_look_alike_on_straight_motion() {
    let (curved, asked) = run_counting(0.0, 99.0);
    assert_eq!(asked.len(), 2, "curved: both neighbours");
    let (straight, asked) = run_counting(1.0, 99.0);
    assert_eq!(asked, vec![1.0 + 1.0 / 30.0], "straight: the next frame only");
    // The square moves at a steady speed, so mirroring the motion ahead is the motion behind.
    let y = 32;
    for x in 30..100 {
        let (a, b) = (curved.data[y * 128 + x][0], straight.data[y * 128 + x][0]);
        assert!((a - b).abs() < 0.06, "x {x}: {a} vs {b}");
    }
    // At the end of the clip (no next frame) it reads the previous one instead.
    let (end, asked) = run_counting(1.0, 1.0);
    assert_eq!(asked.len(), 2);
    assert!(asked[1] < 1.0);
    assert_ne!(end, moving(1.0), "still blurred");
}

#[test]
fn shutter_offset_and_mix_with_source() {
    let (w, h) = (128, 64);
    let cur = square(w, h, 64.0, 24.0);
    let (prev, next) = (square(w, h, 54.0, 24.0), square(w, h, 74.0, 24.0));
    let go = |set: &[(&str, &[f64])]| run(&cur, Some(&prev), Some(&next), &[&[("detail", &[0.0][..])], set].concat());
    let y = h / 2;
    let sides = |o: &Image| (o.data[y * w + 64 - 14][0], o.data[y * w + 64 + 13][0]);
    let (l, r) = sides(&go(&[("offset", &[100.0])]));
    let (l0, r0) = sides(&go(&[]));
    assert!((l - r).abs() > (l0 - r0).abs() + 0.1, "lopsided: {l} {r} vs {l0} {r0}");
    assert_eq!(go(&[("mixSource", &[100.0])]), cur);
    let half = sides(&go(&[("mixSource", &[50.0])]));
    assert!(half.0 > 0.0 && half.0 < l0);
}

#[test]
fn picture_controls_apply() {
    let card = test_card(false);
    let out = run(&card, Some(&card), Some(&card), &[("scaleLights", &[0.0])]);
    assert!(out.data.iter().all(|p| p[0] == 0.0));
}

#[test]
fn tile_and_reflect_edges_and_black_and_white() {
    // A colour ramp moving right: the left edge reads past the frame.
    let mut card = test_card(false);
    for p in card.data.iter_mut() {
        p[3] = 1.0;
    }
    let (prev, next) = (shifted(&card, -3, 0), shifted(&card, 3, 0));
    let go = |set: &[(&str, &[f64])]| run(&card, Some(&prev), Some(&next), set);
    let (repeat, tile, reflect) = (go(&[]), go(&[("edges", &[2.0])]), go(&[("edges", &[3.0])]));
    assert_ne!(tile, repeat);
    assert_ne!(tile, reflect);
    // Away from the frame's edges all agree.
    let mid = (card.height / 2) * card.width + card.width / 2;
    assert!(max_diff_at(&tile, &repeat, mid) < 1e-5);
    let grey = go(&[("output", &[1.0])]);
    assert!(grey.data.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
}

fn max_diff_at(a: &Image, b: &Image, i: usize) -> f32 {
    (0..4).map(|c| (a.data[i][c] - b.data[i][c]).abs()).fold(0.0, f32::max)
}

/// Another shot: nothing in common with [`square`]'s picture.
fn stripes(w: usize, h: usize) -> Image {
    let data = (0..w * h).map(|i| if (i / w) / 6 % 2 == 0 { [0.9, 0.2, 0.1, 1.0] } else { [0.1, 0.3, 0.8, 1.0] }).collect();
    Image { width: w, height: h, data }
}

#[test]
fn a_scene_cut_does_not_smear_the_next_shot_in() {
    let shot = |x: f32| square(96, 54, x, 30.0);
    let (before, last, other) = (shot(34.0), shot(38.0), stripes(96, 54));
    let set: &[(&str, &[f64])] = &[("shutter", &[360.0])];
    // The last frame before a cut blurs like the last frame of a clip.
    assert_eq!(run(&last, Some(&before), Some(&other), set).data, run(&last, Some(&before), None, set).data);
    // A single frame between two cuts stays sharp.
    assert_eq!(run(&last, Some(&other), Some(&other), set).data, last.data);
}
