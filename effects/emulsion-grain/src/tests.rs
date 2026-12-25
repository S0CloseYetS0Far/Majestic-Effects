use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, max_diff, summary, test_card};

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

fn grey(w: usize, h: usize, v: f32) -> Image {
    Image {
        width: w,
        height: h,
        data: vec![[v, v, v, 1.0]; w * h],
    }
}

/// The grain added to channel `ch`: output − input.
fn delta(out: &Image, inp: &Image, ch: usize) -> Vec<f64> {
    out.data
        .iter()
        .zip(&inp.data)
        .map(|(a, b)| (a[ch] - b[ch]) as f64)
        .collect()
}

fn std(v: &[f64]) -> f64 {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

/// Correlation of horizontally neighbouring values of a `w`-wide image.
fn neighbour_corr(v: &[f64], w: usize) -> f64 {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    let (mut num, mut den) = (0.0, 0.0);
    for (i, x) in v.iter().enumerate() {
        den += (x - m).powi(2);
        if (i + 1) % w != 0 {
            num += (x - m) * (v[i + 1] - m);
        }
    }
    num / den
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_EmulsionGrain");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 13 + 7 + 4 + 2);
}

#[test]
fn zero_amount_is_the_identity() {
    let card = test_card(false);
    assert_eq!(run(&card, &[("amount", &[0.0])]), card);
}

#[test]
fn grain_strength_is_amount_at_midtones_at_any_size() {
    let img = grey(256, 256, 0.5);
    for size in [1.0, 2.0, 4.5] {
        let out = run(&img, &[("amount", &[40.0]), ("size", &[size])]);
        let s = std(&delta(&out, &img, 1));
        // 40 % = σ 0.04 at mid-grey.
        assert!((s - 0.04).abs() < 0.004, "size {size}: σ {s}");
    }
}

#[test]
fn bigger_grain_is_smoother_between_neighbours() {
    let img = grey(200, 200, 0.5);
    let c1 = neighbour_corr(&delta(&run(&img, &[("size", &[1.0])]), &img, 0), 200);
    let c4 = neighbour_corr(&delta(&run(&img, &[("size", &[4.0])]), &img, 0), 200);
    assert!(
        c1 < 0.6 && c4 > 0.85,
        "neighbour correlation {c1} at 1 px, {c4} at 4 px"
    );
    // Size 1 at Half resolution is half a pixel: weaker, unblurred.
    let half = run_at(&img, 0.5, 0.0, &[("size", &[1.0]), ("amount", &[40.0])]);
    let s = std(&delta(&half, &img, 1));
    assert!((s - 0.02).abs() < 0.003, "{s}");
}

#[test]
fn grain_is_as_strong_at_the_borders() {
    let img = grey(120, 120, 0.5);
    let out = run(&img, &[("size", &[5.0]), ("amount", &[50.0])]);
    let d = delta(&out, &img, 1);
    let border: Vec<f64> = (0..120)
        .flat_map(|y| [d[y * 120], d[y * 120 + 119]])
        .collect();
    let middle: Vec<f64> = (0..120)
        .flat_map(|y| [d[y * 120 + 59], d[y * 120 + 60]])
        .collect();
    let (b, m) = (std(&border), std(&middle));
    assert!(b > 0.75 * m, "border {b}, middle {m}");
}

#[test]
fn color_grain_zero_is_mono_and_full_is_independent() {
    let img = grey(100, 100, 0.5);
    let mono = run(&img, &[("color", &[0.0])]);
    for p in &mono.data {
        assert!((p[0] - p[1]).abs() < 1e-6 && (p[1] - p[2]).abs() < 1e-6);
    }
    let col = run(&img, &[("color", &[100.0])]);
    let (r, g) = (delta(&col, &img, 0), delta(&col, &img, 1));
    let corr =
        r.iter().zip(&g).map(|(a, b)| a * b).sum::<f64>() / (std(&r) * std(&g) * r.len() as f64);
    assert!(corr.abs() < 0.1, "channels correlate {corr}");
    // The blend keeps the strength.
    let half = run(&img, &[("color", &[50.0])]);
    let (a, b) = (std(&delta(&mono, &img, 0)), std(&delta(&half, &img, 0)));
    assert!((a / b - 1.0).abs() < 0.08, "{a} {b}");
}

#[test]
fn response_follows_shadows_midtones_highlights() {
    assert!((response(0.0, 0.6, 0.4) - 0.6).abs() < 1e-6);
    assert!((response(0.5, 0.6, 0.4) - 1.0).abs() < 1e-6);
    assert!((response(1.0, 0.6, 0.4) - 0.4).abs() < 1e-6);
    assert_eq!(
        response(5.0, 0.6, 0.4),
        response(1.0, 0.6, 0.4),
        "over-range uses Highlights"
    );
    assert!(response(0.9, 0.0, 0.0) >= 0.0);
    // On pictures: dark grey gets less grain than mid-grey with the defaults.
    let (dark, mid) = (grey(128, 128, 0.05), grey(128, 128, 0.5));
    let sd = std(&delta(&run(&dark, &[]), &dark, 1));
    let sm = std(&delta(&run(&mid, &[]), &mid, 1));
    assert!(sd < 0.85 * sm, "dark {sd}, mid {sm}");
}

#[test]
fn every_frame_changes_and_still_holds() {
    let card = test_card(false);
    let (a, b) = (
        run_at(&card, 1.0, 0.0, &[]),
        run_at(&card, 1.0, 1.0 / 24.0, &[]),
    );
    assert!(max_diff(&a, &b) > 0.02);
    assert_eq!(
        run_at(&card, 1.0, 1.0 / 24.0, &[]),
        b,
        "the same frame renders the same"
    );
    let still = [("animate", &[1.0][..])];
    assert_eq!(
        run_at(&card, 1.0, 0.0, &still),
        run_at(&card, 1.0, 2.5, &still)
    );
    assert!(max_diff(&a, &run(&card, &[("seed", &[3.0])])) > 0.02);
}

#[test]
fn transparent_pixels_stay_transparent_and_colour_never_goes_negative() {
    let card = test_card(false);
    let out = run(&card, &[("amount", &[300.0])]);
    for (o, i) in out.data.iter().zip(&card.data) {
        assert_eq!(o[3], i[3]);
        if i[3] == 0.0 {
            assert_eq!(*o, [0.0; 4]);
        }
        assert!(o[0] >= 0.0 && o[1] >= 0.0 && o[2] >= 0.0);
    }
}

#[test]
fn hostile_values_do_not_panic() {
    let card = test_card(true);
    for set in [
        &[("amount", &[f64::NAN][..])][..],
        &[("size", &[1e300])],
        &[("size", &[-1.0]), ("seed", &[f64::INFINITY])],
        &[("shadows", &[f64::NAN]), ("color", &[1e9])],
    ] {
        let out = run_at(&card, 1.0, f64::NAN, set);
        assert!(
            out.data.iter().all(|p| p.iter().all(|v| v.is_finite())),
            "{set:?}"
        );
    }
    run(&Image::new(0, 0), &[]);
    run(&Image::new(1, 1), &[("size", &[30.0])]);
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`. Grain
/// is random, so the 4 × 4 block averages mostly check the overall strength and tone.
#[test]
fn golden_images() {
    let card = test_card(false);
    let got = vec![
        ("defaults", summary(&run(&card, &[]), 1.0)),
        (
            "coarse_colour_strong",
            summary(
                &run_at(
                    &card,
                    1.0,
                    0.5,
                    &[("amount", &[120.0]), ("size", &[3.0]), ("color", &[100.0])],
                ),
                1.0,
            ),
        ),
        (
            "mono_flat_response",
            summary(
                &run(
                    &card,
                    &[
                        ("amount", &[80.0]),
                        ("color", &[0.0]),
                        ("shadows", &[100.0]),
                        ("highlights", &[100.0]),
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
        "defaults",
        "110a22ff100c21ff140b21ff180b20ff1a091eff19081fff200920ff260e20ff290b23ff2a0c22ff1908128000000000110c29ff110b28ffa7a3acffa7a3aeff160723ff1c0a26ff230d2bff93141aff931118ff280826ff19071680000000000d092bff4b4661fffffeffffffffffff524460ff1d0a30ff1f092fffff190cfffd160aff290a2fff16051780000000000c0a33ff100a32ffa4a0b1ffa9a3b5ff1b0933ff1e0a35ff210d35ff90111fff910f21ff2a0a36ff16061a80000000000b0c3aff0e0937ff160c3bff180a3bff1d0b3bff200c3cff200a38ff240b3bff280b3dff2b0a3bff15051f8000000000100c42ff1a4240ff258048ff2a824aff287d46ff257e42ff30854dff274444ff2b0f46ff2c0a42ff16062180000000000a0634bf102435bf133f36bf174337bf1b4136bf1d443abf1f4339bf1b2535bf210836bf200835bf11031b60000000000f0a46df110c45df100745df140846df1a0b49df180a42df1b0842df210a46df240b45df210641df1303217000000000",
    ),
    (
        "coarse_colour_strong",
        "130532ff100222ff0e0320ff261a0cff0e021dff180f14ff05061cff0f0627ff170c27ff272d1bff161a008000000000010a2eff0d0125ffa59aabffafa7a7ff110a3dff1d0226ff09022fff8e0220ff79323fff20093cff12060f8000000000231a34ff5d4970fffffffffffaffffff42405cff2d0123ff2b0235ffff1f0bfff03418ff380348ff18032280000000001a1123ff0f123aff9d9da5ff9ba8b5ff1e203aff34073aff370128ff900b13ff9e101dff0f0047ff1600278000000000102957ff0e0833ff27084dff150d4cff1c0b3bff061823ff2b123dff3c044fff330223ff14023eff16031f8000000000021d53ff1b3f49ff2b7936ff07762dff097c4bff019d43ff146d50ff314455ff46061cff220434ff1b10198000000000030c2dbf012327bf123624bf17472fbf0e602ebf024f42bf043a48bf1d1b3dbf251445bf2b0843bf1805156000000000031457df0f0658df161a4adf100840df251a30df261640df220b47df0f0152df03073bdf311a54df15062b7000000000",
    ),
    (
        "mono_flat_response",
        "1b182dff140e22ff170f21ff160d1eff14071aff140817ff1e0a1dff281225ff2c0f26ff311427ff200f1a8000000000181530ff18122cffa39fa9ffa7a3abff0f0519ff180921ff28132fff97191eff901019ff240820ff1d0c1a80000000000a0728ff4c4a5ffffafafaffffffffff494256ff251534ff22112effff1e13fff71208ff280b2bff18071880000000000c0a2eff0d092cff93929fffada8b9ff1a0d33ff1e0e34ff210c34ff8c111bff8a0d1dff290b32ff1605198000000000110f3aff0b072eff1b1340ff191039ff221341ff241340ff1d0d36ff230c39ff2b0e3eff2e103eff17081e8000000000141145ff17433fff2d874fff348e55ff247c43ff1f763dff42965eff2e4c49ff381b51ff331649ff180a2280000000000a082dbf102533bf0f3c2cbf184237bf174034bf244b3fbf23473dbf1a2533bf27123ebf230c39bf0e0418600000000019154fdf18134ddf100942df150c44df241751df14083ddf15083ddf28134cdf230c45df180336df0d041a7000000000",
    ),
];

#[test]
fn per_channel_amount_and_size() {
    let grey = Image { width: 64, height: 64, data: vec![[0.5, 0.5, 0.5, 1.0]; 64 * 64] };
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [64.0, 64.0], set);
        let mut o = grey.clone();
        let mut frame = Frame { width: 64, height: 64, pixels: &mut o.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        o
    };
    let spread = |img: &Image, c: usize| img.data.iter().map(|p| (p[c] - 0.5).abs()).sum::<f32>();
    let no_red = go(&[("redAmount", &[0.0]), ("color", &[100.0])]);
    assert!(spread(&no_red, 0) < 1e-3 && spread(&no_red, 2) > 0.5);
    let coarse_blue = go(&[("blueSize", &[300.0]), ("color", &[100.0])]);
    assert_ne!(coarse_blue, go(&[("color", &[100.0])]));
}

#[test]
fn midtones_octaves_tint_and_hold() {
    let img = grey(96, 96, 0.5);
    let base = run(&img, &[("color", &[0.0])]);
    let sd = |o: &Image, c: usize| std(&delta(o, &img, c));
    assert!(sd(&run(&img, &[("color", &[0.0]), ("mids", &[0.0])]), 0) < sd(&base, 0) * 0.05);
    // The middle moved to 25 % leaves mid grey past it, towards the highlights' strength.
    assert!(sd(&run(&img, &[("color", &[0.0]), ("midPos", &[25.0])]), 0) < sd(&base, 0) * 0.95);
    let red = run(&img, &[("color", &[0.0]), ("redMidPos", &[-30.0])]);
    assert!(sd(&red, 0) < sd(&red, 1) * 0.95);
    let oct = run(&img, &[("color", &[0.0]), ("octaves", &[3.0])]);
    assert!((sd(&oct, 0) / sd(&base, 0) - 1.0).abs() < 0.2);
    assert!(neighbour_corr(&delta(&oct, &img, 0), 96) > neighbour_corr(&delta(&base, &img, 0), 96));
    let tinted = run(&img, &[("tint", &[1.0, 0.0, 0.0, 1.0])]);
    assert!(sd(&tinted, 0) > 0.0 && sd(&tinted, 1) == 0.0);
    let at = |t: f64| run_at(&img, 1.0, t, &[("hold", &[3.0])]);
    assert_eq!(at(0.0), at(2.0 / 24.0));
    assert_ne!(at(0.0), at(3.0 / 24.0));
}

#[test]
fn large_grain_keeps_its_strength_and_mono_grain_has_its_own_size() {
    let img = grey(640, 640, 0.5);
    for size in [6.0, 9.0, 24.0] {
        let out = run(&img, &[("amount", &[100.0]), ("size", &[size]), ("color", &[0.0])]);
        let sd = std(&delta(&out, &img, 0));
        assert!((sd - 0.1).abs() < 0.015, "{size}: {sd}");
    }
    let small = grey(64, 48, 0.5);
    let set: [(&str, &[f64]); 2] = [("color", &[0.0]), ("size", &[1.5])];
    let base = run(&small, &set);
    assert_ne!(run(&small, &[set[0], set[1], ("monoSize", &[400.0])]), base);
    assert_ne!(run(&small, &[set[0], set[1], ("monoOctaves", &[3.0])]), base);
    for (w, h) in [(0, 0), (1, 1), (1, 9)] {
        run(&grey(w, h, 0.5), &[("size", &[50.0]), ("redSize", &[400.0]), ("octaves", &[6.0])]);
    }
}
