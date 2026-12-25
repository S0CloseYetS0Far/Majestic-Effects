use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 40;
const H: usize = 20;

/// Depth: the left half near (white), the right half far (black). The second layer and its
/// depth are given separately.
struct Host {
    other: Vec<Px>,
    other_depth: Vec<Px>,
}

fn depth_map() -> Vec<Px> {
    (0..W * H).map(|i| if i % W < W / 2 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect()
}

impl TimeHost for Host {
    fn frame_at(&mut self, _: f64) -> Option<Vec<Px>> {
        None
    }
    fn layer_at(&mut self, param: &str, _: f64) -> Option<Vec<Px>> {
        match param {
            "depth" => Some(depth_map()),
            "other" => Some(self.other.clone()),
            "otherDepth" => Some(self.other_depth.clone()),
            // A horizontal bar: the kernel.
            "kernel" => Some((0..W * H).map(|i| if i / W == 10 && (15..25).contains(&(i % W)) { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect()),
            _ => None,
        }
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

/// Vertical stripes, one pixel wide.
fn stripes() -> Vec<Px> {
    (0..W * H).map(|i| if i % 2 == 0 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect()
}

fn run(src: &[Px], set: &[(&str, &[f64])], host: &mut Host) -> Result<Vec<Px>, Error> {
    let mut set = set.to_vec();
    set.push(("depth", &[3.0]));
    let flat = with(PARAMS, [W as f64, H as f64], &set);
    let mut px = src.to_vec();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.0, host)?;
    Ok(px)
}

fn host() -> Host {
    Host { other: vec![[0.0, 0.0, 1.0, 1.0]; W * H], other_depth: vec![[0.5, 0.5, 0.5, 1.0]; W * H] }
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_DepthFX");
    assert_eq!(flat_len(PARAMS), 26 + 11 + 12);
}

#[test]
fn without_a_depth_layer_it_says_so() {
    let flat = with(PARAMS, [W as f64, H as f64], &[]);
    let mut px = stripes();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    assert!(matches!(render(&mut frame, &Params::new(PARAMS, &flat), 0.0, &mut host()), Err(Error::Message(_))));
}

#[test]
fn depth_blur_keeps_the_near_half_sharp_and_blurs_the_far_half() {
    let o = run(&stripes(), &[("maxBlur", &[8.0])], &mut host()).unwrap();
    assert_eq!(o[10 * W + 4], [1.0; 4], "near: sharp");
    assert_eq!(o[10 * W + 5], [0.0, 0.0, 0.0, 1.0]);
    let far = o[10 * W + 32][0];
    assert!((far - 0.5).abs() < 0.1, "far: blurred to grey, {far}");
    // Near Is Black flips it.
    let f = run(&stripes(), &[("maxBlur", &[8.0]), ("nearBlack", &[1.0])], &mut host()).unwrap();
    assert!((f[10 * W + 4][0] - 0.5).abs() < 0.1 && f[10 * W + 32] == [1.0; 4], "{:?} {:?}", f[10 * W + 4], f[10 * W + 32]);
}

#[test]
fn defocus_blooms_highlights() {
    let dot: Vec<Px> = (0..W * H).map(|i| if i == 10 * W + 30 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    let plain = run(&dot, &[("maxBlur", &[6.0])], &mut host()).unwrap();
    let bloom = run(&dot, &[("maxBlur", &[6.0]), ("mode", &[1.0]), ("boost", &[1000.0])], &mut host()).unwrap();
    assert!(bloom[10 * W + 32][0] > plain[10 * W + 32][0] * 2.0);
}

#[test]
fn fog_thickens_with_distance() {
    let black = vec![[0.0, 0.0, 0.0, 1.0]; W * H];
    let lin = run(&black, &[("mode", &[2.0]), ("fogColor", &[1.0, 1.0, 1.0, 1.0])], &mut host()).unwrap();
    assert_eq!(lin[10 * W + 4][0], 0.0, "near: clear");
    assert!((lin[10 * W + 32][0] - 1.0).abs() < 1e-5, "far: full fog");
    let ex = run(&black, &[("mode", &[3.0]), ("fogColor", &[1.0, 1.0, 1.0, 1.0]), ("density", &[1.0])], &mut host()).unwrap();
    let want = 1.0 - (-0.8f32).exp();
    assert!((ex[10 * W + 32][0] - want).abs() < 1e-4);
}

#[test]
fn glow_stays_in_the_focus_band_and_composite_puts_the_nearer_in_front() {
    let mut two = vec![[0.0, 0.0, 0.0, 1.0]; W * H];
    two[10 * W + 5] = [1.0; 4];
    two[10 * W + 35] = [1.0; 4];
    let g = run(&two, &[("mode", &[4.0]), ("glowRadius", &[6.0]), ("hiThreshold", &[50.0])], &mut host()).unwrap();
    assert!(g[10 * W + 7][0] > 1e-3 && g[10 * W + 33][0] < 1e-4, "{:?} {:?}", g[10 * W + 7], g[10 * W + 33]);
    // This layer red; the second layer blue at middle depth: red in front on the near half.
    let red = vec![[1.0, 0.0, 0.0, 1.0]; W * H];
    let c = run(&red, &[("mode", &[5.0]), ("other", &[4.0]), ("otherDepth", &[5.0])], &mut host()).unwrap();
    assert_eq!(c[10 * W + 4], [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(c[10 * W + 32], [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn bokeh_shapes_stamp_their_shape() {
    let dot: Vec<Px> = (0..W * H).map(|i| if i == 10 * W + 30 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    // Disc of radius 2σ = 6 at full blur (full resolution): flat inside, nothing outside.
    let disc = run(&dot, &[("maxBlur", &[6.0]), ("bokeh", &[1.0])], &mut host()).unwrap();
    let (a, b) = (disc[10 * W + 30][0], disc[13 * W + 30][0]);
    assert!(a > 0.0 && (a - b).abs() < a * 0.2, "flat disc {a} {b}");
    assert!(disc[10 * W + 37][0] < 1e-6 && disc[3 * W + 30][0] < 1e-6);
    // Kernel Layer: a horizontal bar spreads the dot sideways only.
    let bar = run(&dot, &[("maxBlur", &[8.0]), ("bokeh", &[3.0]), ("kernel", &[6.0])], &mut host()).unwrap();
    assert!(bar[10 * W + 34][0] > 0.01 && bar[14 * W + 30][0] < 1e-4, "{} {}", bar[10 * W + 34][0], bar[14 * W + 30][0]);
    // The polygon is a proper kernel too (energy kept).
    let poly = run(&dot, &[("maxBlur", &[8.0]), ("bokeh", &[2.0]), ("blades", &[5.0])], &mut host()).unwrap();
    let sum: f32 = poly.iter().map(|p| p[0]).sum();
    assert!((sum - 1.0).abs() < 0.05, "{sum}");
}

#[test]
fn large_shaped_blurs_run_on_a_smaller_copy() {
    // A flat picture stays flat (weights add up to 1); a dot spreads about as far as the radius.
    let k = Kernel::shape(None, 0.0);
    let flat = shaped(&Image { width: 64, height: 64, data: vec![[0.5; 4]; 64 * 64] }, 20.0, &k);
    assert!(flat.data.iter().all(|p| (p[0] - 0.5).abs() < 1e-4));
    let mut img = Image::new(64, 64);
    img.data[32 * 64 + 32] = [1.0; 4];
    let o = shaped(&img, 20.0, &k);
    let row: Vec<f32> = (0..64).map(|x| o.data[32 * 64 + x][0]).collect();
    assert!(row[45] > 0.0 && row[60] < 1e-4, "{row:?}");
}

#[test]
fn near_far_size_fog_shape_glow_color_and_alpha_depth() {
    let src = stripes();
    let base: &[(&str, &[f64])] = &[("focus", &[0.0]), ("maxBlur", &[8.0])];
    let go = |extra: &[(&str, &[f64])]| run(&src, &[base, extra].concat(), &mut host()).unwrap();
    let right = 10 * W + 3 * W / 4;
    // The far half stays sharp with Far Size 0.
    assert_eq!(go(&[("farSize", &[0.0])])[right], src[right]);
    assert_ne!(go(&[])[right], src[right]);
    let fog = go(&[("farFog", &[100.0]), ("fogColor", &[1.0, 0.0, 0.0, 1.0])]);
    assert!(fog[right][0] > 0.9 && fog[right][1] < 0.1);
    let disc = go(&[("bokeh", &[1.0])]);
    assert_ne!(go(&[("bokeh", &[1.0]), ("relHeight", &[25.0])])[10 * W + 30], [0.0; 4]);
    assert_ne!(go(&[("bokeh", &[2.0]), ("blades", &[3.0]), ("roundness", &[100.0])]), go(&[("bokeh", &[2.0]), ("blades", &[3.0])]));
    assert!(!disc.is_empty());
    let glow = run(&src, &[("mode", &[4.0]), ("focus", &[0.0]), ("glowColor", &[1.0, 0.0, 0.0, 1.0]), ("glowRadius", &[4.0])], &mut host()).unwrap();
    assert!(glow[10 * W + 5][0] > glow[10 * W + 5][1] + 0.1);
    // Depth from alpha: an opaque map is all near.
    assert_eq!(go(&[("depthFrom", &[1.0])])[right], src[right]);
}

#[test]
fn near_far_glow_and_textured_bokeh() {
    let src: Vec<Px> = (0..W * H).map(|i| if (i % W) % 10 == 5 && i / W == 10 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect();
    let glow: &[(&str, &[f64])] = &[("mode", &[4.0]), ("glowRadius", &[10.0]), ("range", &[100.0]), ("hiThreshold", &[50.0])];
    let go = |extra: &[(&str, &[f64])], host: &mut Host| {
        let mut set = glow.to_vec();
        set.extend_from_slice(extra);
        run(&src, &set, host).unwrap()
    };
    let plain = go(&[], &mut host());
    let red = go(&[("glowNearColor", &[1.0, 0.0, 0.0, 1.0])], &mut host());
    let (near, far) = (10 * W + 7, 10 * W + 27);
    assert!(red[near][1] < plain[near][1] * 0.5 && (red[far][1] - plain[far][1]).abs() < 0.02);
    let wide = go(&[("glowFarWidth", &[300.0])], &mut host());
    assert!(wide[far][0] < plain[far][0]);
    let disc = Kernel::shape(None, 0.0);
    let eye = Kernel::shape(None, 0.0).textured(1.0, 0.0);
    assert!(disc.at(0.8, 0.0) > 0.9 && eye.at(0.8, 0.0) == 0.0);
    let dirty = Kernel::shape(None, 0.0).textured(0.0, 1.0);
    assert!((0..20).any(|i| (dirty.at(i as f32 / 40.0, 0.1) - 1.0).abs() > 0.05));
}
