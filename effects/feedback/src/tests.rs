use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 40;
const H: usize = 40;

/// A white square in the middle on transparent, every frame; records the times asked for.
struct Clip {
    asked: Vec<f64>,
}

fn square() -> Vec<Px> {
    let mut v = vec![[0.0f32; 4]; W * H];
    for y in 15..25 {
        for x in 15..25 {
            v[y * W + x] = [1.0; 4];
        }
    }
    v
}

impl TimeHost for Clip {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        self.asked.push(t);
        Some(square())
    }
    fn layer_at(&mut self, _: &str, _: f64) -> Option<Vec<Px>> {
        // A distort lens: a bright disc in the middle.
        Some((0..W * H).map(|i| {
            let (x, y) = ((i % W) as f32 - W as f32 / 2.0, (i / W) as f32 - H as f32 / 2.0);
            if x * x + y * y < (W as f32 / 4.0).powi(2) { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }
        }).collect())
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        None
    }
    fn frame_rate(&self) -> f64 {
        10.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

/// Renders with the echoes behind the frame and shrinking (the settings the sums below are for).
fn run(set: &[(&str, &[f64])]) -> (Vec<Px>, Vec<f64>) {
    let old: [(&str, &[f64]); 3] = [("blend", &[0.0]), ("decay", &[75.0]), ("zoom", &[92.0])];
    let flat = with(PARAMS, [W as f64, H as f64], &[&old[..], set].concat());
    let mut px = square();
    let mut host = Clip { asked: vec![] };
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 2.0, &mut host).unwrap();
    (px, host.asked)
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_Feedback");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 15 + 15 + 2 * 4);
}

#[test]
fn echoes_grow_outward_when_zooming_in() {
    let (o, asked) = run(&[("echoes", &[4.0]), ("zoom", &[130.0]), ("rotation", &[0.0])]);
    assert_eq!(asked.len(), 4);
    assert!((asked[0] - 1.9).abs() < 1e-9 && (asked[3] - 1.6).abs() < 1e-9);
    // Outside the square, where the zoomed echoes reach: some light, under the frame.
    assert!(o[20 * W + 27][3] > 0.1, "{:?}", o[20 * W + 27]);
    assert_eq!(o[20 * W + 20], [1.0; 4], "the frame stays on top");
    assert_eq!(o[2 * W + 2][3], 0.0, "beyond the echoes nothing");
}

#[test]
fn decay_zero_does_nothing_and_add_brightens() {
    let (o, asked) = run(&[("decay", &[0.0])]);
    assert!(asked.is_empty());
    assert_eq!(o, square());
    let (a, _) = run(&[("blend", &[1.0]), ("zoom", &[100.0])]);
    assert!(a[20 * W + 20][0] > 1.5);
}

#[test]
fn bubble_and_distort_layer_warp_the_echoes() {
    let (plain, _) = run(&[]);
    let (bub, _) = run(&[("bubble", &[6.0]), ("bubbleSize", &[10.0])]);
    assert_ne!(plain, bub);
    let (dist, _) = run(&[("distortLayer", &[3.0]), ("distort", &[30.0]), ("distortSmooth", &[2.0])]);
    assert_ne!(plain, dist);
}

#[test]
fn shift_colors_blur_wrap_and_blends() {
    let still: &[(&str, &[f64])] = &[("echoes", &[2.0]), ("zoom", &[100.0]), ("rotation", &[0.0])];
    let go = |extra: &[(&str, &[f64])]| run(&[still, extra].concat()).0;
    let at = |o: &[Px], x: usize, y: usize| o[y * W + x];
    let plain = go(&[]);
    assert_eq!(at(&plain, 30, 20)[3], 0.0);
    // Each echo moved 8 px further right.
    let s = go(&[("shiftX", &[8.0])]);
    assert!((at(&s, 30, 20)[0] - 0.75).abs() < 1e-4 && (at(&s, 38, 20)[0] - 0.5625).abs() < 1e-4, "{:?} {:?}", at(&s, 30, 20), at(&s, 38, 20));
    // Tinted red per echo, with the frame hidden.
    let red = go(&[("shiftX", &[8.0]), ("prevColor", &[1.0, 0.0, 0.0, 1.0]), ("newOpacity", &[0.0])]);
    assert!(at(&red, 30, 20)[0] > 0.5 && at(&red, 30, 20)[1] == 0.0);
    let new_green = go(&[("newColor", &[0.0, 1.0, 0.0, 1.0])]);
    assert_eq!(at(&new_green, 20, 20)[0], 0.0);
    // Reflect brings a far shift back into the frame; No leaves it empty.
    let far = go(&[("shiftX", &[1000.0]), ("newOpacity", &[0.0])]);
    assert!(far.iter().all(|p| p[3] == 0.0));
    let back = go(&[("shiftX", &[1000.0]), ("newOpacity", &[0.0]), ("wrap", &[2.0])]);
    assert!(back.iter().any(|p| p[3] > 0.1));
    for id in ["blur", "diffuse", "colorZoom"] {
        assert_ne!(go(&[(id, &[3.0])]), plain, "{id}");
    }
    let avg = go(&[("blend", &[3.0]), ("shiftX", &[8.0])]);
    assert!((at(&avg, 30, 20)[0] - 0.75 / 2.3125).abs() < 1e-4, "{:?}", at(&avg, 30, 20));
    let max = go(&[("blend", &[4.0])]);
    assert_eq!(at(&max, 20, 20), [1.0; 4]);
    let front = go(&[("blend", &[5.0]), ("shiftX", &[4.0])]);
    assert!(at(&front, 24, 20)[0] < 1.0 + 1e-4);
    let min = go(&[("blend", &[6.0])]);
    assert!((at(&min, 20, 20)[0] - 0.5625).abs() < 1e-4, "{:?}", at(&min, 20, 20));
    // The bubble slides with its shift speed.
    let b = |v: f64| run(&[("bubble", &[6.0]), ("bubbleSize", &[10.0]), ("bubbleShiftX", &[v])]).0;
    assert_ne!(b(0.0), b(7.0));
}

#[test]
fn defaults_average_the_loop_and_batches_keep_the_order() {
    // Six echoes span two batches; In Front keeps the nearest first: the newest echo covers.
    let (front, asked) = run(&[("blend", &[5.0]), ("echoes", &[6.0]), ("zoom", &[100.0]), ("rotation", &[0.0]), ("shiftX", &[2.0]), ("newOpacity", &[0.0]), ("decay", &[100.0])]);
    assert_eq!(asked.len(), 6);
    assert_eq!(front[20 * W + 20], [1.0; 4]);
    assert!(front[20 * W + 36][3] > 0.9, "the last echo, 12 px on: {:?}", front[20 * W + 36]);
    // A wide blur runs on a smaller copy and still spreads the square.
    let (soft, _) = run(&[("echoes", &[1.0]), ("zoom", &[100.0]), ("rotation", &[0.0]), ("blur", &[8.0]), ("newOpacity", &[0.0])]);
    assert!(soft[20 * W + 30][3] > 0.05 && soft[20 * W + 30][3] < soft[20 * W + 20][3]);
}

#[test]
fn rotate_distort_turns_the_push() {
    let go = |a: f64| run(&[("distortLayer", &[3.0]), ("distort", &[30.0]), ("distortSmooth", &[2.0]), ("distortRotate", &[a])]).0;
    assert_ne!(go(0.0), go(90.0));
}
