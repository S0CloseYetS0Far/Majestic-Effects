use super::*;
use majestic_core::Image;
use majestic_core::params::{flat_len, manifest_json, validate, with};

fn run(img: &Image, set: &[(&str, &[f64])], t: f64) -> Image {
    let flat = with(PARAMS, [img.width as f64, img.height as f64], set);
    let mut out = img.clone();
    let mut frame = Frame { width: out.width, height: out.height, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
    out
}

fn white() -> Image {
    Image { width: 160, height: 90, data: vec![[1.0; 4]; 160 * 90] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Grunge");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 6 + 4 + 2 + 11 + 4 + 8 + 5);
}

#[test]
fn dirt_only_darkens_and_edges_are_dirtier() {
    let o = run(&white(), &[("scale", &[30.0])], 0.0);
    assert!(o.data.iter().all(|p| p[0] <= 1.0 && p[0] >= 0.0 && p[3] == 1.0));
    let mean = |x0: usize, x1: usize| (x0..x1).map(|x| (30..60).map(|y| o.data[y * 160 + x][0]).sum::<f32>()).sum::<f32>();
    assert!(mean(0, 5) < mean(78, 83), "edge darker than middle");
    assert_eq!(run(&white(), &[("amount", &[0.0])], 0.0), white());
    assert_eq!(o, run(&white(), &[("scale", &[30.0])], 3.0), "still unless Animate");
    assert_ne!(run(&white(), &[("animate", &[1.0])], 0.0), run(&white(), &[("animate", &[1.0])], 0.5));
}

#[test]
fn speck_hair_colour_emboss_blink_shake_and_combine() {
    let grey = Image { width: 160, height: 90, data: vec![[0.5, 0.5, 0.5, 1.0]; 160 * 90] };
    let base: [(&str, &[f64]); 4] = [("stains", &[0.0]), ("speckles", &[0.0]), ("scratches", &[0.0]), ("edges", &[0.0])];
    let go = |extra: &[(&'static str, &[f64])], t: f64| {
        let mut set = base.to_vec();
        for e in extra {
            set.retain(|(a, _)| *a != e.0);
            set.push(*e);
        }
        run(&grey, &set, t)
    };
    let dark = |o: &Image| o.data.iter().filter(|p| p[0] < 0.45).count();
    assert_eq!(go(&[], 0.0), grey);
    let small = go(&[("speckles", &[20.0])], 0.0);
    assert_ne!(go(&[("speckles", &[20.0]), ("speckleSize", &[8.0])], 0.0), small);
    assert!(dark(&go(&[("hairs", &[10.0])], 0.0)) > 50);
    let scr = |v: f64| {
        let v = [v];
        let set: [(&str, &[f64]); 1] = [("scratchOpacity", &v)];
        let mut s = base.to_vec();
        s[2] = ("scratches", &[20.0]);
        s.extend_from_slice(&set);
        run(&grey, &s, 0.0)
    };
    assert_eq!(scr(0.0), grey);
    let st: (&str, &[f64]) = ("stains", &[100.0]);
    let plain = go(&[st], 0.0);
    let green = go(&[st, ("dirt2", &[0.0, 1.0, 0.0, 1.0]), ("dirt2Amount", &[100.0])], 0.0);
    assert!(green.data.iter().any(|p| p[1] > p[0] + 0.05));
    assert_ne!(go(&[st, ("blurDirt", &[4.0])], 0.0), plain);
    assert!(go(&[st, ("emboss", &[200.0])], 0.0).data.iter().any(|p| p[0] > 0.55));
    assert_ne!(go(&[st, ("blink", &[100.0])], 0.0), go(&[st, ("blink", &[100.0])], 0.5));
    assert_ne!(go(&[st, ("shake", &[20.0])], 0.0), go(&[st, ("shake", &[20.0])], 0.5));
    for mode in 1..6 {
        let m = [f64::from(mode)];
        assert_ne!(go(&[st, ("combine", &m[..])], 0.0), plain, "{mode}");
    }
}

#[test]
fn later_combines_edges_background_emboss_angle_shake_and_blink() {
    let grey = Image { width: 200, height: 120, data: vec![[0.4, 0.4, 0.4, 1.0]; 200 * 120] };
    let go = |set: &[(&str, &[f64])]| {
        let flat = with(PARAMS, [200.0, 120.0], set);
        let mut out = grey.clone();
        let mut frame = Frame { width: 200, height: 120, pixels: &mut out.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.4).unwrap();
        out
    };
    for mode in 6..17 {
        let o = go(&[("combine", &[f64::from(mode)])]);
        assert!((mode == 13 || o != grey) && o.data.iter().all(|p| p.iter().all(|v| (0.0..=1.0).contains(v))), "{mode}");
    }
    let base = go(&[]);
    for (id, v) in [("edgeWidth", 300.0), ("invertEdges", 1.0), ("stainOpacity", 20.0), ("background", 50.0)] {
        assert_ne!(go(&[(id, &[v])]), base, "{id}");
    }
    let raised: &[(&str, &[f64])] = &[("emboss", &[200.0])];
    assert_ne!(go(&[raised[0], ("embossAngle", &[0.0])]), go(raised));
    let shaking: &[(&str, &[f64])] = &[("shake", &[40.0])];
    assert_ne!(go(&[shaking[0], ("shakeX", &[0.0])]), go(shaking));
    assert_eq!(go(&[shaking[0], ("shakeX", &[0.0]), ("shakeY", &[0.0])]), base);
    let blinking: &[(&str, &[f64])] = &[("blink", &[100.0])];
    assert_ne!(go(&[blinking[0], ("blinkTogether", &[0.0])]), go(blinking));
}

#[test]
fn edge_frame_and_blur_directions() {
    let go = |set: &[(&str, &[f64])]| run(&white(), &[&[("edges", &[100.0][..]), ("stains", &[0.0]), ("speckles", &[0.0]), ("scratches", &[0.0])][..], set].concat(), 0.0);
    for (id, v) in [("edgeHeight", 50.0), ("edgeShiftX", 30.0), ("edgeShiftY", 20.0)] {
        assert_ne!(go(&[]), go(&[(id, &[v])]), "{id}");
    }
    let soft = |extra: &[(&str, &[f64])]| go(&[&[("blurDirt", &[6.0][..])][..], extra].concat());
    assert_eq!(soft(&[]), soft(&[("blurAcross", &[100.0]), ("blurDown", &[100.0])]));
    assert_ne!(soft(&[]), soft(&[("blurAcross", &[0.0])]));
    assert_ne!(soft(&[]), soft(&[("blurDown", &[0.0])]));
}
