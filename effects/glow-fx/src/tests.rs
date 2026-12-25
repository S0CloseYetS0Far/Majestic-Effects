use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

/// Grey with a bright square in the middle.
fn light(v: f32) -> Image {
    let (w, h) = (200, 200);
    let mut img = Image { width: w, height: h, data: vec![[v, v, v, 1.0]; w * h] };
    for y in 95..105 {
        for x in 95..105 {
            img.data[y * w + x] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    img
}

fn at(img: &Image, x: usize, y: usize) -> [f32; 4] {
    img.data[y * img.width + x]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_GlowFX");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!((PARAMS.len(), flat_len(PARAMS)), (72, 90));
}

#[test]
fn rainbow_is_red_near_and_blue_far() {
    let out = run(&light(0.0), &[("radius", &[90.0]), ("rings", &[1.0])], 0.0);
    let row: Vec<[f32; 4]> = (100..200).step_by(5).map(|x| at(&out, x, 100)).collect();
    let near = at(&out, 106, 100);
    let far = at(&out, 120, 100);
    assert!(near[0] > near[2], "near {near:?} {row:?}");
    assert!(far[2] > far[0], "far {far:?} {row:?}");
    assert!(at(&out, 10, 10)[0] < 0.02);
}

#[test]
fn rings_are_brighter_away_from_the_light_than_next_to_it() {
    let out = run(&light(0.0), &[("mode", &[1.0]), ("radius", &[120.0]), ("ringWidth", &[60.0]), ("output", &[1.0])], 0.0);
    // A ring has a hole: the glow just outside the square is weaker than further out.
    let profile: Vec<f32> = (106..199).map(|x| at(&out, x, 100)[0]).collect();
    let peak = profile.iter().cloned().fold(0.0f32, f32::max);
    let first = profile[0];
    assert!(peak > first * 1.05 || first < 1e-3, "{first} vs {peak}");
}

#[test]
fn darks_darken_around_dark_areas() {
    // Light grey with a black square: Darks spreads the black.
    let (w, h) = (200, 200);
    let mut img = Image { width: w, height: h, data: vec![[0.8, 0.8, 0.8, 1.0]; w * h] };
    for y in 90..110 {
        for x in 90..110 {
            img.data[y * w + x] = [0.0, 0.0, 0.0, 1.0];
        }
    }
    let out = run(&img, &[("mode", &[2.0]), ("threshold", &[50.0]), ("radius", &[60.0])], 0.0);
    assert!(at(&out, 115, 100)[0] < 0.75, "{:?}", at(&out, 115, 100));
    assert!((at(&out, 5, 5)[0] - 0.8).abs() < 0.02);
}

#[test]
fn noise_breaks_the_glow_up_and_moves() {
    let a = run(&light(0.0), &[("mode", &[3.0]), ("noiseSize", &[20.0]), ("noiseSpeed", &[2.0])], 0.0);
    let b = run(&light(0.0), &[("mode", &[3.0]), ("noiseSize", &[20.0]), ("noiseSpeed", &[2.0])], 1.0);
    assert_ne!(a, b);
    assert_eq!(run(&light(0.2), &[("strength", &[0.0])], 0.0), light(0.2));
}

#[test]
fn distance_spills_outward_with_blue_reaching_furthest() {
    let o = run(&light(0.0), &[("mode", &[5.0]), ("radius", &[60.0]), ("tint", &[1.0, 1.0, 1.0, 1.0])], 0.0);
    // Inside the light: nothing added (it is the light itself).
    assert!((at(&o, 100, 100)[0] - 1.0).abs() < 1e-3);
    // Outside: glow, bluer further out (blue spreads 1.4× as far).
    let near = at(&o, 112, 100);
    let far = at(&o, 140, 100);
    assert!(near[0] > 0.01, "{near:?}");
    assert!(far[2] > far[0], "{far:?}");
    let flat = run(&light(0.0), &[("mode", &[5.0]), ("fringe", &[0.0]), ("tint", &[1.0, 1.0, 1.0, 1.0])], 0.0);
    let f = at(&flat, 140, 100);
    assert!((f[2] - f[0]).abs() < 1e-4, "no fringe: {f:?}");
}

#[test]
fn aura_ultra_and_halation() {
    let white = [("tint", &[1.0, 1.0, 1.0, 1.0][..])];
    // Aura: bluer at the fringe than near the light.
    let a = run(&light(0.0), &[("mode", &[6.0]), ("radius", &[60.0]), white[0]], 0.0);
    let (near, far) = (at(&a, 108, 100), at(&a, 140, 100));
    assert!(far[2] / far[0].max(1e-6) > near[2] / near[0].max(1e-6), "{near:?} {far:?}");
    // Ultra with Stretch Y 0: a sideways glow only (streaks off, after glow off).
    let u = run(&light(0.0), &[("mode", &[7.0]), ("stretchY", &[0.0]), ("streaks", &[0.0]), ("afterGlow", &[0.0]), white[0]], 0.0);
    assert!(at(&u, 115, 100)[0] > 0.01 && at(&u, 100, 115)[0] < 1e-4);
    // Halation: red past the edge, nothing added inside the light.
    let hl = run(&light(0.0), &[("mode", &[8.0]), ("radius", &[60.0])], 0.0);
    let e = at(&hl, 107, 100);
    assert!(e[0] > e[2] * 3.0 && e[0] > 0.01, "{e:?}");
    assert!((at(&hl, 100, 100)[0] - 1.0).abs() < 1e-3);
}

#[test]
fn color_rings_repeat_the_spectrum_and_move_with_their_speed() {
    // Red turning into blue and back, going outwards: count the changes.
    let changes = |rings: f64| {
        let out = run(&light(0.0), &[("radius", &[90.0]), ("rings", &[rings]), ("output", &[1.0])], 0.0);
        let signs: Vec<bool> = (106..150).map(|x| at(&out, x, 100)).map(|q| q[0] > q[2]).collect();
        signs.windows(2).filter(|w| w[0] != w[1]).count()
    };
    assert!(changes(8.0) > changes(1.0) + 2, "{} {}", changes(8.0), changes(1.0));
    let speed: &[(&str, &[f64])] = &[("ringSpeed", &[0.5])];
    assert!(run(&light(0.0), speed, 0.0) != run(&light(0.0), speed, 0.7));
}

#[test]
fn colour_widths_falloff_darkness_and_noise_amount_work() {
    let base: &[(&str, &[f64])] = &[("mode", &[5.0]), ("output", &[1.0]), ("radius", &[60.0])];
    let go = |set: &[(&str, &[f64])]| run(&light(0.0), &[base, set].concat(), 0.0);
    assert!(go(&[("widthBlue", &[300.0])]) != go(&[]));
    for (mode, id, v) in [(7.0, "glowFalloff", 90.0), (4.0, "darkness", 0.0), (3.0, "noiseAmp", 0.0), (6.0, "phaseRed", 0.7)] {
        let img = light(0.5);
        let a = run(&img, &[("mode", &[mode])], 0.0);
        let b = run(&img, &[("mode", &[mode]), (id, &[v])], 0.0);
        assert!(a != b, "{id}");
    }
}

#[test]
fn second_pass_controls_change_their_mode() {
    let img = light(0.3);
    let cases: &[(f64, &str, &[f64])] = &[
        (0.0, "edgeMode", &[1.0]), (0.0, "ringFreqBlue", &[200.0]), (6.0, "outerBright", &[250.0]),
        (1.0, "thickRed", &[200.0]), (4.0, "haloColor", &[1.0, 0.0, 0.0, 1.0]), (4.0, "darkWidth", &[250.0]),
        (4.0, "protect", &[100.0]), (3.0, "noiseRelY", &[400.0]), (3.0, "spreadX", &[100.0]),
        (3.0, "jitterRate", &[10.0]), (8.0, "halSpread", &[200.0]), (8.0, "halInside", &[100.0]),
        (8.0, "halEdge", &[4.0]), (7.0, "afterColor", &[1.0, 0.0, 0.0, 1.0]), (7.0, "afterWidth", &[250.0]),
        (7.0, "streaksV", &[0.0]), (7.0, "edgeDetect", &[3.0]), (7.0, "texture", &[100.0]),
        (2.0, "darkColor", &[100.0]), (2.0, "atmosphere", &[100.0]), (2.0, "sourceBright", &[50.0]),
    ];
    for &(mode, id, v) in cases {
        let img = if mode == 2.0 {
            let mut d = light(0.8);
            for y in 40..60 {
                for x in 40..60 {
                    d.data[y * 200 + x] = [0.3, 0.0, 0.0, 1.0];
                }
            }
            d
        } else {
            img.clone()
        };
        let base: &[(&str, &[f64])] = &[("mode", &[mode]), ("radius", &[60.0])];
        let a = run(&img, base, 0.55);
        let b = run(&img, &[base, &[(id, v)]].concat(), 0.55);
        assert!(a != b, "{id}");
        assert!(b.data.iter().all(|q| q.iter().all(|v| v.is_finite())), "{id}");
    }
}

#[test]
fn tiny_and_hostile_inputs() {
    for (w, h) in [(0, 0), (1, 1), (1, 7), (7, 1)] {
        let img = Image { width: w, height: h, data: vec![[1.0; 4]; w * h] };
        for mode in 0..MODES.len() {
            run(&img, &[("mode", &[mode as f64]), ("edgeMode", &[1.0]), ("edgeDetect", &[1.0]), ("texture", &[50.0])], 1.0);
        }
    }
    for mode in 0..MODES.len() {
        run(&light(0.4), &[("mode", &[mode as f64]), ("radius", &[f64::NAN]), ("noiseSize", &[1e300]), ("halEdge", &[1e300]), ("darkWidth", &[f64::INFINITY])], 1e9);
    }
}

#[test]
fn edge_smooth_and_thin_change_the_edge_glow() {
    let base = [("mode", &[7.0][..]), ("output", &[1.0]), ("edgeDetect", &[3.0]), ("radius", &[12.0])];
    let go = |more: &[(&'static str, &'static [f64])]| {
        let mut v: Vec<(&str, &[f64])> = base.to_vec();
        v.extend_from_slice(more);
        run(&light(0.0), &v, 0.0)
    };
    let sum = |i: &Image| i.data.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>();
    let plain = go(&[]);
    assert_eq!(go(&[("edgeSmooth", &[0.0]), ("edgeThin", &[0.0])]), plain);
    assert!(sum(&go(&[("edgeThin", &[100.0])])) < 0.9 * sum(&plain));
    assert_ne!(go(&[("edgeSmooth", &[4.0])]), plain);
}
