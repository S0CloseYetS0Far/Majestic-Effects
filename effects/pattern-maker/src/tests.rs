use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary, test_card};

fn run_at(img: &Image, scale: f64, time: f64, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale,
    };
    render(&mut frame, &Params::new(PARAMS, &flat), time).unwrap();
    out
}

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    run_at(img, 1.0, 0.0, set)
}

/// The raw values of `pattern` on a `w × h` buffer.
fn values(pattern: usize, w: usize, h: usize, set: &[(&str, &[f64])]) -> Vec<f32> {
    let pat: &'static [f64] = Box::leak(Box::new([pattern as f64]));
    let mut all: Vec<(&str, &[f64])> = vec![("pattern", pat)];
    all.extend_from_slice(set);
    let flat = with(PARAMS, [w as f64, h as f64], &all);
    let p = Params::new(PARAMS, &flat);
    let tex = Texture::new(&p, w, h, 1.0, 0.0);
    let mut out = vec![0.0; w * h];
    let mut s = Scratch::default();
    for (y, row) in out.chunks_exact_mut(w).enumerate() {
        tex.row(y, row, &mut s);
    }
    out
}

fn quantiles(v: &[f32]) -> [f32; 3] {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let q = |f: f64| s[((s.len() - 1) as f64 * f) as usize];
    [q(0.02), q(0.5), q(0.98)]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_PatternMaker");
    assert_eq!(v["category"], "Majestic VFX");
    // 14 one-value parameters, a point and 2 colours.
    // The original 24 values, then 10 one-value controls and the middle colour.
    // Then a popup, a slider, two switches and two colours.
    assert_eq!(flat_len(PARAMS), 24 + 10 + 4 + 12 + 1);
}

/// Every pattern spreads over most of 0–1 at the defaults, centred near ½ (the mapping
/// constants were chosen from these numbers).
#[test]
fn every_pattern_fills_the_tone_range() {
    for (i, name) in PATTERNS.iter().enumerate() {
        let v = values(i, 400, 400, &[("size", &[60.0])]);
        let [lo, mid, hi] = quantiles(&v);
        println!("{name}: 2 % {lo:.3}, median {mid:.3}, 98 % {hi:.3}");
        assert!(v.iter().all(|x| x.is_finite()));
        assert!(
            (-0.15..0.3).contains(&lo) && (0.25..0.8).contains(&mid) && (0.7..1.2).contains(&hi),
            "{name}: {lo} {mid} {hi}"
        );
    }
}

#[test]
fn rows_are_continuous_and_detail_adds_fine_structure() {
    for pattern in [0usize, 1, 2, 5, 6] {
        let v = values(pattern, 200, 200, &[("size", &[80.0]), ("detail", &[1.0])]);
        // One octave at 80 px cells: neighbours differ little.
        let mut worst = 0.0f32;
        for y in 0..200 {
            for x in 0..199 {
                worst = worst.max((v[y * 200 + x + 1] - v[y * 200 + x]).abs());
                if y < 199 {
                    worst = worst.max((v[(y + 1) * 200 + x] - v[y * 200 + x]).abs());
                }
            }
        }
        assert!(worst < 0.12, "pattern {pattern}: jump {worst}");
        // More detail: more fine structure, measured as the energy of the second difference
        // along rows (a high-pass filter), normalised by the overall spread.
        let rough = values(pattern, 200, 200, &[("size", &[80.0]), ("detail", &[5.0])]);
        let tv = |v: &[f32]| {
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            let var = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>();
            v.windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).powi(2))
                .sum::<f32>()
                / var
        };
        // Cellular octaves fall off with Roughness², so they add less.
        let need = if pattern >= 5 { 1.03 } else { 1.3 };
        println!(
            "pattern {pattern}: fine-detail ratio {}",
            tv(&rough) / tv(&v)
        );
        assert!(
            tv(&rough) > need * tv(&v),
            "pattern {pattern}: {} vs {}",
            tv(&rough),
            tv(&v)
        );
    }
}

#[test]
fn worley_distances_are_right() {
    // Brute force against the row evaluator.
    let mut cache = Vec::new();
    let mut out = vec![[0.0f32; 2]; 300];
    let (x0, step, y) = (-3.3, 0.037, 7.61);
    worley_row(x0, step, y, 9, 0.0, true, &mut cache, &mut out);
    let mut f1_only = vec![[0.0f32; 2]; 300];
    worley_row(x0, step, y, 9, 0.0, false, &mut cache, &mut f1_only);
    for (a, b) in out.iter().zip(&f1_only) {
        assert_eq!(a[0], b[0], "F1 is the same without F2");
    }
    for (i, f) in out.iter().enumerate() {
        let x = x0 + step * i as f64;
        let mut d: Vec<f64> = vec![];
        for j in (y.floor() as i64 - 2)..=(y.floor() as i64 + 2) {
            for ci in (x.floor() as i64 - 2)..=(x.floor() as i64 + 2) {
                let h = hash2((ci & 4095) as u32, (j & 4095) as u32, 9);
                // Home position plus the orbit at phase 0.
                let a = unit(hash2(h, 0x4f1b_bcdc, 9)) as f64 * std::f64::consts::TAU;
                let px = ci as f64 + unit(h) as f64 + 0.2 * a.cos();
                let py = j as f64 + unit(hash2(h, 0x632b_e5ab, 9)) as f64 + 0.2 * a.sin();
                d.push(((px - x).powi(2) + (py - y).powi(2)).sqrt());
            }
        }
        d.sort_by(|a, b| a.total_cmp(b));
        // Coordinates are wrapped by 4096 cells inside, so compare positions modulo that.
        assert!(
            (f[0] as f64 - d[0]).abs() < 1e-3,
            "{i}: F1 {} vs {}",
            f[0],
            d[0]
        );
        // F2 from a 3 × 3 search is exact unless the second point is two cells away (rare).
        assert!(f[1] as f64 >= d[1] - 1e-3);
    }
}

#[test]
fn marble_stripes_and_wood_rings() {
    // No distortion: marble is a pure sine across x with Bands per Size.
    let v = values(
        3,
        200,
        4,
        &[
            ("size", &[100.0]),
            ("bands", &[1.0]),
            ("distortion", &[0.0]),
        ],
    );
    for x in [0usize, 30, 77, 150] {
        let px = x as f32 + 0.5 - 100.0;
        let want = 0.5 + 0.5 * (px / 100.0 * std::f32::consts::TAU).sin();
        assert!((v[x] - want).abs() < 2e-3, "{x}");
        assert!(
            (v[x] - v[3 * 200 + x]).abs() < 1e-6,
            "constant down a column"
        );
    }
    // Wood: equal at equal distances from the centre.
    let w = values(
        4,
        201,
        201,
        &[
            ("size", &[100.0]),
            ("bands", &[2.0]),
            ("distortion", &[0.0]),
            ("center", &[100.5, 100.5]),
        ],
    );
    assert!((w[100 * 201 + 140] - w[140 * 201 + 100]).abs() < 1e-5);
    assert!((w[100 * 201 + 140] - w[60 * 201 + 100]).abs() < 1e-5);
}

#[test]
fn evolution_changes_smoothly_and_seed_changes_everything() {
    for pattern in [0usize, 5] {
        let a = values(pattern, 64, 64, &[]);
        let b = values(pattern, 64, 64, &[("evolution", &[3.6])]);
        let c = values(pattern, 64, 64, &[("evolution", &[90.0])]);
        let d = |x: &[f32], y: &[f32]| {
            x.iter()
                .zip(y)
                .map(|(p, q)| (p - q).abs())
                .fold(0.0, f32::max)
        };
        assert!(
            d(&a, &b) < 0.1 && d(&a, &b) > 0.0,
            "pattern {pattern}: small step {}",
            d(&a, &b)
        );
        assert!(d(&a, &c) > d(&a, &b));
        assert!(d(&a, &values(pattern, 64, 64, &[("seed", &[2.0])])) > 0.2);
    }
    // Evolution Speed animates with time.
    let card = test_card(false);
    let set: [(&str, &[f64]); 1] = [("speed", &[1.0])];
    assert_ne!(run_at(&card, 1.0, 0.0, &set), run_at(&card, 1.0, 0.5, &set));
    assert_eq!(run_at(&card, 1.0, 0.0, &[]), run_at(&card, 1.0, 0.5, &[]));
}

#[test]
fn half_resolution_is_a_smaller_copy() {
    for pattern in [0usize, 5] {
        let pat: &'static [f64] = Box::leak(Box::new([pattern as f64]));
        let set: [(&str, &[f64]); 2] = [("pattern", pat), ("detail", &[2.0])];
        let full = run_at(&Image::new(128, 128), 1.0, 0.0, &set);
        let half = run_at(&Image::new(64, 64), 0.5, 0.0, &set);
        let mut total = 0.0;
        for y in 0..64 {
            for x in 0..64 {
                // Half pixel (x, y) covers full pixels 2x, 2x + 1.
                let f: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(a, b)| full.data[(2 * y + b) * 128 + 2 * x + a][0])
                    .sum::<f32>()
                    / 4.0;
                total += (f - half.data[y * 64 + x][0]).abs();
            }
        }
        assert!(
            total / 4096.0 < 0.02,
            "pattern {pattern}: {}",
            total / 4096.0
        );
    }
}

#[test]
fn tone_controls_and_composite() {
    let card = test_card(false);
    // Contrast 0 gives flat mid-grey; Invert flips it around ½; Brightness shifts.
    let flat = run(&card, &[("contrast", &[0.0])]);
    assert!(
        flat.data
            .iter()
            .all(|p| (p[0] - 0.5).abs() < 1e-6 && p[3] == 1.0)
    );
    let lifted = run(
        &card,
        &[
            ("contrast", &[0.0]),
            ("brightness", &[20.0]),
            ("invert", &[1.0]),
        ],
    );
    assert!(lifted.data.iter().all(|p| (p[0] - 0.3).abs() < 1e-5));
    // Fill Layer Shape keeps the layer's alpha; Opacity 0 changes nothing.
    let fill = run(&card, &[("composite", &[1.0])]);
    for (a, b) in fill.data.iter().zip(&card.data) {
        assert!((a[3] - b[3]).abs() < 1e-6);
    }
    assert_eq!(run(&card, &[("opacity", &[0.0])]), card);
}

#[test]
fn small_sizes_fade_octaves_instead_of_aliasing() {
    let (o, _, _) = octaves(8.0, 0.5, 20.0);
    // 20, 10, 5 and 2.5 px cells stay; 1.25 px cells are gone.
    assert_eq!(o.len(), 4);
    let (o, sq, sum) = octaves(3.5, 0.5, 1000.0);
    assert_eq!(o.len(), 4);
    // Amplitudes 1, ½, ¼ and half of ⅛.
    assert!((o[3].weight - 0.0625).abs() < 1e-6);
    assert!((sq - 1.316_406_3f32.sqrt()).abs() < 1e-5);
    assert!((sum - 1.8125).abs() < 1e-5);
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("center", &[f64::NAN, 3.0][..])][..],
        &[("center", &[1e300, -1e300]), ("size", &[1e300])],
        &[
            ("size", &[0.0]),
            ("detail", &[f64::NAN]),
            ("roughness", &[1e9]),
        ],
        &[
            ("evolution", &[1e300]),
            ("speed", &[f64::INFINITY]),
            ("seed", &[-5.0]),
        ],
        &[
            ("lowColor", &[f64::NAN, 1e300, -1.0, 1.0]),
            ("bands", &[1e300]),
            ("distortion", &[1e300]),
        ],
    ] {
        for pattern in 0..PATTERNS.len() {
            let mut s: Vec<(&str, &[f64])> = set.to_vec();
            let pat: &'static [f64] = Box::leak(Box::new([pattern as f64]));
            s.push(("pattern", pat));
            let out = run_at(&card, 1.0, 1e9, &s);
            assert!(
                out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
                "{set:?} pattern {pattern}"
            );
        }
    }
    run(&Image::new(0, 0), &[]);
    run(&Image::new(1, 1), &[("pattern", &[5.0])]);
}

#[test]
fn rendering_is_deterministic() {
    let card = test_card(false);
    assert_eq!(run(&card, &[]), run(&card, &[]));
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        (
            "clouds_defaults_small",
            summary(&run(&card, &[("size", &[16.0])]), 1.0),
        ),
        (
            "ridges_colour",
            summary(
                &run(
                    &card,
                    &[
                        ("pattern", &[2.0]),
                        ("size", &[20.0]),
                        ("lowColor", &[0.1, 0.0, 0.2, 1.0]),
                        ("highColor", &[1.0, 0.8, 0.3, 1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "marble_overlay",
            summary(
                &run(
                    &card,
                    &[
                        ("pattern", &[3.0]),
                        ("size", &[24.0]),
                        ("composite", &[4.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "wood_fill",
            summary(
                &run(
                    &card,
                    &[
                        ("pattern", &[4.0]),
                        ("size", &[30.0]),
                        ("composite", &[1.0]),
                    ],
                ),
                1.0,
            ),
        ),
        (
            "cracks_multiply",
            summary(
                &run(
                    &card,
                    &[
                        ("pattern", &[6.0]),
                        ("size", &[10.0]),
                        ("composite", &[2.0]),
                        ("evolution", &[40.0]),
                    ],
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
        "clouds_defaults_small",
        "333333ff4f4f4fff7e7e7effa6a6a6ff7a7a7aff262626ff1e1e1eff393939ff2b2b2bff333333ff232323ff050505ff444444ff484848ff4b4b4bff636363ff575757ff020202ff181818ff494949ffa0a0a0ff848484ff1e1e1eff303030ff545454ff4d4d4dff343434ff6c6c6cff727272ff343434ff4a4a4aff8a8a8affdfdfdfffe6e6e6ffa9a9a9ff7f7f7fff868686ff797979ffb2b2b2ffaeaeaeff787878ff696969ff525252ff979797ffe1e1e1ffeaeaeaffb1b1b1ff888888ff9d9d9dffaeaeaeffe0e0e0fff0f0f0ffa3a3a3ff898989ff5b5b5bff535353ffafafafffd6d6d6ffa3a3a3ff969696ffcdcdcdfff2f2f2ffedededffb2b2b2ffa4a4a4ff868686ff464646ff333333ff5c5c5cff686868ff595959ff8e8e8effb9b9b9ffc9c9c9ff9e9e9eff5c5c5cff535353ff838383ff656565ff4f4f4fff636363ff515151ff5d5d5dff909090ff555555ff6f6f6fff6c6c6cff494949ff2f2f2fff6d6d6dff8a8a8aff8a8a8aff878787ff8d8d8dff848484ff848484ff",
    ),
    (
        "ridges_colour",
        "7c573eff7e593effbe9245ff9c7442ff73503dff270c35ff452738ff462838ff5a393aff976f41ff977041ff432538ff6a473cff67453cff977041ff926b40ff6e4b3cff452638ff714e3dffa07742ffb08644ff62413bff9d7542ffaf8544ffa87f43ffae8444ffcda047ffca9d47ffad8343ff906a40ffae8444ffb58a44ff8b6540ff422438ff4c2d39ff6e4b3cffbd9145ff8a643fff704d3dff936c41ffd7a948ffbd9245ffb78c44ff926b40ff74503dff5a393aff4a2b38ff3c1f37ff3b1e37ff2c1135ff4a2b38ff6e4b3cffb98e45ffe1b149ffc89b46ff87613fff5f3e3bff603f3bff5c3b3aff613f3bff3a1d37ff3a1d37ff391c37ff6b483cffb28744ffb68b44ffa07842ff956d41ff997141ffbe9245ffbb9045ffa98043ff220734ff3b1e37ff906940ffbb8f45ff8a643fff704d3dff9f7742ff7a563eff7e593eff9d7542ff8d6740ff987141ff8f6840ff926b40ffa67d43ff7b573eff87613fff835e3fffd6a748ffb68b44ffb68b44ff987141ff73503dff936c41ff",
    ),
    (
        "marble_overlay",
        "0d091eff120b25ff1a0d29ff09040eff020102ff220b25ff160717ff2e0d2aff290b22ff27091eff14040e8000000000030209ff140c2effa9a4b1ffa2a0a3ff14071dff321141ff1b0820ff8d0b12ff95141cff330c2eff0301028000000000120d3aff484557ffffffffffffffffff5d4b71ff1d0a2dff220a2fffff1209ffff1d0fff310c34ff05010580000000000d0a33ff1b1052ffa6a3b2ffa2a1a6ff250e48ff090311ff240b38ff91101fff961325ff310c3cff03010380000000000b082fff190f58ff04020aff100728ff291059ff06020cff33105bff290c43ff300c47ff2a0a38ff0f03138000000000060419ff2c4c72ff147924ff2b8052ff398468ff06740aff3b8363ff364859ff280a41ff1b072aff230832800000000003020dbf19284abf1b4448bf133f26bf25454ebf033a07bf234342bf322a5cbf160626bf23093cbf12041c60000000000c0945df06041bdf170b56df130840df200c5ddf04010adf2c0d66df1d0840df220942df1a0630df11041d7000000000",
    ),
    (
        "wood_fill",
        "a8a8a8ffcfcfcfffa1a1a1ff696969ffd9d9d9ffbebebeffcbcbcbffabababff626262ffa6a6a6ff4141418000000000ccccccffd3d3d3ff444444ffa6a6a6ff999999ff464646ff484848ffbbbbbbff909090ff7e7e7eff5c5c5c8000000000969696ff9d9d9dff737373ffa8a8a8ff4b4b4bff888888ff8f8f8fff676767ffb4b4b4ff474747ff6e6e6e8000000000696969ff9f9f9fff777777ff888888ff686868ffb9b9b9ffdcdcdcff8f8f8fff989898ff636363ff5b5b5b80000000004d4d4dffbcbcbcff6c6c6cff9a9a9aff525252ffa7a7a7ffcacacaff949494ff787878ff959595ff3a3a3a8000000000454545ffaeaeaeff7e7e7effb0b0b0ff7d7d7dff5c5c5cff6f6f6fff5a5a5aff828282ff9d9d9dff1c1c1c8000000000444444bf878787bf6f6f6fbf4e4e4ebf919191bf6a6a6abf424242bf252525bf949494bf5f5f5fbf1414146000000000626262df959595df9b9b9bdf353535df555555df828282df9c9c9cdf9f9f9fdf808080df505050df4848487000000000",
    ),
    (
        "cracks_multiply",
        "04030aff080510ff050208ff040205ff060207ff0a030aff0b030bff0a0309ff080207ff090207ff060105800000000003030aff040208ff28272aff1e1e1fff0e0514ff15071bff09030aff480807ff4e0909ff0c030bff0f030d8000000000070516ff0c0a15ff626262ff494949ff21192aff150720ff0a030dff7e0d06ffd4150bff110412ff0802088000000000060415ff04030eff29282dff2b2930ff07030dff090310ff0a0310ff29050bff6a0c0fff0f0412ff0401048000000000020108ff070419ff0a051eff070312ff100623ff06020cff18072aff170625ff09020dff15051dff0a020d800000000002020bff081017ff081d11ff0d3816ff091810ff07130dff111d1dff101a1aff09020eff100418ff0501078000000000030210bf060a17bf081812bf14312ebf0a1814bf0c1718bf0b0d17bf07070ebf10041cbf07020cbf09020f6000000000030210df090527df04020edf0b0524df060212df0d0522df100525df07020edf10041fdf08020fdf07020c7000000000",
    ),
];

#[test]
fn the_new_controls_work() {
    let blank = Image::new(96, 64);
    let go = |pattern: f64, set: &[(&str, &[f64])], t: f64| {
        let k = [pattern];
        let mut all: Vec<(&str, &[f64])> = vec![("pattern", &k), ("size", &[24.0])];
        all.extend_from_slice(set);
        run_at(&blank, 1.0, t, &all)
    };
    for (pattern, id, v) in [
        (0.0, "freqY", 3.0),
        (0.0, "rotate", 30.0),
        (5.0, "rotate", 45.0),
        (5.0, "pointScatter", 0.0),
        (7.0, "pointScatter", 0.0),
        (0.0, "fold", 40.0),
        (0.0, "useMiddle", 1.0),
    ] {
        assert_ne!(go(pattern, &[(id, &[v])], 0.0), go(pattern, &[], 0.0), "{id}");
    }
    assert_ne!(go(7.0, &[], 0.0), go(5.0, &[], 0.0), "Bubbles is its own pattern");
    for id in ["shiftX", "shiftY"] {
        assert_ne!(go(0.0, &[(id, &[1.0])], 0.5), go(0.0, &[], 0.5), "{id}");
    }
    let red: &[(&str, &[f64])] = &[("lowColor", &[1.0, 0.0, 0.0, 1.0]), ("highColor", &[1.0, 0.0, 0.0, 1.0])];
    let grey = go(0.0, &[red, &[("saturation", &[0.0][..])]].concat(), 0.0).data[0];
    assert!((grey[0] - grey[1]).abs() < 1e-4 && (grey[1] - grey[2]).abs() < 1e-4);
    assert!(go(0.0, &[red, &[("hue", &[120.0][..])]].concat(), 0.0).data[0][0] < 0.9);
}

/// A half turn about the centre is the picture upside down.
#[test]
fn rotate_turns_about_the_centre() {
    let blank = Image::new(64, 48);
    let a = run(&blank, &[("size", &[24.0])]);
    let b = run(&blank, &[("size", &[24.0]), ("rotate", &[180.0])]);
    for i in 0..a.data.len() {
        let j = a.data.len() - 1 - i;
        assert!((a.data[i][0] - b.data[j][0]).abs() < 0.02, "{i}");
    }
}

#[test]
fn add_difference_and_hostile_values() {
    let grey = Image { width: 8, height: 8, data: vec![[0.25, 0.25, 0.25, 1.0]; 64] };
    let white = [1.0, 1.0, 1.0, 1.0];
    let px = |m: f64| run(&grey, &[("lowColor", &white), ("highColor", &white), ("composite", &[m])]).data[0][0];
    assert!((px(5.0) - 1.25).abs() < 1e-5 && (px(6.0) - 0.75).abs() < 1e-5);
    for d in PARAMS {
        for v in [f64::NAN, 1e300, -1e300] {
            let n = majestic_core::params::flat_len(std::slice::from_ref(d));
            run(&grey, &[(d.id, &[v, v, v, v][..n])]);
            run(&grey, &[("rotate", &[33.0]), (d.id, &[v, v, v, v][..n])]);
        }
    }
}

#[test]
fn random_cell_size_changes_only_the_cell_patterns() {
    for pattern in 0..PATTERNS.len() {
        let plain = values(pattern, 96, 64, &[("size", &[16.0])]);
        let sized = values(pattern, 96, 64, &[("size", &[16.0]), ("cellSize", &[100.0])]);
        assert_eq!(plain != sized, pattern >= 5, "{pattern}");
        assert!(sized.iter().all(|v| v.is_finite()));
    }
    // A tiny amount stays close to the plain cells: the wide search finds the same points (but
    // for a few pixels whose nearest point circles in from two cells away).
    let a = values(5, 96, 64, &[("size", &[16.0])]);
    let b = values(5, 96, 64, &[("size", &[16.0]), ("cellSize", &[0.001])]);
    assert!(a.iter().zip(&b).filter(|(a, b)| (**a - **b).abs() > 1e-3).count() < a.len() / 50);
}
