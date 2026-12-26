use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};
use majestic_core::testing::{check_golden, summary};

const W: usize = 64;
const H: usize = 40;
/// Pixels the test picture moves per source frame.
const VX: f32 = 3.0;

/// A smooth, trackable texture, moved `shift` pixels to the right.
fn picture(shift: f32) -> Image {
    let mut img = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 + 0.5 - shift, y as f32 + 0.5);
            let s = 0.5
                + 0.18 * (0.21 * u + 0.13 * v).sin()
                + 0.14 * (0.37 * u - 0.29 * v).sin()
                + 0.10 * (0.11 * u + 0.43 * v + 1.0).cos();
            img.data[y * W + x] = [s, s * 0.8, 1.0 - s, 1.0];
        }
    }
    img
}

/// A source of 60 frames at 30 fps (2 s), frame `k` moved `k · VX` pixels; the speed for
/// `params_at` comes from `speed(t)`.
struct Host {
    speed: fn(f64) -> f64,
    set: Vec<(&'static str, Vec<f64>)>,
    frames: bool,
    /// An adjustment layer: no frames of its own; the frames come from the Source Layer.
    adjustment: bool,
    asked: Vec<f64>,
}

impl Host {
    fn new(speed: fn(f64) -> f64) -> Host {
        Host {
            speed,
            set: vec![],
            frames: true,
            adjustment: false,
            asked: vec![],
        }
    }

    fn flat(&self, t: f64) -> Vec<f64> {
        let speed = [(self.speed)(t)];
        let mut set: Vec<(&str, &[f64])> =
            self.set.iter().map(|(k, v)| (*k, v.as_slice())).collect();
        set.push(("speed", &speed));
        with(PARAMS, [W as f64, H as f64], &set)
    }
}

impl Host {
    fn source(&mut self, t: f64) -> Option<Vec<Px>> {
        self.asked.push(t);
        let k = (t * 30.0).round();
        (self.frames && (0.0..60.0).contains(&k)).then(|| picture(k as f32 * VX).data)
    }
}

impl TimeHost for Host {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        if self.adjustment {
            return None;
        }
        self.source(t)
    }
    fn layer_at(&mut self, param: &str, t: f64) -> Option<Vec<Px>> {
        // EffectCraft answers only when the parameter names a layer.
        let chosen = Params::new(PARAMS, &self.flat(t)).layer(param).is_some();
        if !(self.adjustment && chosen && param == "source") {
            return None;
        }
        self.source(t)
    }
    fn params_at(&mut self, t: f64) -> Option<Vec<f64>> {
        Some(self.flat(t))
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 2.0))
    }
}

fn try_run(
    host: &mut Host,
    time: f64,
    set: &[(&'static str, &[f64])],
) -> (Image, Result<(), Error>) {
    host.set = set.iter().map(|(k, v)| (*k, v.to_vec())).collect();
    let flat = host.flat(time);
    let mut out = picture(-100.0);
    let mut frame = Frame {
        width: W,
        height: H,
        pixels: &mut out.data,
        scale: 1.0,
    };
    let r = render(&mut frame, &Params::new(PARAMS, &flat), time, host);
    (out, r)
}

fn run_with(host: &mut Host, time: f64, set: &[(&'static str, &[f64])]) -> Image {
    let (out, r) = try_run(host, time, set);
    r.unwrap();
    out
}

fn run(speed: fn(f64) -> f64, time: f64, set: &[(&'static str, &[f64])]) -> Image {
    run_with(&mut Host::new(speed), time, set)
}

fn pos(speed: fn(f64) -> f64, time: f64, set: &[(&'static str, &[f64])]) -> Position {
    let mut host = Host::new(speed);
    host.set = set.iter().map(|(k, v)| (*k, v.to_vec())).collect();
    let flat = host.flat(time);
    position(&Params::new(PARAMS, &flat), time, &mut host)
}

/// Mean absolute difference over the inside of the frame (away from edges that came into view).
fn error(a: &Image, b: &Image) -> f32 {
    let mut sum = 0.0;
    let mut n = 0;
    for y in 4..H - 4 {
        for x in 8..W - 8 {
            for c in 0..3 {
                sum += (a.data[y * W + x][c] - b.data[y * W + x][c]).abs();
                n += 1;
            }
        }
    }
    sum / n as f32
}

fn half(_: f64) -> f64 {
    50.0
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_FlowRetime");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(flat_len(PARAMS), 17);
    assert_eq!(v["api"], 2, "a layer parameter needs plug-in API 2");
    assert_eq!(v["params"][10]["type"], "layer");
}

#[test]
fn full_speed_shows_the_source_frame_itself() {
    let got = run(|_| 100.0, 10.0 / 30.0, &[]);
    assert_eq!(got, picture(10.0 * VX));
}

#[test]
fn half_speed_on_a_whole_frame_shows_that_frame() {
    let p = pos(half, 10.0 / 30.0, &[]);
    assert_eq!((p.k, p.w), (5, 0.0));
    assert_eq!(run(half, 10.0 / 30.0, &[]), picture(5.0 * VX));
}

#[test]
fn flow_in_betweens_are_closer_to_the_truth_than_blending() {
    let t = 11.0 / 30.0; // half speed: source frame 5.5
    let p = pos(half, t, &[]);
    assert_eq!(p.k, 5);
    assert!((p.w - 0.5).abs() < 1e-9, "{p:?}");
    let truth = picture(5.5 * VX);
    let flow = run(half, t, &[]);
    let blend = run(half, t, &[("method", &[1.0])]);
    let (ef, eb) = (error(&flow, &truth), error(&blend, &truth));
    assert!(ef < 0.02, "flow error {ef}");
    assert!(ef < eb * 0.5, "flow {ef} vs blend {eb}");
    // A third of the way too.
    let t = 31.0 / 90.0; // u = 5.1666
    let p = pos(half, t, &[]);
    assert!((p.w - 1.0 / 6.0).abs() < 1e-6, "{p:?}");
    let truth = picture((5.0 + 1.0 / 6.0) as f32 * VX);
    assert!(error(&run(half, t, &[]), &truth) < 0.02);
}

#[test]
fn nearest_frame_picks_the_closer_frame() {
    let t = 11.2 / 30.0; // u = 5.6
    assert_eq!(run(half, t, &[("method", &[0.0])]), picture(6.0 * VX));
}

#[test]
fn source_frame_mode_reads_the_frame_number() {
    let p = pos(half, 0.9, &[("mode", &[1.0]), ("frame", &[7.25])]);
    assert_eq!(p.k, 7);
    assert!((p.w - 0.25).abs() < 1e-9);
    assert_eq!(p.per_frame, 0.0);
    // At a whole frame number, that frame.
    let got = run(half, 0.9, &[("mode", &[1.0]), ("frame", &[12.0])]);
    assert_eq!(got, picture(12.0 * VX));
}

#[test]
fn an_animated_speed_is_integrated() {
    // speed(t) = 200·t %: ∫₀¹ 2τ dτ = 1 s of source = frame 30 (the trapezoid rule is exact).
    let p = pos(|t| 200.0 * t, 1.0, &[]);
    assert_eq!((p.k, p.w), (30, 0.0));
    // The playback speed now is 2×: two source frames per output frame.
    assert!((p.per_frame - 2.0).abs() < 1e-9);
}

#[test]
fn the_source_range_bounds_the_position() {
    assert_eq!(pos(|_| 100.0, 5.0, &[]).k, 59);
    assert_eq!(pos(|_| -100.0, 0.5, &[]).k, 0);
    let p = pos(|_| 100.0, 1.0, &[("inputRate", &[15.0])]);
    assert_eq!(p.k, 15);
    assert!((p.time_of(p.k) - 1.0).abs() < 1e-12);
}

#[test]
fn without_source_frames_the_frame_is_left_alone() {
    let mut host = Host::new(half);
    host.frames = false;
    let (out, r) = try_run(&mut host, 0.4, &[]);
    assert_eq!(out, picture(-100.0));
    // No frame even at the current time: an adjustment layer, so the effect says what to do.
    assert_eq!(r, Err(Error::Message(NEEDS_SOURCE)));
}

#[test]
fn past_the_end_of_the_source_the_frame_is_left_alone() {
    // 50 % from the start: layer time 1.9 s plays source 0.95 s, inside; Source Frame 100 is
    // clamped to the last frame. Asking past the source is the host's job (it answers None).
    let mut host = Host::new(half);
    let out = run_with(&mut host, 1.9, &[("mode", &[1.0]), ("frame", &[59.0])]);
    assert!(error(&out, &picture(59.0 * VX)) < 1e-6);
}

#[test]
fn on_an_adjustment_layer_the_source_layer_is_retimed() {
    // The same retime read from a chosen layer gives the same picture as on the layer itself.
    let own = run(half, 0.55, &[]);
    let mut host = Host::new(half);
    host.adjustment = true;
    let (out, r) = try_run(&mut host, 0.55, &[]);
    assert_eq!(
        r,
        Err(Error::Message(NEEDS_SOURCE)),
        "no Source Layer chosen"
    );
    assert_eq!(out, picture(-100.0));
    let picked = run_with(&mut host, 0.55, &[("source", &[7.0])]);
    assert_eq!(picked, own);
}

#[test]
fn bad_values_do_not_break_it() {
    for v in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300] {
        for id in [
            "speed",
            "frame",
            "inputRate",
            "shutter",
            "samples",
            "smoothness",
            "limit",
        ] {
            let got = run(half, 0.37, &[(id, &[v])]);
            assert!(
                got.data.iter().flatten().all(|c| c.is_finite()),
                "{id} = {v}"
            );
        }
    }
}

#[test]
fn motion_blur_smears_along_the_motion() {
    // Double speed on a whole source frame (20), so only the blur changes it: 6 px streaks.
    let t = 10.0 / 30.0;
    let sharp = run(|_| 200.0, t, &[]);
    assert_eq!(sharp, picture(20.0 * VX));
    let blurred = run(|_| 200.0, t, &[("shutter", &[360.0])]);
    assert_ne!(sharp, blurred);
    // Smoothed along x: less change between horizontal neighbours.
    let roughness = |img: &Image| {
        let mut s = 0.0;
        for y in 4..H - 4 {
            for x in 8..W - 9 {
                s += (img.data[y * W + x + 1][0] - img.data[y * W + x][0]).abs();
            }
        }
        s
    };
    assert!(roughness(&blurred) < roughness(&sharp) * 0.9);
}

#[test]
fn speed_steps_ask_for_one_frame_each() {
    let mut host = Host::new(half);
    run_with(&mut host, 11.0 / 30.0, &[]);
    // Two source frames for the in-between, nothing else.
    assert_eq!(host.asked.len(), 2);
}

/// Golden images (see `majestic_core::testing`): re-pin with `MAJESTIC_GOLDEN_PRINT=1`.
#[test]
fn golden_images() {
    let got = vec![
        (
            "flow_half_speed",
            summary(&run(half, 11.0 / 30.0, &[]), 1.0),
        ),
        (
            "blend_quarter",
            summary(&run(|_| 25.0, 0.3, &[("method", &[1.0])]), 1.0),
        ),
        (
            "flow_blur",
            summary(&run(half, 11.0 / 30.0, &[("shutter", &[180.0])]), 1.0),
        ),
    ];
    let problems = check_golden(&got, GOLDEN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "flow_half_speed",
        "90736fff856b7aff5d4aa2ff5544aaff8d7172ffb89347ff92756dff4e3fb1ff4335bcff64509bff745d8bff786087ffa1805effd3a92cffc19b3eff725b8dff3f32c0ff5645a9ff6b5694ff665299ff786087ffa68559ffab8954ff70598fff4738b8ff6e5891ffad8b52ffb69249ff9b7c64ff95776aff90746fff5f4ca0ff251edaff4235bdff93766cffb89347ffa5845aff997a66ffa1815eff896d76ff5544aaff5343acff91746effb89447ff90736fff5544aaff4f40b0ff63509cff634f9cff65519affa4835bffdbaf24ffbd9742ff705a8fff5040afff5f4ca0ff614d9eff5745a8ff755e8affac8a53ffac8953ff6c5693ff4739b8ff715a8eff8e7171ff82687dff82687dffa1815eff9f7f60ff5b49a4ff231cdcff4235bdff8a6e75ffa68559ff9c7d63ffa3835cffb08c4fff8b6f74ff5040afff5544aaff7d6482ff9b7c64ff846a7bff755e8aff83697cff7c6383ff5745a8ff5b49a4ffa3835cffdbaf24ffbc9743ff7b6284ff634f9cff685397ff5745a8ff4a3bb5ff7d6482ffc49d3bffc09a3fff856a7aff6b5594ff80667fff866b79ff765e89ff846a7bffaf8c50ffa88657ff5c4aa3ff261fd9ff4436bbff7f6580ff91746eff997a66ffc19a3effc9a136ff866b79ff3d31c2ff4335bcff7a6185ff8e7171ff7b6384ff7d6482ff8f7370ff7a6185ff4a3bb5ff5443abffa1815effd5ab2aff9e7e61ff7f6680ff7d6482ff6a5595ff3a2ec5ff3127ceff775f88ffbe9841ffb79348ff866b79ff786087ff886c77ff7d6482ff6a5595ff876c78ffba9445ffa68559ff675398ff483ab7ff634f9cff796186ff786087ff92746dffc9a136ffd2a82dff8a6f75ff4538baff4e3eb1ff786087ff7f6680ff745c8bff866b79ff",
    ),
    (
        "blend_quarter",
        "5443abff6b5694ffa5845affad8a52ff725b8dff4436bbff5141aeff6e5891ff745c8bff866b79ffba9545ffd3a92cff9f7f60ff5847a7ff5141aeff7a6285ff695496ff6a5595ff8d7172ffae8c51ff93766cff5846a7ff5342acff8d7072ffb69249ffaa8855ff967869ff967869ff7e6581ff4336bcff2a22d5ff5f4ca0ffa98756ffb18e4eff9d7e62ff9d7e62ff9a7b65ff715a8eff4e3eb1ff6d5792ffa98756ffab8954ff735c8cff4f3fb0ff5947a6ff64509bff604d9fff7c6383ffc19b3effd5aa2aff9b7c64ff5d4aa2ff5544aaff624e9dff5a48a5ff604d9fff8f7270ffb38f4cff91746eff5544aaff5544aaff8b6f74ffaa8855ffa1815eff90736fffa68559ff846a7bff3d31c2ff2a22d5ff634f9cff9b7c64ffa1815eff9d7e62ffab8954ffa4835bff6f5990ff4b3cb4ff70598fffaa8855ffa88657ff7a6285ff7b6284ff84697bff6b5694ff5242adff796086ffc29b3dffd3a92cff9e7e61ff6c5793ff665299ff624f9dff4d3eb2ff5746a8ff91746effb4904bffa68559ff745d8bff735c8cff866b79ff7e6581ff786087ff987a67ffb28f4dff896d76ff3e32c1ff2e25d1ff604d9fff8a6e75ff90736fff9d7d62ffb89347ffb08d4fff624e9dff392ec6ff5b49a4ff876c78ff866b79ff796186ff876c78ff8a6e75ff634f9cff4839b7ff745d8bffbf9840ffcea431ffa0805fff7e6581ff786087ff5544aaff2f26d0ff4b3cb4ff9b7c64ffc19b3effa1815eff7c6383ff80667fff866b79ff735c8cff725c8dffa0805fffbc9643ff8c7073ff4336bcff5241adff6f5990ff796086ff7f6680ffab8954ffd4aa2bffb69249ff675398ff4336bcff614e9eff7f6580ff796186ff796186ff92756dff8f7270ff5c4aa3ff",
    ),
    (
        "flow_blur",
        "90736fff856a7aff5d4aa2ff5645a9ff8d7172ffb79348ff92756dff4f3fb0ff4336bcff64509bff745c8bff786087ffa1805effd3a92cffc19a3eff725b8dff3f32c0ff5645a9ff6b5694ff675298ff786087ffa68559ffab8954ff70598fff4739b8ff6e5891ffad8a52ffb69249ff9b7c64ff95776aff90736fff604c9fff251edaff4335bcff93756cffb89347ffa5845aff997b66ffa1805eff886d77ff5645a9ff5443abff91746effb89347ff90736fff5645a9ff5040afff634f9cff634f9cff665199ffa4835bffdbaf24ffbd9742ff715a8eff5040afff5e4ca1ff614d9eff5745a8ff755e8affac8a53ffab8954ff6c5693ff483ab7ff715a8eff8d7172ff82687dff83687cffa1815eff9f7f60ff5b49a4ff241ddbff4235bdff896e76ffa68459ff9c7d63ffa4835bffaf8c50ff8b6f74ff5141aeff5544aaff7d6482ff9a7b65ff846a7bff755e8aff83697cff7c6383ff5746a8ff5c49a3ffa3835cffdaae25ffbc9743ff7b6284ff64509bff685397ff5745a8ff4a3bb5ff7d6482ffc49d3bffc09a3fff856a7aff6b5694ff7f6680ff866b79ff765e89ff846a7bffae8c51ffa78658ff5d4aa2ff271fd8ff4437bbff7e6581ff91746eff997a66ffc09a3fffc9a036ff866b79ff3e31c1ff4336bcff7a6185ff8d7172ff7c6383ff7d6482ff8f7270ff796186ff4b3cb4ff5544aaffa1815effd5aa2aff9e7e61ff7f6680ff7d6482ff6a5595ff3a2ec5ff3228cdff775f88ffbd9842ffb79248ff866b79ff786087ff876c78ff7d6482ff6b5594ff876c78ffb99446ffa5845aff685397ff493ab6ff634f9cff796186ff786087ff92756dffc9a136ffd1a72eff8a6f75ff4638b9ff4e3eb1ff786087ff7f6680ff745d8bff866b79ff",
    ),
];

#[test]
fn the_same_source_position_gives_the_same_picture() {
    // Full speed at frame 5.5 and half speed at frame 11 both read source frame 5.5.
    let a = run(|_| 100.0, 5.5 / 30.0, &[]);
    let b = run(half, 11.0 / 30.0, &[]);
    assert_eq!(a, b);
}

/// A host that only answers `params_at` (the speed), counting the calls.
struct SpeedHost {
    speed: fn(f64) -> f64,
    calls: usize,
}

impl TimeHost for SpeedHost {
    fn frame_at(&mut self, _t: f64) -> Option<Vec<Px>> {
        None
    }
    fn params_at(&mut self, t: f64) -> Option<Vec<f64>> {
        self.calls += 1;
        let v = [(self.speed)(t)];
        Some(with(PARAMS, [W as f64, H as f64], &[("speed", &v)]))
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 1000.0))
    }
}

/// The frame-by-frame trapezoid sum the block integral must equal.
fn played_every_frame(speed: fn(f64) -> f64, a: f64, b: f64, fps: f64) -> f64 {
    let steps = ((b - a).abs() * fps).ceil() as usize;
    let h = (b - a) / steps as f64;
    (0..steps)
        .map(|i| 0.5 * (speed(a + i as f64 * h) + speed(a + (i + 1) as f64 * h)) / 100.0 * h)
        .sum()
}

#[test]
fn a_constant_speed_needs_one_read_per_block_not_per_frame() {
    // One minute in at 30 fps: 1800 frames, so 1800 reads before; now one per block.
    let mut host = SpeedHost { speed: |_| 50.0, calls: 0 };
    let got = played(&mut host, 0.0, 60.0, 30.0, 0.5);
    assert!((got - 30.0).abs() < 1e-9, "{got}");
    assert!(host.calls <= 1800 / BLOCK + 2, "{} reads", host.calls);
}

#[test]
fn ramps_eases_and_holds_still_integrate_frame_by_frame() {
    let cases: [fn(f64) -> f64; 4] = [
        // A linear ramp.
        |t| 20.0 + 30.0 * t,
        // An eased ramp from 100 % to 20 % between 1 s and 2 s.
        |t| {
            let u = ((t - 1.0) / 1.0).clamp(0.0, 1.0);
            100.0 - 80.0 * u * u * (3.0 - 2.0 * u)
        },
        // A hold that starts in the middle of a block: 100 %, then a freeze from 0.37 s.
        |t| if t < 0.37 { 100.0 } else { 0.0 },
        // The Speed Ramp preset: 100 → 20 → 20 → 100 %.
        |t| {
            if t < 0.5 {
                100.0 - 160.0 * t
            } else if t < 1.5 {
                20.0
            } else if t < 2.0 {
                20.0 + 160.0 * (t - 1.5)
            } else {
                100.0
            }
        },
    ];
    for (n, f) in cases.into_iter().enumerate() {
        for b in [0.5, 1.0, 1.7, 2.9, 7.3] {
            let mut host = SpeedHost { speed: f, calls: 0 };
            let got = played(&mut host, 0.0, b, 30.0, f(b) / 100.0);
            let want = played_every_frame(f, 0.0, b, 30.0);
            assert!((got - want).abs() < 1e-9, "case {n} at {b}: {got} vs {want}");
        }
    }
}

#[test]
fn start_frame_duration_and_fit_modes() {
    let at = |t: f64, set: &[(&'static str, &[f64])]| pos(half, t, set);
    let p = at(1.0, &[("startFrame", &[10.0])]);
    assert_eq!((p.k, p.w), (25, 0.0));
    // 200 % of the length: half speed.
    let p = at(1.0, &[("mode", &[2.0]), ("duration", &[200.0]), ("startFrame", &[5.0])]);
    assert_eq!((p.k, p.w), (20, 0.0));
    // 60 source frames fitted into 119 output frames: the last output frame is the last one.
    let set: &[(&'static str, &[f64])] = &[("mode", &[3.0]), ("length", &[119.0])];
    assert_eq!(at(118.0 / 30.0, set).k, 59);
    assert_eq!(at(59.0 / 30.0, set).w, 0.5);
}

#[test]
fn emphasize_edges_still_builds_the_in_between() {
    let (mut a, mut b) = (Image::new(64, 48), Image::new(64, 48));
    for y in 0..48 {
        for x in 0..64 {
            let v = |sx: usize| 0.5 + 0.4 * ((x + sx) as f32 * 0.3).sin() * (y as f32 * 0.25).cos();
            a.data[y * 64 + x] = [v(0); 4];
            b.data[y * 64 + x] = [v(2); 4];
        }
    }
    let s = Settings::from_params(0, 3.0, 50.0, 1.0);
    let plain = flow_between(&a, &b, 0.5, &s, 0.0).0;
    let sharp = flow_between(&a, &b, 0.5, &s, 1.0).0;
    assert_ne!(plain, sharp);
    assert!(sharp.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn motion_vector_view_draws_lines_along_the_motion() {
    let out = run(half, 0.5, &[("view", &[1.0]), ("detail", &[0.0])]);
    let green = |p: &Px| p[1] == 1.0 && p[0] == 0.2;
    assert!(out.data.iter().filter(|p| green(p)).count() > 10);
}

/// One shot until frame 10, another from there on.
struct CutHost;

impl CutHost {
    fn frame(k: f64) -> Vec<Px> {
        if k < 10.0 {
            return picture(k as f32 * VX).data;
        }
        (0..W * H).map(|i| if (i / W) / 5 % 2 == 0 { [0.9, 0.2, 0.1, 1.0] } else { [0.1, 0.3, 0.8, 1.0] }).collect()
    }
}

impl TimeHost for CutHost {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        Some(Self::frame((t * 30.0).round()))
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        Some(with(PARAMS, [W as f64, H as f64], &[("speed", &[25.0])]))
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 1.0))
    }
}

#[test]
fn at_a_scene_cut_the_nearer_frame_is_shown_whole() {
    // At 25 % speed output frames 37 and 39 are 9.25 and 9.75 frames into the source.
    for (out, source) in [(37.0, 9.0), (39.0, 10.0)] {
        for shutter in [0.0, 360.0] {
            let flat = with(PARAMS, [W as f64, H as f64], &[("speed", &[25.0]), ("shutter", &[shutter])]);
            let mut px = picture(0.0).data;
            let mut frame = Frame { width: W, height: H, pixels: &mut px, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), out / 30.0, &mut CutHost).unwrap();
            let want = CutHost::frame(source);
            if shutter == 0.0 || source == 10.0 {
                assert!(px.iter().zip(&want).all(|(a, b)| (0..4).all(|c| (a[c] - b[c]).abs() < 1e-3)), "output frame {out}");
            } else {
                // Its own motion blur, and no colour of the next shot.
                assert!(px.iter().zip(&want).all(|(a, b)| (a[0] - b[0]).abs() < 0.25));
            }
        }
    }
}
