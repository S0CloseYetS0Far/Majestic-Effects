use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 40;
const H: usize = 20;

struct Host(Option<Vec<Px>>);

impl TimeHost for Host {
    fn frame_at(&mut self, _: f64) -> Option<Vec<Px>> {
        None
    }
    fn layer_at(&mut self, param: &str, _: f64) -> Option<Vec<Px>> {
        assert_eq!(param, "other");
        self.0.clone()
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        None
    }
    fn frame_rate(&self) -> f64 {
        25.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

fn run(a: &[Px], b: Option<&[Px]>, set: &[(&str, &[f64])]) -> Result<Vec<Px>, Error> {
    let mut set = set.to_vec();
    if b.is_some() {
        set.push(("other", &[7.0]));
    }
    let flat = with(PARAMS, [W as f64, H as f64], &set);
    let mut px = a.to_vec();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0, &mut Host(b.map(<[Px]>::to_vec)))?;
    Ok(px)
}

/// A white box (x 10..30) on transparent.
fn boxed() -> Vec<Px> {
    (0..W * H).map(|i| if (10..30).contains(&(i % W)) { [1.0; 4] } else { [0.0; 4] }).collect()
}

fn solid(c: [f32; 3]) -> Vec<Px> {
    vec![[c[0], c[1], c[2], 1.0]; W * H]
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_LayerMix");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 29 + 14 + 1 + 3);
}

#[test]
fn without_a_second_layer_it_says_so() {
    assert!(matches!(run(&boxed(), None, &[]), Err(Error::Message(_))));
}

#[test]
fn blend_modes_follow_the_w3c_formulas() {
    let a = solid([0.5, 0.5, 0.5]);
    let b = solid([0.4, 0.2, 1.0]);
    let mul = run(&a, Some(&b), &[("blend", &[2.0])]).unwrap();
    assert!((mul[0][0] - 0.2).abs() < 1e-5 && (mul[0][2] - 0.5).abs() < 1e-5);
    let normal = run(&boxed(), Some(&b), &[]).unwrap();
    assert_eq!(normal[0], [0.4, 0.2, 1.0, 1.0], "transparent A shows B");
    assert_eq!(normal[15], [1.0; 4]);
    // Luminosity keeps B's hue with A's brightness: grey A of B's luma leaves B unchanged.
    let l = lum([0.4, 0.2, 1.0]);
    let same = run(&solid([l, l, l]), Some(&b), &[("blend", &[16.0])]).unwrap();
    assert!((same[0][0] - 0.4).abs() < 1e-4 && (same[0][2] - 1.0).abs() < 1e-4, "{:?}", same[0]);
}

#[test]
fn math_operations() {
    assert!((math(9, 0.7, 0.5) - 0.2).abs() < 1e-6, "modulo");
    assert!((math(10, 0.7, 0.5) - 0.8).abs() < 1e-6, "bounce");
    assert!((math(11, 1.0, 1.0)).abs() < 1e-6, "xor");
    let d = run(&solid([0.2, 0.9, 0.5]), Some(&solid([0.5, 0.5, 0.5])), &[("mode", &[1.0]), ("op", &[7.0])]).unwrap();
    assert!((d[0][0] - 0.3).abs() < 1e-5 && (d[0][1] - 0.4).abs() < 1e-5 && d[0][2].abs() < 1e-5);
}

#[test]
fn light_wrap_brightens_the_edges_only() {
    let a: Vec<Px> = boxed().iter().map(|p| [p[0] * 0.2, p[1] * 0.2, p[2] * 0.2, p[3]]).collect();
    let o = run(&a, Some(&solid([1.0, 0.5, 0.0])), &[("mode", &[2.0]), ("wrapWidth", &[8.0])]).unwrap();
    let (edge, mid) = (o[10 * W + 10], o[10 * W + 20]);
    assert!(edge[0] > mid[0] + 0.05, "{edge:?} vs {mid:?}");
    assert!((mid[0] - 0.2).abs() < 0.05);
}

#[test]
fn lens_blur_matte_rack_and_convolve() {
    // A stripy picture, blurred only where the lens (B's box) has edges.
    let a: Vec<Px> = (0..W * H).map(|i| if i % 2 == 0 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    let o = run(&a, Some(&boxed()), &[("mode", &[3.0]), ("lensBlur", &[6.0]), ("lensSmooth", &[2.0])]).unwrap();
    assert!((o[10 * W + 10][0] - 0.5).abs() < 0.3 && o[10 * W + 10][0] != a[10 * W + 10][0]);
    assert_eq!(o[10 * W + 20], a[10 * W + 20], "flat lens: untouched");
    let m = run(&solid([1.0, 0.0, 0.0]), Some(&boxed()), &[("mode", &[4.0])]).unwrap();
    assert_eq!(m[0][3], 0.0);
    assert_eq!(m[15], [1.0, 0.0, 0.0, 1.0]);
    let r0 = run(&boxed(), Some(&solid([0.0, 0.0, 1.0])), &[("mode", &[5.0]), ("rack", &[0.0])]).unwrap();
    assert_eq!(r0[15], [1.0; 4], "rack 0: A sharp");
    // Convolving a single bright point with B stamps B's shape there.
    let mut dot = vec![[0.0, 0.0, 0.0, 1.0]; W * H];
    dot[10 * W + 20] = [1.0; 4];
    let mut plus = vec![[0.0f32; 4]; W * H];
    for d in -2i32..=2 {
        plus[(10 * W as i32 + 20 + d) as usize] = [1.0; 4];
        plus[((10 + d) * W as i32 + 20) as usize] = [1.0; 4];
    }
    let c = run(&dot, Some(&plus), &[("mode", &[6.0]), ("kernelSize", &[5.0]), ("boost", &[0.0])]).unwrap();
    assert!(c[10 * W + 22][0] > 0.05 && c[12 * W + 20][0] > 0.05, "arms of the plus");
    assert!(c[12 * W + 22][0] < 1e-4, "not the corners");
}

#[test]
fn matte_edge_noise_roughens_the_edge() {
    let m = run(&solid([1.0, 0.0, 0.0]), Some(&boxed()), &[("mode", &[4.0]), ("matteNoise", &[4.0]), ("matteNoiseSize", &[4.0])]).unwrap();
    let edges: Vec<usize> = (0..H).map(|y| (0..W).find(|x| m[y * W + x][3] >= 0.5).unwrap_or(W)).collect();
    assert!(edges.iter().min() != edges.iter().max(), "{edges:?}");
}

#[test]
fn large_kernels_stay_centred_on_the_point() {
    // A kernel bigger than 15 px runs on a smaller copy; the stamp must still sit on the dot.
    let mut dot = vec![[0.0, 0.0, 0.0, 1.0]; W * H];
    dot[10 * W + 20] = [1.0; 4];
    let c = run(&dot, Some(&boxed()), &[("mode", &[6.0]), ("kernelSize", &[18.0]), ("boost", &[0.0])]).unwrap();
    let (i, _) = c.iter().enumerate().max_by(|a, b| a.1[0].total_cmp(&b.1[0])).unwrap();
    assert!(((i % W) as i32 - 20).abs() <= 2 && ((i / W) as i32 - 10).abs() <= 2, "peak at {}, {}", i % W, i / W);
    let total: f32 = c.iter().map(|p| p[0]).sum();
    assert!(total > 0.3, "{total}");
}

#[test]
fn lens_warp_with_chroma_splits_the_channels() {
    let a: Vec<Px> = (0..W * H).map(|i| if i % 4 < 2 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    let o = run(&a, Some(&boxed()), &[("mode", &[3.0]), ("lensBlur", &[0.0]), ("lensWarp", &[3.0]), ("lensSmooth", &[2.0]), ("lensChroma", &[80.0])]).unwrap();
    assert!(o.iter().any(|p| (p[0] - p[2]).abs() > 0.2), "red and blue land apart");
}

fn flat(v: f32, a: f32) -> Vec<Px> {
    vec![[v * a, v * a, v * a, a]; W * H]
}

#[test]
fn the_added_blend_modes_and_operations() {
    let (a, b) = (flat(0.25, 1.0), flat(0.5, 1.0));
    let blend = |m: f64| run(&a, Some(&b), &[("blend", &[m])]).unwrap()[0][0];
    let near = |x: f32, y: f32| assert!((x - y).abs() < 1e-5, "{x} {y}");
    near(blend(18.0), 0.25); // Subtract
    near(blend(19.0), 0.0); // Linear Burn
    near(blend(20.0), 0.0); // Linear Light
    near(blend(21.0), 0.0); // Vivid Light: burn by 0.5
    near(blend(22.0), 0.5); // Pin Light
    // Dissolve: a half-opaque layer shows entirely in about half the pixels.
    let o = run(&flat(1.0, 0.5), Some(&flat(0.0, 1.0)), &[("blend", &[17.0])]).unwrap();
    assert!(o.iter().all(|p| p[0] == 0.0 || p[0] == 1.0));
    let on = o.iter().filter(|p| p[0] == 1.0).count();
    assert!(on > W * H / 3 && on < 2 * W * H / 3, "{on}");
    let op = |k: f64| run(&a, Some(&b), &[("mode", &[1.0]), ("op", &[k])]).unwrap()[0][0];
    near(op(12.0), 0.25); // Overlay
    near(op(13.0), f32::from(64u8 & 128) / 255.0);
    near(op(14.0), f32::from(64u8 | 128) / 255.0);
    near(op(15.0), 0.5); // 0.25 in steps of 0.5
}

#[test]
fn inputs_and_result_can_be_graded_and_blurred() {
    let (a, b) = (flat(0.25, 1.0), flat(0.5, 1.0));
    let add = |set: &[(&str, &[f64])]| run(&a, Some(&b), &[set, &[("blend", &[1.0][..])]].concat()).unwrap()[0][0];
    let near = |x: f32, y: f32| assert!((x - y).abs() < 1e-4, "{x} {y}");
    near(add(&[]), 0.75);
    near(add(&[("aLights", &[200.0])]), 1.0);
    near(add(&[("bLights", &[0.0])]), 0.25);
    near(add(&[("aDarks", &[20.0])]), 0.75 + 0.15);
    near(add(&[("bDarks", &[20.0])]), 0.75 + 0.1);
    near(add(&[("resLights", &[50.0])]), 0.375);
    near(add(&[("resDarks", &[100.0])]), 1.0);
    // Saturation and hue on a red pixel.
    let red = vec![[0.8, 0.1, 0.1, 1.0f32]; W * H];
    let none = flat(0.0, 0.0);
    for (side, front, back) in [("a", &red, &none), ("b", &none, &red), ("res", &red, &none)] {
        let sat = format!("{side}Sat");
        let o = run(front, Some(back), &[(&sat, &[0.0])]).unwrap()[0];
        assert!((o[0] - o[1]).abs() < 1e-4, "{side}: {o:?}");
        let hue = format!("{side}Hue");
        let o = run(front, Some(back), &[(&hue, &[120.0])]).unwrap()[0];
        assert!(o[1] > o[0], "{side}: {o:?}");
    }
    // Blur spreads the edge of a box.
    let mut boxed = flat(0.0, 0.0);
    boxed[10 * W + 20] = [1.0; 4];
    for (id, front, back) in [("aBlur", &boxed, &none), ("bBlur", &none, &boxed)] {
        let o = run(front, Some(back), &[(id, &[6.0])]).unwrap();
        assert!(o[10 * W + 23][3] > 0.001 && o[10 * W + 20][3] < 0.5, "{id}");
    }
}

#[test]
fn convolve_kernel_width_height_and_brightness() {
    let mut dot = vec![[0.0, 0.0, 0.0, 1.0]; W * H];
    dot[10 * W + 20] = [1.0; 4];
    let block: Vec<Px> = (0..W * H).map(|i| if (8..12).contains(&(i / W)) && (18..22).contains(&(i % W)) { [1.0; 4] } else { [0.0; 4] }).collect();
    let go = |id: &'static str, v: f64| run(&dot, Some(&block), &[("mode", &[6.0]), ("kernelSize", &[3.0]), ("boost", &[0.0]), (id, &[v])]).unwrap();
    let plain = go("convBright", 100.0);
    assert!(go("kernelWide", 300.0)[10 * W + 23][0] > 0.01 && plain[10 * W + 23][0] == 0.0);
    assert!(go("kernelTall", 300.0)[13 * W + 20][0] > 0.01 && plain[13 * W + 20][0] == 0.0);
    assert!((go("convBright", 200.0)[10 * W + 20][0] - 2.0 * plain[10 * W + 20][0]).abs() < 1e-5);
}
