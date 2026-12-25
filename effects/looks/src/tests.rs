use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::test_card;

/// A flat picture of one (straight) colour, opaque.
fn flat(w: usize, h: usize, c: [f32; 3]) -> Image {
    let mut img = Image::new(w, h);
    for p in &mut img.data {
        *p = [c[0], c[1], c[2], 1.0];
    }
    img
}

fn render_with(img: &Image, set: &[(&str, &[f64])], texts: &[String], time: f64) -> Result<Image, Error> {
    let flatv = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame {
        width: out.width,
        height: out.height,
        pixels: &mut out.data,
        scale: 1.0,
    };
    render(&mut frame, &Params::with_texts(PARAMS, &flatv, texts), time)?;
    Ok(out)
}

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    render_with(img, set, &[], 1.0).unwrap()
}

fn max_diff(a: &Image, b: &Image) -> f32 {
    a.data
        .iter()
        .zip(&b.data)
        .map(|(p, q)| (0..4).map(|i| (p[i] - q[i]).abs()).fold(0.0, f32::max))
        .fold(0.0, f32::max)
}

fn px(img: &Image, x: usize, y: usize) -> Px {
    img.data[y * img.width + x]
}

const ON: &[f64] = &[1.0];
const OFF: &[f64] = &[0.0];

// ---------------------------------------------------------------- the effect

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Looks");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(v["api"], 2, "the LUT path is a text parameter: plug-in API 2 (helper)");
    assert_eq!(PARAMS.len(), N_PARAMS);
    assert!(flat_len(PARAMS) > 150);
    // Every tool has its On, Strength and Order, and is in TOOLS once.
    for (_, t) in TOOLS {
        for s in ["On", "Str", "Ord"] {
            assert!(PARAMS.iter().any(|p| p.id == format!("{t}{s}")), "{t}{s}");
        }
    }
    assert_eq!(TOOLS.len(), 23);
}

#[test]
fn a_new_m_looks_changes_nothing() {
    let card = test_card(true);
    assert_eq!(run(&card, &[]), card, "every tool starts off");
    // A tool that is on at 0 %, or in a stage that is off, does nothing either.
    assert_eq!(run(&card, &[("expoOn", ON), ("expoStops", &[2.0]), ("expoStr", &[0.0])]), card);
    assert_eq!(run(&card, &[("expoOn", ON), ("expoStops", &[2.0]), ("captureOn", OFF)]), card);
    assert_eq!(run(&card, &[("expoOn", ON), ("expoStops", &[2.0]), ("mix", &[0.0])]), card);
}

#[test]
fn neutral_settings_are_neutral() {
    let card = test_card(false);
    // Tools whose defaults are neutral, switched on: nothing visible changes (only the float
    // round trip of decoding and encoding).
    for t in ["lgg", "curve", "hs", "rng", "cont", "expo", "roll"] {
        let on = format!("{t}On");
        let got = run(&card, &[(on.as_str(), ON)]);
        let d = max_diff(&got, &card);
        // Highlight Roll-off leaves everything under its knee alone; the card's white disc is
        // over it, so check the rest only.
        if t == "roll" {
            assert!((px(&got, 40, 20)[0] - px(&card, 40, 20)[0]).abs() < 1e-5);
        } else {
            assert!(d < 1e-4, "{t}: {d}");
        }
    }
}

#[test]
fn alpha_is_kept_and_transparent_stays_transparent() {
    let card = test_card(false);
    let got = run(
        &card,
        &[("lggOn", ON), ("liftLevel", &[20.0]), ("mistOn", ON), ("grainOn", ON), ("halOn", ON)],
    );
    for (a, b) in got.data.iter().zip(&card.data) {
        assert_eq!(a[3], b[3]);
        if b[3] == 0.0 {
            assert_eq!(a, b, "a transparent pixel stays transparent");
        }
    }
}

#[test]
fn float_footage_stays_finite() {
    // HDR values (4.0) and negatives, every tool on.
    let mut card = test_card(true);
    card.data[0] = [-0.5, 2.0, 1e6, 1.0];
    let mut set: Vec<(String, Vec<f64>)> = TOOLS
        .iter()
        .filter(|(_, t)| *t != "lut")
        .map(|(_, t)| (format!("{t}On"), vec![1.0]))
        .collect();
    set.push(("expoStops".into(), vec![3.0]));
    set.push(("liftLevel".into(), vec![-30.0]));
    let refs: Vec<(&str, &[f64])> = set.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let got = run(&card, &refs);
    assert!(got.data.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn mix_blends_with_the_original() {
    let img = flat(8, 8, [0.25, 0.25, 0.25]);
    let full = run(&img, &[("lggOn", ON), ("gainLevel", &[200.0])]);
    let half = run(&img, &[("lggOn", ON), ("gainLevel", &[200.0]), ("mix", &[50.0])]);
    assert!((px(&full, 3, 3)[0] - 0.5).abs() < 1e-5);
    assert!((px(&half, 3, 3)[0] - 0.375).abs() < 1e-5);
}

#[test]
fn strength_is_a_mix_of_the_tool() {
    let img = flat(8, 8, [0.25, 0.25, 0.25]);
    let got = run(&img, &[("lggOn", ON), ("gainLevel", &[200.0]), ("lggStr", &[25.0])]);
    assert!((px(&got, 3, 3)[0] - 0.3125).abs() < 1e-5);
}

#[test]
fn order_within_a_stage_follows_order() {
    let img = flat(8, 8, [0.4, 0.4, 0.4]);
    // Gain ×2 then contrast 2 around 0.5, or the other way round.
    let base: &[(&str, &[f64])] = &[("lggOn", ON), ("gainLevel", &[200.0]), ("contOn", ON), ("contAmount", &[200.0]), ("contPivot", &[50.0])];
    let a = run(&img, base);
    let mut swapped = base.to_vec();
    swapped.push(("lggOrd", &[6.0]));
    let b = run(&img, &swapped);
    // Gain first: 0.8 → contrast 1.1. Contrast first: 0.3 → gain 0.6.
    assert!((px(&a, 1, 1)[0] - 1.1).abs() < 1e-5, "{:?}", px(&a, 1, 1));
    assert!((px(&b, 1, 1)[0] - 0.6).abs() < 1e-5, "{:?}", px(&b, 1, 1));
}

#[test]
fn the_plan_follows_stages_then_order() {
    let flatv = with(
        PARAMS,
        [8.0, 8.0],
        &[("lutOn", ON), ("lggOn", ON), ("expoOn", ON), ("spotOn", ON), ("filmOn", ON), ("filmOrd", &[1.0]), ("expoOrd", &[2.0])],
    );
    let p = Params::new(PARAMS, &flatv);
    let names: Vec<&str> = plan(&p).iter().map(|t| t.1).collect();
    assert_eq!(names, ["spot", "film", "expo", "lgg", "lut"]);
}

// ---------------------------------------------------------------- 5 · Grade

#[test]
fn lift_gamma_gain_levels() {
    let img = flat(4, 4, [0.0, 0.25, 1.0]);
    let got = px(&run(&img, &[("lggOn", ON), ("liftLevel", &[10.0])]), 0, 0);
    assert!((got[0] - 0.1).abs() < 1e-5 && (got[2] - 1.0).abs() < 1e-5, "lift raises black, keeps white: {got:?}");
    let got = px(&run(&img, &[("lggOn", ON), ("gammaLevel", &[50.0])]), 0, 0);
    // Gamma level 50 → γ = 2: 0.25^(1/2) = 0.5, ends kept.
    assert!((got[1] - 0.5).abs() < 1e-4 && got[0].abs() < 1e-6 && (got[2] - 1.0).abs() < 1e-5, "{got:?}");
    let got = px(&run(&img, &[("lggOn", ON), ("gainLevel", &[50.0])]), 0, 0);
    assert!((got[1] - 0.125).abs() < 1e-5 && (got[2] - 0.5).abs() < 1e-5);
}

#[test]
fn colour_wheels_tint_without_changing_brightness_much() {
    let img = flat(4, 4, [0.5, 0.5, 0.5]);
    let warm = px(&run(&img, &[("lggOn", ON), ("gainHue", &[30.0]), ("gainAmount", &[50.0])]), 0, 0);
    assert!(warm[0] > 0.5 && warm[2] < 0.5, "gain pushed towards orange: {warm:?}");
    let teal = px(&run(&img, &[("lggOn", ON), ("liftHue", &[190.0]), ("liftAmount", &[100.0])]), 0, 0);
    assert!(teal[2] > teal[0], "lift pushed towards teal: {teal:?}");
}

#[test]
fn curves_bend_the_tones() {
    let img = flat(4, 4, [0.5, 0.5, 0.25]);
    let got = px(&run(&img, &[("curveOn", ON), ("curveM2", &[70.0])]), 0, 0);
    assert!((got[0] - 0.7).abs() < 1e-4, "{got:?}");
    let got = px(&run(&img, &[("curveOn", ON), ("curveB1", &[40.0])]), 0, 0);
    assert!((got[2] - 0.4).abs() < 1e-4 && (got[0] - 0.5).abs() < 1e-4, "blue only: {got:?}");
}

#[test]
fn hue_saturation_keeps_luma() {
    let img = flat(4, 4, [0.8, 0.3, 0.2]);
    let l = cm::luma([0.8, 0.3, 0.2]);
    let grey = px(&run(&img, &[("hsOn", ON), ("hsSat", &[0.0])]), 0, 0);
    assert!((grey[0] - l).abs() < 1e-4 && (grey[1] - l).abs() < 1e-4 && (grey[2] - l).abs() < 1e-4);
    let turned = px(&run(&img, &[("hsOn", ON), ("hsHue", &[120.0])]), 0, 0);
    assert!((cm::luma([turned[0], turned[1], turned[2]]) - l).abs() < 1e-4);
    assert!(turned[1] > turned[0], "red turned towards green: {turned:?}");
}

#[test]
fn colour_range_touches_only_its_hues() {
    let mut img = flat(2, 1, [0.9, 0.2, 0.1]);
    img.data[1] = [0.1, 0.2, 0.9, 1.0];
    let got = run(&img, &[("rngOn", ON), ("rngHue", &[10.0]), ("rngSat", &[0.0])]);
    let (red, blue) = (px(&got, 0, 0), px(&got, 1, 0));
    assert!((red[0] - red[2]).abs() < 0.05, "the red is desaturated: {red:?}");
    assert!((blue[2] - 0.9).abs() < 1e-4 && (blue[0] - 0.1).abs() < 1e-4, "the blue isn't: {blue:?}");
}

#[test]
fn contrast_turns_around_the_pivot() {
    let mut img = flat(2, 1, [0.25, 0.25, 0.25]);
    img.data[1] = [0.75, 0.75, 0.75, 1.0];
    let got = run(&img, &[("contOn", ON), ("contAmount", &[200.0]), ("contPivot", &[50.0])]);
    assert!(px(&got, 0, 0)[0].abs() < 1e-5 && (px(&got, 1, 0)[0] - 1.0).abs() < 1e-5);
}

#[test]
fn teal_and_orange_warms_skin_and_cools_the_rest() {
    let mut img = flat(3, 1, [0.8, 0.55, 0.4]); // skin
    img.data[1] = [0.3, 0.55, 0.5, 1.0]; // a green-cyan background
    img.data[2] = [0.5, 0.5, 0.5, 1.0]; // grey
    let got = run(&img, &[("toOn", ON), ("toPush", &[80.0])]);
    let (h0, s0) = cm::hue_sat([0.8, 0.55, 0.4]);
    let s = px(&got, 0, 0);
    let (h1, s1) = cm::hue_sat([s[0], s[1], s[2]]);
    // Pulled towards the orange hue (30°), and a little richer.
    assert!(cm::angle_diff(h1, 30.0).abs() <= cm::angle_diff(h0, 30.0).abs() && s1 >= s0, "skin goes warm: {h0}→{h1}, {s0}→{s1}");
    let b = px(&got, 1, 0);
    let (hb, _) = cm::hue_sat([b[0], b[1], b[2]]);
    let (hb0, _) = cm::hue_sat([0.3, 0.55, 0.5]);
    assert!(cm::angle_diff(hb, 190.0).abs() < cm::angle_diff(hb0, 190.0).abs(), "background towards teal: {hb0}→{hb}");
    let g = px(&got, 2, 0);
    assert!((g[0] - 0.5).abs() < 1e-5 && (g[2] - 0.5).abs() < 1e-5, "grey stays grey");
}

#[test]
fn sharpen_raises_edge_contrast_only() {
    let mut img = flat(16, 4, [0.2, 0.2, 0.2]);
    for y in 0..4 {
        for x in 8..16 {
            img.data[y * 16 + x] = [0.8, 0.8, 0.8, 1.0];
        }
    }
    let got = run(&img, &[("sharpOn", ON), ("sharpAmount", &[100.0])]);
    assert!(px(&got, 7, 1)[0] < 0.2 && px(&got, 8, 1)[0] > 0.8, "overshoot at the edge");
    assert!((px(&got, 1, 1)[0] - 0.2).abs() < 1e-4 && (px(&got, 14, 1)[0] - 0.8).abs() < 1e-4, "flat areas kept");
}

fn cube_file(name: &str, n: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> String {
    let dir = std::env::temp_dir().join(format!("majestic-looks-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = format!("LUT_3D_SIZE {n}\n");
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let k = (n - 1) as f32;
                let o = f([r as f32 / k, g as f32 / k, b as f32 / k]);
                s.push_str(&format!("{} {} {}\n", o[0], o[1], o[2]));
            }
        }
    }
    let p = dir.join(name);
    std::fs::write(&p, s).unwrap();
    p.display().to_string()
}

#[test]
fn the_lut_tool_reads_a_cube_file() {
    let card = test_card(false);
    let id = cube_file("id.cube", 9, |c| c);
    let got = render_with(&card, &[("lutOn", ON)], &[id], 1.0).unwrap();
    assert!(max_diff(&got, &card) < 1e-4, "an identity LUT changes nothing");
    let inv = cube_file("inv.cube", 9, |c| [1.0 - c[0], 1.0 - c[1], 1.0 - c[2]]);
    let img = flat(2, 2, [0.2, 0.6, 0.9]);
    let got = px(&render_with(&img, &[("lutOn", ON)], &[inv], 1.0).unwrap(), 0, 0);
    assert!((got[0] - 0.8).abs() < 1e-4 && (got[1] - 0.4).abs() < 1e-4 && (got[2] - 0.1).abs() < 1e-4);
    // A missing file says so (and leaves the frame alone), unless the LUT is off.
    let r = render_with(&img, &[("lutOn", ON)], &["C:/no/such.cube".into()], 1.0);
    assert!(matches!(r, Err(Error::Message(m)) if m.contains("LUT")));
    assert!(render_with(&img, &[], &["C:/no/such.cube".into()], 1.0).is_ok());
}

// ---------------------------------------------------------------- 4 · Capture

#[test]
fn exposure_works_in_linear_light() {
    let img = flat(4, 4, [0.2, 0.2, 0.2]);
    // Linear footage: one stop doubles it.
    let got = px(&run(&img, &[("footage", &[1.0]), ("expoOn", ON), ("expoStops", &[1.0])]), 0, 0);
    assert!((got[0] - 0.4).abs() < 1e-5);
    // Encoded footage: decoded, doubled, encoded again.
    let got = px(&run(&img, &[("expoOn", ON), ("expoStops", &[1.0])]), 0, 0);
    assert!((got[0] - cm::encode(2.0 * cm::decode(0.2))).abs() < 1e-5, "{got:?}");
}

#[test]
fn film_curve_keeps_mid_grey_and_rolls_highlights() {
    let mut img = flat(3, 1, [0.18, 0.18, 0.18]);
    img.data[1] = [4.0, 4.0, 4.0, 1.0];
    img.data[2] = [0.02, 0.02, 0.02, 1.0];
    let got = run(&img, &[("footage", &[1.0]), ("filmOn", ON), ("filmWhite", &[2.0]), ("filmToe", &[0.0])]);
    assert!((px(&got, 0, 0)[0] - 0.18).abs() < 1e-4);
    assert!((px(&got, 1, 0)[0] - 1.0).abs() < 1e-3, "the white point (2 stops) lands on 1");
    assert!(px(&got, 2, 0)[0] < 0.02, "the toe deepens shadows");
}

#[test]
fn highlight_rolloff_keeps_hue() {
    let img = flat(2, 2, [3.0, 1.5, 0.75]);
    let got = px(&run(&img, &[("footage", &[1.0]), ("rollOn", ON), ("rollKnee", &[70.0]), ("rollWhite", &[3.0])]), 0, 0);
    assert!(got[0] < 3.0 && got[0] > 0.5);
    assert!((got[1] / got[0] - 0.5).abs() < 1e-4 && (got[2] / got[0] - 0.25).abs() < 1e-4, "ratios kept: {got:?}");
}

#[test]
fn grain_has_texture_without_shifting_the_mean_and_moves_per_frame() {
    let img = flat(64, 64, [0.4, 0.4, 0.4]);
    let set: &[(&str, &[f64])] = &[("grainOn", ON), ("grainAmount", &[60.0])];
    let a = render_with(&img, set, &[], 1.0).unwrap();
    let vals: Vec<f32> = a.data.iter().map(|p| p[1]).collect();
    let mean = vals.iter().sum::<f32>() / vals.len() as f32;
    let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / vals.len() as f32).sqrt();
    assert!((mean - 0.4).abs() < 0.01, "mean {mean}");
    assert!(sd > 0.01, "visible grain: {sd}");
    let b = render_with(&img, set, &[], 1.0 + 1.0 / 30.0).unwrap();
    assert_ne!(a, b, "a new pattern next frame");
    let still: Vec<(&str, &[f64])> = [set, &[("grainAnimated", OFF)]].concat();
    assert_eq!(render_with(&img, &still, &[], 1.0).unwrap(), render_with(&img, &still, &[], 2.0).unwrap());
    assert_eq!(a, render_with(&img, set, &[], 1.0).unwrap(), "repeatable");
}

// ---------------------------------------------------------------- 3 · Optics

#[test]
fn vignette_darkens_corners_not_the_centre() {
    let img = flat(40, 30, [0.5, 0.5, 0.5]);
    let got = run(&img, &[("vigOn", ON), ("vigAmount", &[80.0])]);
    assert!((px(&got, 20, 15)[0] - 0.5).abs() < 1e-4);
    assert!(px(&got, 0, 0)[0] < 0.4);
}

#[test]
fn chromatic_aberration_and_distortion_leave_the_centre() {
    let card = test_card(false);
    for set in [
        vec![("caOn", ON), ("caAmount", &[6.0][..])],
        vec![("distOn", ON), ("distAmount", &[60.0][..])],
        vec![("distOn", ON), ("distAmount", &[-60.0][..])],
    ] {
        let got = run(&card, &set);
        let c = px(&got, 24, 16);
        let o = px(&card, 24, 16);
        assert!((c[0] - o[0]).abs() < 0.02, "{set:?}: centre kept");
        assert!(max_diff(&got, &card) > 0.02, "{set:?}: the edges change");
    }
    // A flat picture has nothing to split.
    let img = flat(20, 20, [0.3, 0.5, 0.7]);
    assert!(max_diff(&run(&img, &[("caOn", ON), ("caAmount", &[10.0])]), &img) < 1e-4);
}

#[test]
fn edge_blur_softens_the_edges_only() {
    let mut img = flat(60, 40, [0.0; 3]);
    for (i, p) in img.data.iter_mut().enumerate() {
        let v = if (i % 60 + i / 60) % 2 == 0 { 1.0 } else { 0.0 };
        *p = [v, v, v, 1.0];
    }
    let got = run(&img, &[("edgeOn", ON), ("edgeBlur", &[5.0]), ("edgeStart", &[30.0])]);
    assert!((px(&got, 30, 20)[0] - px(&img, 30, 20)[0]).abs() < 1e-5, "the centre is sharp");
    let corner = px(&got, 1, 1)[0];
    assert!(corner > 0.2 && corner < 0.8, "the corner is blurred: {corner}");
}

#[test]
fn halation_glows_red_around_highlights() {
    let mut img = flat(60, 60, [0.05, 0.05, 0.05]);
    for y in 25..35 {
        for x in 25..35 {
            img.data[y * 60 + x] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    let got = run(&img, &[("halOn", ON), ("halSize", &[6.0]), ("halAmount", &[150.0])]);
    let near = px(&got, 38, 30);
    assert!(near[0] > near[2] + 0.02, "a red-orange glow next to the highlight: {near:?}");
    let far = px(&got, 2, 2);
    assert!((far[0] - 0.05).abs() < 0.02, "nothing far away: {far:?}");
}

// ---------------------------------------------------------------- 2 · Filter

#[test]
fn mist_spreads_highlights() {
    let mut img = flat(60, 60, [0.05, 0.05, 0.05]);
    img.data[30 * 60 + 30] = [1.0, 1.0, 1.0, 1.0];
    for y in 28..33 {
        for x in 28..33 {
            img.data[y * 60 + x] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    let got = run(&img, &[("mistOn", ON), ("mistSize", &[8.0]), ("mistGlow", &[150.0])]);
    assert!(px(&got, 36, 30)[0] > 0.08, "glow around the highlight");
}

#[test]
fn grad_filter_darkens_one_side_by_its_density() {
    let img = flat(20, 40, [0.4, 0.4, 0.4]);
    let got = run(&img, &[("footage", &[1.0]), ("gradOn", ON), ("gradDensity", &[1.0]), ("gradSoftness", &[10.0]), ("gradCenter", &[10.0, 20.0])]);
    assert!((px(&got, 10, 0)[0] - 0.2).abs() < 1e-3, "top: one stop down");
    assert!((px(&got, 10, 39)[0] - 0.4).abs() < 1e-3, "bottom: untouched");
}

#[test]
fn colour_temperature_warms_without_changing_brightness() {
    let img = flat(4, 4, [0.3, 0.3, 0.3]);
    let got = px(&run(&img, &[("footage", &[1.0]), ("tempOn", ON), ("tempWarmth", &[60.0])]), 0, 0);
    assert!(got[0] > got[2]);
    assert!((cm::luma([got[0], got[1], got[2]]) - 0.3).abs() < 1e-4);
}

// ---------------------------------------------------------------- 1 · Scene

#[test]
fn light_spot_adds_stops_inside_its_radius() {
    let img = flat(100, 100, [0.1, 0.1, 0.1]);
    let got = run(&img, &[("footage", &[1.0]), ("spotOn", ON), ("spotStops", &[1.0]), ("spotRadius", &[20.0]), ("spotFeather", &[10.0])]);
    assert!((px(&got, 50, 50)[0] - 0.2).abs() < 1e-4);
    assert!((px(&got, 2, 2)[0] - 0.1).abs() < 1e-5);
}

#[test]
fn skin_soften_smooths_skin_not_the_rest() {
    let mut img = Image::new(40, 20);
    for y in 0..20 {
        for x in 0..40 {
            let n = if (x * 7 + y * 13) % 5 == 0 { 0.04 } else { -0.01 };
            // Left half skin-coloured, right half blue, both with the same fine texture.
            let c = if x < 20 { [0.78 + n, 0.55 + n, 0.42 + n] } else { [0.2 + n, 0.35 + n, 0.75 + n] };
            img.data[y * 40 + x] = [c[0], c[1], c[2], 1.0];
        }
    }
    let got = run(&img, &[("skinOn", ON), ("skinRadius", &[2.0]), ("skinDetail", &[0.0])]);
    let var = |g: &Image, x0: usize| {
        let v: Vec<f32> = (5..15).flat_map(|y| (x0..x0 + 10).map(move |x| (x, y))).map(|(x, y)| px(g, x, y)[0]).collect();
        let m = v.iter().sum::<f32>() / v.len() as f32;
        v.iter().map(|a| (a - m).powi(2)).sum::<f32>() / v.len() as f32
    };
    assert!(var(&got, 5) < var(&img, 5) * 0.5, "skin smoothed");
    assert!((var(&got, 25) - var(&img, 25)).abs() < var(&img, 25) * 0.1, "blue kept");
}

#[test]
fn tint_tool_and_halation_color_spread() {
    let img = flat(4, 4, [0.0, 0.5, 1.0]);
    assert!(max_diff(&run(&img, &[("tintOn", ON)]), &img) < 1e-5, "neutral");
    let o = px(&run(&img, &[("tintOn", ON), ("tintDarks", &[0.2, 0.0, 0.0, 1.0]), ("tintSat", &[0.0])]), 0, 0);
    assert!(o[0] > o[1] && (o[1] - o[2]).abs() < 1e-5, "{o:?}");
    let card = test_card(true);
    let hal: &[(&str, &[f64])] = &[("halOn", ON), ("halSize", &[4.0]), ("halThreshold", &[30.0])];
    let mut spread = hal.to_vec();
    spread.push(("halColorSpread", &[200.0]));
    assert_ne!(run(&card, hal), run(&card, &spread));
}

#[test]
fn skin_shine_and_shadows_move_only_bright_or_dark_skin() {
    let base: &[(&str, &[f64])] = &[("skinOn", &[1.0]), ("skinShineThr", &[50.0])];
    let bright = flat(16, 16, [0.95, 0.72, 0.6]);
    let dark = flat(16, 16, [0.45, 0.3, 0.22]);
    let on = |img: &Image, id: &'static str, v: f64| {
        let v = [v];
        let mut set = base.to_vec();
        set.push((id, &v));
        px(&run(img, &set), 8, 8)
    };
    assert!(on(&bright, "skinShine", 100.0)[0] < px(&run(&bright, base), 8, 8)[0] - 0.05);
    assert!(on(&bright, "skinShineSat", 0.0)[0] - on(&bright, "skinShineSat", 0.0)[2] < 0.3);
    assert!(on(&dark, "skinShadow", 100.0)[0] > px(&run(&dark, base), 8, 8)[0] + 0.05);
}

#[test]
fn halation_edge_band_and_inside_softness() {
    let mut img = flat(64, 64, [0.0; 3]);
    for y in 12..52 {
        for x in 12..52 {
            let v = if x % 2 == 0 { 1.0 } else { 0.9 };
            img.data[y * 64 + x] = [v, v, v, 1.0];
        }
    }
    let base: &[(&str, &[f64])] = &[("halOn", &[1.0]), ("halCombine", &[2.0]), ("halSpread", &[0.0]), ("halSize", &[4.0])];
    let with_set = |id: &'static str, v: f64| {
        let v = [v];
        let mut set = base.to_vec();
        set.push((id, &v));
        run(&img, &set)
    };
    let full = run(&img, base);
    assert!(px(&with_set("halBand", 3.0), 32, 32)[0] < px(&full, 32, 32)[0] * 0.7);
    let add: &[(&str, &[f64])] = &[("halOn", &[1.0]), ("halAmount", &[0.0])];
    let sharp = run(&img, add);
    let mut set = add.to_vec();
    set.push(("halInner", &[5.0]));
    let soft = run(&img, &set);
    let step = |i: &Image| (px(i, 32, 32)[0] - px(i, 33, 32)[0]).abs();
    assert!(step(&soft) < step(&sharp) * 0.5);
}
