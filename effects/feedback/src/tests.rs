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

fn run(set: &[(&str, &[f64])]) -> (Vec<Px>, Vec<f64>) {
    let flat = with(PARAMS, [W as f64, H as f64], set);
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
    assert_eq!(flat_len(PARAMS), 9 + 6);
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
