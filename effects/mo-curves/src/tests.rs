use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 40;
const H: usize = 10;

/// Shift X animated at `speed` px per second, through 0 at 0.5 s; 10 fps.
struct Host {
    speed: f64,
    base: Vec<(&'static str, Vec<f64>)>,
}

impl TimeHost for Host {
    fn frame_at(&mut self, _: f64) -> Option<Vec<Px>> {
        None
    }
    fn params_at(&mut self, t: f64) -> Option<Vec<f64>> {
        let shift = [self.speed * (t - 0.5)];
        let mut set: Vec<(&str, &[f64])> = self.base.iter().map(|(k, v)| (*k, v.as_slice())).collect();
        set.push(("shiftX", &shift));
        Some(with(PARAMS, [W as f64, H as f64], &set))
    }
    fn frame_rate(&self) -> f64 {
        10.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

/// A white column at x = 20.
fn column() -> Vec<Px> {
    (0..W * H).map(|i| if i % W == 20 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] }).collect()
}

fn run(t: f64, speed: f64, set: &[(&'static str, &[f64])]) -> Vec<Px> {
    let mut host = Host { speed, base: set.iter().map(|(k, v)| (*k, v.to_vec())).collect() };
    let flat = host.params_at(t).unwrap();
    let mut px = column();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t, &mut host).unwrap();
    px
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_MoCurves");
    assert_eq!(flat_len(PARAMS), 14);
}

#[test]
fn transforms_invert_each_other() {
    let x = Xf { c: [10.0, 5.0], shift: [3.0, -2.0], scale: 1.7, rot: 0.6 };
    let q = x.invert(x.apply([4.0, 9.0]));
    assert!((q[0] - 4.0).abs() < 1e-9 && (q[1] - 9.0).abs() < 1e-9);
}

#[test]
fn still_curves_leave_the_picture_and_moving_ones_streak_it() {
    assert_eq!(run(0.5, 0.0, &[]), column());
    // 100 px/s at 10 fps, a one-frame shutter centred on the frame: a 10 px streak.
    let o = run(0.5, 100.0, &[]);
    let row: Vec<f32> = (0..W).map(|x| o[5 * W + x][0]).collect();
    assert!(row[20] > 0.05 && row[20] < 0.3, "{row:?}");
    assert!(row[17] > 0.05 && row[23] > 0.05);
    assert!(row[28] < 1e-6 && row[12] < 1e-6);
    // Later the column has moved with the curve; Blur Only keeps it in place.
    let moved = run(0.6, 100.0, &[]);
    assert!(moved[5 * W + 30][0] > 0.05 && moved[5 * W + 20][0] < 1e-6);
    let still = run(0.6, 100.0, &[("mode", &[1.0])]);
    assert!(still[5 * W + 20][0] > 0.05 && still[5 * W + 30][0] < 1e-6);
}

#[test]
fn tile_edges_fill_what_moves_in() {
    // A static shift (shutter 0: the current values only). 20 + 25 = 45 tiles round to 5.
    let mut host = Host { speed: 0.0, base: vec![] };
    let flat = with(PARAMS, [W as f64, H as f64], &[("shiftX", &[25.0]), ("edges", &[1.0]), ("shutter", &[0.0])]);
    let mut px = column();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.5, &mut host).unwrap();
    assert!(px[5 * W + 5][0] > 0.9, "{:?}", &px[5 * W..5 * W + 10]);
}

#[test]
fn bias_brightness_and_separate_edges() {
    let row = |o: &[Px], x: usize| o[5 * W + x][0];
    // Weight leaning to the end of the shutter: the streak is brighter ahead of the column.
    let late = run(0.5, 100.0, &[("bias", &[100.0])]);
    assert!(row(&late, 23) > row(&late, 17) * 2.0, "{} {}", row(&late, 23), row(&late, 17));
    let dim = run(0.5, 100.0, &[("brightness", &[50.0])]);
    assert!((row(&dim, 20) - row(&run(0.5, 100.0, &[]), 20) * 0.5).abs() < 1e-5);
    // Tiled sideways, nothing above and below: shifted down, the bottom stays, the top empties.
    let mut host = Host { speed: 0.0, base: vec![] };
    let flat = with(PARAMS, [W as f64, H as f64], &[("shiftX", &[25.0]), ("shiftY", &[4.0]), ("edges", &[1.0]), ("edgesY", &[1.0]), ("shutter", &[0.0])]);
    let mut px = column();
    let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), 0.5, &mut host).unwrap();
    assert!(px[5 * W + 5][0] > 0.9 && px[W + 5][3] == 0.0, "{:?} {:?}", px[5 * W + 5], px[W + 5]);
}
