use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])]) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
    out
}

fn white() -> Image {
    Image { width: 200, height: 120, data: vec![[1.0; 4]; 200 * 120] }
}

fn kept(img: &Image) -> f32 {
    img.data.iter().map(|p| p[3]).sum::<f32>() / img.data.len() as f32
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_WipeShapes");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 8 + 1 + 4 + 12 + 4 + 12 + 8);
}

#[test]
fn every_pattern_is_exact_at_the_ends_and_wipes_steadily() {
    for (pat, name) in PATTERNS.iter().enumerate() {
        let pt = [pat as f64];
        let start = run(&white(), &[("pattern", &pt), ("progress", &[0.0]), ("size", &[40.0]), ("edgeWidth", &[5.0])]);
        assert_eq!(start, white(), "{}", name);
        let gone = run(&white(), &[("pattern", &pt), ("progress", &[100.0])]);
        assert!(gone.data.iter().all(|p| *p == [0.0; 4]), "{}", name);
        let quarter = kept(&run(&white(), &[("pattern", &pt), ("progress", &[25.0]), ("size", &[40.0])]));
        let half = kept(&run(&white(), &[("pattern", &pt), ("progress", &[50.0]), ("size", &[40.0])]));
        let late = kept(&run(&white(), &[("pattern", &pt), ("progress", &[75.0]), ("size", &[40.0])]));
        assert!(quarter > half && half > late, "{}: {quarter} {half} {late}", name);
        assert!(half > 0.1 && half < 0.9, "{}: {half}", name);
    }
}

#[test]
fn wedge_sweeps_clockwise_from_the_angle() {
    // A quarter of the way through, the top-right quadrant (seen from the centre) has gone.
    let o = run(&white(), &[("progress", &[30.0]), ("softness", &[0.0])]);
    assert_eq!(o.data[20 * 200 + 120][3], 0.0, "up and a little right: gone");
    assert_eq!(o.data[100 * 200 + 80][3], 1.0, "down-left: still there");
}

#[test]
fn edge_line_takes_the_edge_colour() {
    let o = run(&white(), &[("progress", &[40.0]), ("edgeWidth", &[10.0]), ("edgeColor", &[1.0, 0.0, 0.0, 1.0]), ("softness", &[0.0])]);
    assert!(o.data.iter().any(|p| p[3] > 0.9 && p[1] < 0.2), "a red edge somewhere");
}

#[test]
fn every_extra_setting_changes_the_wipe_and_keeps_the_ends() {
    let cases: &[(f64, &str, f64)] = &[
        (4.0, "angle", 30.0),
        (4.0, "aspect", 250.0),
        (4.0, "order", 1.0),
        (4.0, "gradient", 100.0),
        (4.0, "grunge", 10.0),
        (0.0, "patternSpeed", 0.3),
        (3.0, "patternSpeed", 0.3),
        (6.0, "patternSpeed", 0.3),
        (10.0, "patternSpeed", 0.3),
        (10.0, "edgeOpacity", 30.0),
        (10.0, "edgeShift", 8.0),
        (10.0, "glow", 100.0),
        (10.0, "edgeHardness", 100.0),
        (4.0, "shiftX", 7.0),
        (4.0, "shiftY", 7.0),
        (6.0, "octaves", 6.0),
        (12.0, "octaves", 6.0),
        (3.0, "ringBulge", 80.0),
        (4.0, "radialGradient", 100.0),
        (4.0, "radialGradient", -100.0),
        (8.0, "moireSpread", 300.0),
    ];
    let go = |set: &[(&str, &[f64])]| {
        let img = white();
        let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
        let mut out = img.clone();
        let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 1.3).unwrap();
        out
    };
    for &(pattern, id, v) in cases {
        let (pt, val) = ([pattern], [v]);
        let base: &[(&str, &[f64])] = &[("pattern", &pt), ("size", &[40.0]), ("edgeWidth", &[5.0]), ("edgeColor", &[1.0, 0.0, 0.0, 1.0]), ("progress", &[50.0])];
        let set = [base, &[(id, &val[..])]].concat();
        assert!(go(&set) != go(base), "{id} in {}", PATTERNS[pattern as usize]);
        assert_eq!(go(&[&set[..], &[("progress", &[0.0])]].concat()), white(), "{id}");
        assert!(go(&[&set[..], &[("progress", &[100.0])]].concat()).data.iter().all(|p| *p == [0.0; 4]), "{id}");
    }
    let on: &[(&str, &[f64])] = &[("transition", &[1.0])];
    assert!(go(&[on, &[("progress", &[0.0])]].concat()).data.iter().all(|p| *p == [0.0; 4]));
    assert_eq!(go(&[on, &[("progress", &[100.0])]].concat()), white());
    // Glow settings, on top of a glow.
    let lit: &[(&str, &[f64])] = &[("pattern", &[10.0]), ("progress", &[50.0]), ("glow", &[100.0])];
    for (id, v) in [("glowRed", 0.0), ("glowNoise", 100.0)] {
        assert!(go(&[lit, &[(id, &[v])]].concat()) != go(lit), "{id}");
    }
}

#[test]
fn moire_centres_and_weave_strands_move_on_their_own() {
    let img = Image { width: 96, height: 64, data: vec![[1.0; 4]; 96 * 64] };
    let go = |set: &[(&str, &[f64])]| {
        let mut all: Vec<(&str, &[f64])> = vec![("progress", &[50.0]), ("size", &[30.0])];
        all.extend_from_slice(set);
        let flat = majestic_core::params::with(PARAMS, [96.0, 64.0], &all);
        let mut o = img.clone();
        let mut f = Frame { width: 96, height: 64, pixels: &mut o.data, scale: 1.0 };
        render(&mut f, &Params::new(PARAMS, &flat), 0.7).unwrap();
        o
    };
    let moire = go(&[("pattern", &[8.0])]);
    for id in ["moireFreqA", "moireWidthA", "moireFreqB", "moireWidthB"] {
        assert_ne!(go(&[("pattern", &[8.0]), (id, &[200.0])]), moire, "{id}");
    }
    let wide = go(&[("pattern", &[8.0]), ("moireWidthB", &[200.0])]);
    assert_ne!(go(&[("pattern", &[8.0]), ("moireWidthB", &[200.0]), ("moireRotateB", &[60.0])]), wide);
    let weave = go(&[("pattern", &[9.0])]);
    let h = go(&[("pattern", &[9.0]), ("weaveSpeedH", &[0.5])]);
    let v = go(&[("pattern", &[9.0]), ("weaveSpeedV", &[0.5])]);
    assert!(h != weave && v != weave && h != v);
}
