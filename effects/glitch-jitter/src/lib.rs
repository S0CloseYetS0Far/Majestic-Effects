//! # M_GlitchJitter
//!
//! Twitches: at random moments the picture jolts for a few frames (it slides with its colour
//! channels split and motion-blurred, punches in or out from a random point, blurs, flashes,
//! changes colour, or jumps to another frame) and settles back. Each kind of jolt is an
//! *operator* with its own on/off, Amount, Speed and seed under one master Amount and Speed, so
//! a single keyframe track fades the whole effect in and out.
//!
//! It runs in the native helper (the Time operator reads frames several frames away, which a
//! WebAssembly plug-in can't).
//!
//! ## How it works
//!
//! 1. **When.** A twitch is a random value at a random moment. Time is cut into cells of
//!    `1 / speed` seconds (`speed` = master *Speed* × the operator's *Speed %*). Each cell holds
//!    one twitch with probability *Chance* (100 % by default: it never stops twitching), at a
//!    random moment `t₀` in the first half of the cell (so the gaps stay even), with a random
//!    strength `r` (a sign, and a size in `[0.5, 1]`; Slide always full size, so its *Amount*
//!    alone sets how strong it is: 100 % the full Distance, 50 % half, 0 % none). The
//!    draws are hashes of `(cell, operator, seeds)`: the same time always gives the same
//!    twitches, and frames can be rendered in any order. *Operators Together* uses one timing
//!    for every operator (they twitch at once, each with its own value).
//!
//!    **Twitch Every Frame** (on by default): every frame is its own cell instead, with its own
//!    random value (no easing), so the picture jolts on every single frame: the slide always
//!    (20–100 % of Distance), the scale up to its full punch, and blur, colour and light mostly
//!    small with an occasional big one (`u³`), so the picture stays readable;
//!    *Chance* still skips some, *Speed* no longer matters. With Motion Blur the picture streaks
//!    back `Shutter / 360 × ¼` of the way towards the previous frame's position (an eighth of
//!    the jump at 180°): a short trail, not a smear across the whole jump.
//! 2. **Shape.** A twitch lasts *Twitch Length* frames (*Auto*, the default: 1.5 cells, so
//!    the next twitch always comes before this one has settled and it never rests): `x = (t − t₀)/length` in `[0, 1)`, with
//!    a fast attack and a slower release, `e = smoothstep(x/0.25)` for `x < 0.25` and
//!    `1 − smoothstep((x − 0.25)/0.75)` after: it snaps in and eases out instead of holding a
//!    step. Its strength is `k = Amount · Amount_op · e · r`.
//! 3. **Motion blur.** Slide and Scale move fast within a twitch, so with *Motion Blur* their
//!    transform is evaluated across the shutter (`Shutter Angle / 360` of a frame, centred on
//!    the frame). A slide left/right or up/down becomes one box streak from its nearest to its
//!    farthest offset, computed from running sums along the rows (or columns), so a 300 px
//!    streak costs what a 3 px one does. Scale (and a slide at an angle) averages up to 8
//!    resampled pictures, one per 3 px of movement.
//! 4. **Operators**, in this order:
//!    * **Time:** while the twitch is up (`e > 0.3`) the frame `±round(|r| · Max Frames)` frames
//!      away replaces this one (at least one frame; *Direction* picks back, forward or either).
//!    * **Scale** and **Slide** in one resampling: the output point `q` reads the source at
//!      `a + (q − a)/s − o`, with `s = 1 + k_scale · Scale %` about the anchor `a` (the frame's
//!      centre, or a random point per twitch with *Random Anchor*) and `o = k_slide · Distance`
//!      along the slide direction. *Axes* picks it per twitch: left/right or up/down at random
//!      (the default), only one of them, or *Direction* turned by up to ±*Random Direction*;
//!      *Tendency* makes one way more likely (+100 %: always right, down or along Direction). With *RGB Split*
//!      `σ` the red channel slides `(1 + σ)·o`, green `o` and blue `(1 − σ)·o`; alpha is the
//!      largest of the three.
//!    * **Blur:** a Gaussian blur of `|k|·Size` (*Aspect* stretches it: −100 % only across,
//!      +100 % only up and down), at half resolution past σ 1.5 px and a quarter past 6 px. *Normal* shows the blurred picture; *Add*, *Screen* and
//!      *Lighten* lay the blurred light above *Threshold* over the picture (a glow twitch).
//!    * **Slices** (off by default): the picture is cut into horizontal strips *Height* px tall;
//!      each twitch knocks *Share %* of them sideways by up to ±*Shift* px (wrapping around),
//!      red and blue a little further apart (*RGB Split %*), like a broken digital feed.
//!    * **Color:** the colour turned around the grey axis by `k·Hue Shift` degrees (Rodrigues'
//!      rotation about `(1, 1, 1)/√3`: greys stay grey, brightness is kept), and moved towards
//!      *Colorize Color* at its own brightness by `|k|·Colorize %`.
//!    * **Light:** the colour times `2^(k·Exposure)` (Brighten uses `|k|`, Darken `−|k|`).
//!
//! Distances are layer pixels, scaled with the preview resolution.
//!
//! A frame where nothing twitches is returned untouched (no copy), and Blur, Color and Light
//! work on the frame in place.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider,
};
use majestic_core::sample::Edge;
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par, pyramid};

/// An operator's Amount %, Speed % and Seed.
macro_rules! op_controls {
    ($a:literal, $s:literal, $d:literal, $name:literal) => {
        [
            slider($a, concat!($name, ": Amount %"), 100.0, 0.0, 100.0, 0.0, 100.0, 0),
            slider($s, concat!($name, ": Speed %"), 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
            slider($d, concat!($name, ": Seed"), 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
        ]
    };
}

const fn cat<const A: usize, const B: usize, const C: usize>(a: [ParamDef; A], b: [ParamDef; B]) -> [ParamDef; C] {
    assert!(A + B == C, "cat: C must be A + B");
    let mut out = [checkbox("x", "x", false); C];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    let mut j = 0;
    while j < B {
        out[A + j] = b[j];
        j += 1;
    }
    out
}

const MASTER: [ParamDef; 8] = [
    slider("amount", "Amount", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Twitches per second (before each operator's Speed %).
    slider("rate", "Speed", 4.0, 0.0, 120.0, 0.0, 20.0, 1),
    slider("chance", "Chance %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // 0 = Auto: each twitch lasts until the next one comes (back to back, never still).
    slider("length", "Twitch Length (frames, 0 = Auto)", 0.0, 0.0, 60.0, 0.0, 12.0, 1),
    checkbox("together", "Operators Together", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    checkbox("motionBlur", "Motion Blur", true),
    slider("shutter", "Shutter Angle", 180.0, 0.0, 720.0, 0.0, 360.0, 0),
];

const BLUR: [ParamDef; 8] = cat::<4, 4, 8>(
    [
        checkbox("blur", "Blur", true),
        slider("blurAmount", "Blur: Amount %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
        slider("blurSpeed", "Blur: Speed %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
        slider("blurSeed", "Blur: Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    ],
    [
        slider("blurSize", "Blur: Size", 12.0, 0.0, 500.0, 0.0, 100.0, 1),
        slider("blurAspect", "Blur: Aspect", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
        popup("blurMode", "Blur: Transfer Mode", &["Normal", "Add", "Screen", "Lighten"], 0),
        slider("blurThreshold", "Blur: Threshold", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    ],
);

const COLOR: [ParamDef; 7] = cat::<4, 3, 7>(
    cat::<1, 3, 4>([checkbox("color", "Color", true)], op_controls!("colorAmount", "colorSpeed", "colorSeed", "Color")),
    [
        slider("hue", "Color: Hue Shift", 90.0, 0.0, 180.0, 0.0, 180.0, 0),
        color("tint", "Color: Colorize Color", [1.0, 0.15, 0.35, 1.0]),
        slider("colorize", "Color: Colorize %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    ],
);

const LIGHT: [ParamDef; 6] = cat::<4, 2, 6>(
    cat::<1, 3, 4>([checkbox("light", "Light", true)], op_controls!("lightAmount", "lightSpeed", "lightSeed", "Light")),
    [
        slider("exposure", "Light: Exposure", 1.5, 0.0, 8.0, 0.0, 4.0, 2),
        popup("lightMode", "Light: Mode", &["Brighten and Darken", "Brighten", "Darken"], 0),
    ],
);

const SCALE: [ParamDef; 6] = cat::<4, 2, 6>(
    // `scaleAmount` is the size of the punch (its id from before the operators had their own
    // Amount, so saved projects keep their value); the operator's Amount is `scaleStr`.
    cat::<1, 3, 4>([checkbox("scale", "Scale", true)], op_controls!("scaleStr", "scaleSpeed", "scaleSeed", "Scale")),
    [
        slider("scaleAmount", "Scale: Scale %", 15.0, 0.0, 500.0, 0.0, 100.0, 1),
        checkbox("randomAnchor", "Scale: Random Anchor", true),
    ],
);

const SLIDE: [ParamDef; 10] = cat::<4, 6, 10>(
    cat::<1, 3, 4>([checkbox("slide", "Slide", true)], op_controls!("slideAmount", "slideSpeed", "slideSeed", "Slide")),
    [
        popup(
            "slideAxes",
            "Slide: Axes",
            &["Left/Right and Up/Down", "Left/Right", "Up/Down", "Direction (angle)"],
            0,
        ),
        slider("distance", "Slide: Distance", 150.0, 0.0, 4000.0, 0.0, 600.0, 1),
        angle("direction", "Slide: Direction", 90.0),
        slider("tendency", "Slide: Tendency", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
        slider("spread", "Slide: Random Direction", 0.0, 0.0, 180.0, 0.0, 180.0, 0),
        slider("split", "Slide: RGB Split %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    ],
);

const TIME: [ParamDef; 6] = cat::<4, 2, 6>(
    cat::<1, 3, 4>([checkbox("time", "Time", false)], op_controls!("timeAmount", "timeSpeed", "timeSeed", "Time")),
    [
        // `timeFrames` keeps its options (and their order) from before: either, back, forward.
        popup("timeFrames", "Time: Direction", &["Back or Forward", "Back", "Forward"], 0),
        slider("timeMax", "Time: Max Frames", 5.0, 1.0, 120.0, 1.0, 30.0, 0),
    ],
);

const SLICES: [ParamDef; 8] = cat::<4, 4, 8>(
    cat::<1, 3, 4>([checkbox("slices", "Slices", false)], op_controls!("sliceAmount", "sliceSpeed", "sliceSeed", "Slices")),
    [
        slider("sliceHeight", "Slices: Height", 24.0, 1.0, 2000.0, 2.0, 200.0, 0),
        slider("sliceShift", "Slices: Shift", 120.0, 0.0, 4000.0, 0.0, 600.0, 1),
        slider("sliceShare", "Slices: Share %", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
        slider("sliceSplit", "Slices: RGB Split %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    ],
);

/// The controls before Slices (which came later, so it sits at the end of the table).
const N_FIRST: usize = 10 + 8 + 8 + 7 + 6 + 6 + 6 + 2;
const N_PARAMS: usize = N_FIRST + 8;

pub const PARAMS: &[ParamDef] = &{
    // Slide first (the operator people reach for), then the master controls, then the rest.
    let a = cat::<10, 8, 18>(SLIDE, MASTER);
    let b = cat::<18, 8, 26>(a, BLUR);
    let c = cat::<26, 7, 33>(b, COLOR);
    let d = cat::<33, 6, 39>(c, LIGHT);
    let e = cat::<39, 6, 45>(d, SCALE);
    let f = cat::<45, 6, 51>(e, TIME);
    let g = cat::<51, 2, N_FIRST>(
        f,
        [
            popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 1),
            checkbox("everyFrame", "Twitch Every Frame", true),
        ],
    );
    cat::<N_FIRST, 8, N_PARAMS>(g, SLICES)
};

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.glitchjitter",
    name: "M_GlitchJitter",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Twitches at random moments: slide with RGB split and motion blur, scale punches from a random anchor, blur, colour, light flashes and jumps to other frames, each with its own amount, speed and seed. Native helper only.",
    params: PARAMS,
};

/// The operators (the index is part of each hash).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Blur = 0,
    Color = 1,
    Light = 2,
    Scale = 3,
    Slide = 4,
    Time = 5,
    Slices = 6,
}

impl Op {
    /// The ids of its on/off, Amount %, Speed % and Seed.
    fn ids(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Op::Blur => ("blur", "blurAmount", "blurSpeed", "blurSeed"),
            Op::Color => ("color", "colorAmount", "colorSpeed", "colorSeed"),
            Op::Light => ("light", "lightAmount", "lightSpeed", "lightSeed"),
            Op::Scale => ("scale", "scaleStr", "scaleSpeed", "scaleSeed"),
            Op::Slide => ("slide", "slideAmount", "slideSpeed", "slideSeed"),
            Op::Time => ("time", "timeAmount", "timeSpeed", "timeSeed"),
            Op::Slices => ("slices", "sliceAmount", "sliceSpeed", "sliceSeed"),
        }
    }
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The shape of a twitch over its length, `x` in `[0, 1)`: snaps in over the first quarter,
/// eases out over the rest.
pub fn pulse(x: f32) -> f32 {
    if !(0.0..1.0).contains(&x) {
        0.0
    } else if x < 0.25 {
        smooth(x / 0.25)
    } else {
        1.0 - smooth((x - 0.25) / 0.75)
    }
}

/// One operator's twitch at a moment: its signed strength before Amount (`r · e`), and the hash
/// of the twitch (for the per-twitch random choices: anchor, direction).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twitch {
    pub value: f32,
    pub envelope: f32,
    pub id: u32,
}

/// The twitch of operator `op` at layer time `t` (`fps` frames per second), if one is up.
pub fn twitch(p: &Params, op: Op, t: f64, fps: f64) -> Option<Twitch> {
    let (_, _, spd, sd) = op.ids();
    let together = p.b("together");
    let master = finite_or(p.f("rate"), 4.0).clamp(0.0, 120.0);
    let speed = if together { master } else { master * finite_or(p.f(spd), 100.0).max(0.0) / 100.0 };
    if speed.is_nan() || speed <= 0.0 || !t.is_finite() {
        return None;
    }
    let fps = if fps.is_finite() && fps > 0.0 { fps } else { 30.0 };
    let chance = (finite_or(p.f("chance"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = (finite_or(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32)
        ^ hash32(finite_or(p.f(sd), 0.0).clamp(0.0, 1e9) as u32).wrapping_mul(u32::from(!together));
    let stream = if together { 0 } else { op as u32 + 1 };
    if p.b("everyFrame") {
        // One full-strength twitch per frame (the frame time can land a hair under k / fps).
        let n = (t * fps + 1e-6).floor().clamp(-1e15, 1e15) as i64;
        let slot = (n as u64 as u32) ^ hash32((n as u64 >> 32) as u32);
        let h = hash2(slot, stream, seed);
        if unit(h) >= chance {
            return None;
        }
        let hv = hash2(h, op as u32 + 101, seed);
        // Every frame jolts, but not every jolt is huge: the slide always moves (20–100 % of
        // Distance), the scale anywhere up to its full punch, and blur, colour and light are
        // mostly small with now and then a big one (u³), so the picture stays readable.
        let u = unit(hv);
        let mag = match op {
            Op::Slide => 0.2 + 0.8 * u,
            Op::Scale | Op::Time => u * u,
            Op::Slices => 0.3 + 0.7 * u,
            _ => u * u * u,
        };
        let sign = if unit(hash32(hv ^ 0x2c1b_3c6d)) < 0.5 { -1.0 } else { 1.0 };
        return Some(Twitch { value: sign * mag, envelope: 1.0, id: hv });
    }
    let cell = 1.0 / speed;
    // Auto (0): a twitch and a half of a cell, so the next one always arrives before this one
    // has settled (starts are at most half a cell later than a cell apart): it never rests.
    let frames = finite_or(p.f("length"), 0.0);
    let length = if frames < 0.5 { (1.5 * cell).max(1.0 / fps) } else { frames.clamp(1.0, 60.0) / fps };
    let c = (t * speed).floor();
    // Cells far enough back for their twitch to still be up now.
    let back = ((length / cell).ceil() as i64).clamp(0, 64);
    let mut best: Option<Twitch> = None;
    for i in 0..=back {
        let cc = c - i as f64;
        let n = cc.clamp(-1e15, 1e15) as i64;
        let slot = (n as u64 as u32) ^ hash32((n as u64 >> 32) as u32);
        let h = hash2(slot, stream, seed);
        if unit(h) >= chance {
            continue;
        }
        let t0 = (cc + 0.5 * f64::from(unit(hash32(h ^ 0x68e3_1da4)))) * cell;
        let x = ((t - t0) / length) as f32;
        let e = pulse(x);
        if e <= 0.0 {
            continue;
        }
        // The value is the operator's own even when the timing is shared.
        let hv = hash2(h, op as u32 + 101, seed);
        // Its size: a slide always its full Distance (so Slide Amount alone sets how strong it
        // is), the others a random half to full.
        let mag = if op == Op::Slide { 1.0 } else { 0.5 + 0.5 * unit(hv) };
        let sign = if unit(hash32(hv ^ 0x2c1b_3c6d)) < 0.5 { -1.0 } else { 1.0 };
        let tw = Twitch { value: sign * mag * e, envelope: e, id: hv };
        if best.is_none_or(|b| e > b.envelope) {
            best = Some(tw);
        }
    }
    best
}

/// `k` for operator `op`: master Amount × its Amount × its twitch, or `None` when it's off or
/// still.
fn strength(p: &Params, op: Op, t: f64, fps: f64) -> Option<(f32, Twitch)> {
    let (on, amt, _, _) = op.ids();
    if !p.b(on) {
        return None;
    }
    let master = (finite_or(p.f("amount"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let own = (finite_or(p.f(amt), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    let tw = twitch(p, op, t, fps)?;
    let k = master * own * tw.value;
    (k != 0.0).then_some((k, tw))
}

/// A per-twitch random number in `[0, 1)` (anchor, direction choices).
fn draw(tw: &Twitch, salt: u32) -> f32 {
    unit(hash32(tw.id ^ salt))
}

/// The scale and slide of the picture at layer time `t`: `(s, anchor, offset, split)`.
fn transform(p: &Params, t: f64, fps: f64, w: f32, h: f32, px_scale: f32) -> (f32, [f32; 2], [f32; 2], f32) {
    let f = |id: &str, fallback: f64, lo: f64, hi: f64| finite_or(p.f(id), fallback).clamp(lo, hi) as f32;
    let (mut s, mut anchor) = (1.0f32, [w / 2.0, h / 2.0]);
    if let Some((k, tw)) = strength(p, Op::Scale, t, fps) {
        s = (1.0 + k * f("scaleAmount", 15.0, 0.0, 500.0) / 100.0).max(0.05);
        if p.b("randomAnchor") {
            anchor = [draw(&tw, 0x11) * w, draw(&tw, 0x22) * h];
        }
    }
    let (mut o, mut split) = ([0.0f32; 2], 0.0f32);
    if let Some((k, tw)) = strength(p, Op::Slide, t, fps) {
        // Tendency: how likely the slide goes forward (right, down, or along Direction) rather
        // than back.
        let forward = draw(&tw, 0x33) < 0.5 + f("tendency", 0.0, -100.0, 100.0) / 200.0;
        let d = k.abs() * if forward { 1.0 } else { -1.0 } * f("distance", 150.0, 0.0, 4000.0) * px_scale;
        // The axis of this twitch: each picks left/right or up/down at random (or one of them,
        // or Direction turned by up to ±Random Direction).
        let deg = match p.e("slideAxes") {
            0 => {
                if draw(&tw, 0x55) < 0.5 { 90.0 } else { 180.0 }
            }
            1 => 90.0,
            2 => 180.0,
            _ => f("direction", 90.0, -1e6, 1e6) + f("spread", 0.0, 0.0, 180.0) * (draw(&tw, 0x44) * 2.0 - 1.0),
        };
        let a = deg.to_radians();
        // 90° is right (+x), 180° is down (+y); exact zeros keep axis-aligned slides exact.
        o = match p.e("slideAxes") {
            0..=2 if deg == 90.0 => [d, 0.0],
            0..=2 => [0.0, d],
            _ => [d * a.sin(), -d * a.cos()],
        };
        split = f("split", 50.0, 0.0, 100.0) / 100.0;
    }
    (s, anchor, o, split)
}

/// Scale by `s` about `anchor` and slide by `o` (per channel `[o·(1+σ), o, o·(1−σ)]`), averaged
/// over the transforms in `xf` (motion blur), bilinear.
///
/// Row by row: for one output row and one transform, every pixel reads the source at the same
/// height (`a_y + (y − a_y)/s − o_y`), and along the row the source position moves by `1/s`
/// per pixel. So the two source rows around that height are blended once into a line (with one
/// border pixel each side: the edge pixel repeated, or transparent), and each output pixel then
/// needs one interpolation along the line. With a split each channel reads its own line.
fn scale_slide(src: &[Px], w: usize, h: usize, xf: &[Xf], edge: Edge) -> Vec<Px> {
    let mut out = vec![[0.0f32; 4]; w * h];
    if w == 0 || h == 0 || xf.is_empty() {
        return out;
    }
    let inv_n = 1.0 / xf.len() as f32;
    let repeat = edge == Edge::Repeat;
    let zero = [0.0f32; 4];
    // Source row `r`: the edge row past the ends when repeating, else nothing.
    let row = |r: i64| -> Option<&[Px]> {
        let r = if repeat { r.clamp(0, h as i64 - 1) } else { r };
        if r < 0 || r >= h as i64 {
            return None;
        }
        let r = r as usize;
        src.get(r * w..r * w + w)
    };
    // `line` (w + 2 pixels) = the source at height `fy` (frame coordinates), padded.
    let blend = |line: &mut [Px], fy: f32| {
        let py = (fy - 0.5).clamp(-2.0, h as f32 + 1.0);
        let j = py.floor();
        let ty = py - j;
        let (a, b) = (row(j as i64), row(j as i64 + 1));
        let Some(inner) = line.get_mut(1..=w) else {
            return;
        };
        match (a, b) {
            (Some(a), Some(b)) => {
                for ((o, p), q) in inner.iter_mut().zip(a).zip(b) {
                    for c in 0..4 {
                        o[c] = p[c] + (q[c] - p[c]) * ty;
                    }
                }
            }
            (Some(a), None) => {
                for (o, p) in inner.iter_mut().zip(a) {
                    for c in 0..4 {
                        o[c] = p[c] * (1.0 - ty);
                    }
                }
            }
            (None, Some(b)) => {
                for (o, q) in inner.iter_mut().zip(b) {
                    for c in 0..4 {
                        o[c] = q[c] * ty;
                    }
                }
            }
            (None, None) => inner.fill(zero),
        }
        let (first, last) = (line[1], line[w]);
        line[0] = if repeat { first } else { zero };
        line[w + 1] = if repeat { last } else { zero };
    };
    // `line` at frame position `fx`, linear. Padded index `i` holds frame pixel `i − 1`, whose
    // centre is at `i − 0.5`, so position `fx` is padded index `fx + 0.5`.
    let maxx = (w + 1) as f32;
    let read = |line: &[Px], fx: f32| -> Px {
        let x = (fx + 0.5).clamp(0.0, maxx);
        let i = (x as usize).min(w);
        let t = x - i as f32;
        let (p, q) = (line[i], line[i + 1]);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t, p[3] + (q[3] - p[3]) * t]
    };
    par::rows(&mut out, w, |y0, band| {
        let mut lines = [vec![zero; w + 2], vec![zero; w + 2], vec![zero; w + 2]];
        for (i, orow) in band.chunks_exact_mut(w).enumerate() {
            let y = (y0 + i) as f32 + 0.5;
            for &(s, a, o, split) in xf {
                let inv = 1.0 / s;
                // The source position of output pixel x: (x0 + x · inv, y_src).
                let x0 = a[0] + (0.5 - a[0]) * inv;
                let ys = a[1] + (y - a[1]) * inv;
                if split == 0.0 {
                    let [line, ..] = &mut lines;
                    blend(line, ys - o[1]);
                    for (x, px) in orow.iter_mut().enumerate() {
                        let v = read(line, x0 + x as f32 * inv - o[0]);
                        for c in 0..4 {
                            px[c] += v[c];
                        }
                    }
                    continue;
                }
                let k = [1.0 + split, 1.0, 1.0 - split];
                for (line, k) in lines.iter_mut().zip(k) {
                    blend(line, ys - o[1] * k);
                }
                #[cfg(target_arch = "x86_64")]
                if lines.iter().all(|l| l.len() == w + 2) {
                    add_split(orow, &lines, x0, inv, k.map(|k| o[0] * k));
                    continue;
                }
                for (x, px) in orow.iter_mut().enumerate() {
                    let fx = x0 + x as f32 * inv;
                    let mut al = 0.0f32;
                    for c in 0..3 {
                        let v = read(&lines[c], fx - o[0] * k[c]);
                        px[c] += v[c];
                        al = al.max(v[3]);
                    }
                    px[3] += al;
                }
            }
            for px in orow.iter_mut() {
                for v in px.iter_mut() {
                    *v *= inv_n;
                }
            }
        }
    });
    out
}

/// Adds to each pixel of `row` red, green and blue read from a line of their own, `shift` apart,
/// and the most of their alphas: the loop at the end of [`scale_slide`], a pixel at a time
/// instead of a number.
#[cfg(target_arch = "x86_64")]
fn add_split(row: &mut [Px], lines: &[Vec<Px>; 3], x0: f32, inv: f32, shift: [f32; 3]) {
    use std::arch::x86_64::*;
    let w = row.len();
    assert!(lines.iter().all(|l| l.len() >= w + 2));
    // SAFETY: SSE2 is part of every x86-64 processor. The positions are clamped to 0 ..= w + 1
    // (`max` turns NaN into 0) and their whole parts to `w`, so both
    // pixels read lie inside a line, which has w + 2 of them.
    unsafe {
        let (zero, end, half) = (_mm_setzero_ps(), _mm_set1_ps((w + 1) as f32), _mm_set1_ps(0.5));
        let shift = _mm_setr_ps(shift[0], shift[1], shift[2], 0.0);
        let mut whole = [0i32; 4];
        for (x, px) in row.iter_mut().enumerate() {
            let at = _mm_add_ps(_mm_sub_ps(_mm_set1_ps(x0 + x as f32 * inv), shift), half);
            let at = _mm_min_ps(_mm_max_ps(at, zero), end);
            _mm_storeu_si128(whole.as_mut_ptr().cast(), _mm_cvttps_epi32(at));
            let i = [0, 1, 2].map(|c| (whole[c].max(0) as usize).min(w));
            let part = _mm_sub_ps(at, _mm_setr_ps(i[0] as f32, i[1] as f32, i[2] as f32, 0.0));
            let read = |c: usize, t: __m128| {
                let p = lines[c].as_ptr().add(i[c]).cast::<f32>();
                let (p, q) = (_mm_loadu_ps(p), _mm_loadu_ps(p.add(4)));
                _mm_add_ps(p, _mm_mul_ps(_mm_sub_ps(q, p), t))
            };
            let r = read(0, _mm_shuffle_ps::<0b00_00_00_00>(part, part));
            let g = read(1, _mm_shuffle_ps::<0b01_01_01_01>(part, part));
            let b = read(2, _mm_shuffle_ps::<0b10_10_10_10>(part, part));
            let most = _mm_max_ps(_mm_max_ps(_mm_max_ps(r, g), b), zero);
            let blue_alpha = _mm_shuffle_ps::<0b11_11_10_10>(b, most);
            let all = _mm_shuffle_ps::<0b10_00_01_00>(_mm_move_ss(g, r), blue_alpha);
            _mm_storeu_ps(px.as_mut_ptr(), _mm_add_ps(_mm_loadu_ps(px.as_ptr()), all));
        }
    }
}

/// Rodrigues' rotation of a colour about the grey axis by `theta` radians, as a matrix.
fn hue_matrix(theta: f32) -> [[f32; 3]; 3] {
    let (s, c) = theta.sin_cos();
    let k = (1.0 - c) / 3.0;
    let q = s / 3f32.sqrt();
    [[c + k, k - q, k + q], [k + q, c + k, k - q], [k - q, k + q, c + k]]
}

/// `img` blurred by `(sx, sy)` px. With repeated edges the picture is first extended by its
/// edge pixels as far as the blur reaches (3σ), so the frame's border doesn't fade towards
/// transparent; with transparent edges it blurs as it is.
fn blur_with_edges(img: &Image, sx: f32, sy: f32, edge: Edge) -> Image {
    let (w, h) = (img.width, img.height);
    if edge == Edge::Transparent || w == 0 || h == 0 {
        let mut b = img.clone();
        majestic_core::blur::gaussian(&mut b, f64::from(sx), f64::from(sy));
        return b;
    }
    let (mx, my) = (((3.0 * sx).ceil() as usize).min(2048), ((3.0 * sy).ceil() as usize).min(2048));
    let (pw, ph) = (w + 2 * mx, h + 2 * my);
    let mut big = Image::new(pw, ph);
    par::rows(&mut big.data, pw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % pw, y0 + i / pw);
            let sx0 = x.saturating_sub(mx).min(w - 1);
            let sy0 = y.saturating_sub(my).min(h - 1);
            if let Some(p) = img.data.get(sy0 * w + sx0) {
                *o = *p;
            }
        }
    });
    majestic_core::blur::gaussian(&mut big, f64::from(sx), f64::from(sy));
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        for (i, dst) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + i;
            if let Some(src) = big.data.get((y + my) * pw + mx..(y + my) * pw + mx + w) {
                dst.copy_from_slice(src);
            }
        }
    });
    out
}

/// The widest blur (σ, px) [`small_blur`] does; wider ones use box passes.
const SMALL_SIGMA: f32 = 3.0;

/// Gaussian blur of `img` by `(sx, sy)` px (each at most [`SMALL_SIGMA`]) with a direct kernel
/// of ±3σ: one pass along the rows and one down the columns, rows in parallel. Past the edges
/// the edge pixels repeat, or nothing is there. With `glow`, only the light above it
/// ([`above`]) is blurred.
fn small_blur(img: &[Px], w: usize, h: usize, sx: f32, sy: f32, edge: Edge, glow: Option<f32>) -> Image {
    let kernel = |s: f32| -> Vec<f32> {
        if s.is_nan() || s <= 0.05 {
            return vec![1.0];
        }
        let r = (3.0 * s.min(SMALL_SIGMA)).ceil() as i64;
        let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * s * s)).exp()).collect();
        let t: f32 = k.iter().sum();
        k.into_iter().map(|v| v / t).collect()
    };
    let (kx, ky) = (kernel(sx), kernel(sy));
    let (rx, ry) = (kx.len() / 2, (ky.len() / 2) as i64);
    let repeat = edge == Edge::Repeat;
    let mut tmp = Image::new(w, h);
    if w == 0 || h == 0 {
        return tmp;
    }
    par::rows(&mut tmp.data, w, |y0, band| {
        // The row with what lies past its ends, so the loop below has no special cases.
        let mut line = vec![[0.0f32; 4]; w + 2 * rx];
        for (i, orow) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + i;
            let Some(row) = img.get(y * w..y * w + w) else {
                continue;
            };
            for (o, &p) in line[rx..].iter_mut().zip(row) {
                *o = glow.map_or(p, |t| above(p, t));
            }
            if repeat {
                let (first, last) = (line[rx], line[rx + w - 1]);
                line[..rx].fill(first);
                line[rx + w..].fill(last);
            }
            for (o, near) in orow.iter_mut().zip(line.windows(kx.len())) {
                let mut acc = [0.0f32; 4];
                for (p, k) in near.iter().zip(&kx) {
                    for c in 0..4 {
                        acc[c] += p[c] * k;
                    }
                }
                *o = acc;
            }
        }
    });
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        for (i, orow) in band.chunks_exact_mut(w).enumerate() {
            let y = (y0 + i) as i64;
            for (j, k) in ky.iter().enumerate() {
                let sy = y + j as i64 - ry;
                let sy = if repeat { sy.clamp(0, h as i64 - 1) } else { sy };
                let Some(row) = usize::try_from(sy).ok().and_then(|sy| tmp.data.get(sy * w..sy * w + w)) else {
                    continue;
                };
                for (o, p) in orow.iter_mut().zip(row) {
                    for c in 0..4 {
                        o[c] += p[c] * k;
                    }
                }
            }
        }
    });
    out
}

/// `img` blurred by `(sx, sy)` px: [`small_blur`] for small blurs, [`blur_with_edges`] else.
fn gauss(img: &Image, sx: f32, sy: f32, edge: Edge) -> Image {
    if sx.max(sy) <= SMALL_SIGMA {
        small_blur(&img.data, img.width, img.height, sx, sy, edge, None)
    } else {
        blur_with_edges(img, sx, sy, edge)
    }
}

/// The light of `px` above `thr` (a fraction, of alpha): what glows in the Add, Screen and
/// Lighten blur modes.
#[inline(always)]
fn above(px: Px, thr: f32) -> Px {
    let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
    let a = px[3].max(1e-6);
    let keep = ((l / a - thr) / (1.0 - thr).max(1e-3)).clamp(0.0, 1.0);
    [px[0] * keep, px[1] * keep, px[2] * keep, px[3]]
}

/// Blurs wider than this (σ, px) are done at half resolution, and wider than
/// [`QUARTER_RES_SIGMA`] at a quarter.
const HALF_RES_SIGMA: f32 = 1.5;
const QUARTER_RES_SIGMA: f32 = 6.0;

/// The picture Blur lays over the frame: `img` (or only its light above `glow`) blurred by
/// `(sx, sy)` px, and whether it is at half resolution. A wide blur leaves no detail a smaller
/// picture lacks, so it is done on one (half or a quarter the size each way: a quarter or a
/// sixteenth of the pixels, and as much less reach), less the blur the halvings and doublings
/// add themselves ([`pyramid::resample_variance`]); a quarter-size result is brought back to
/// half size here, and the caller doubles it row by row as it lays it over.
fn blurred(img: &[Px], w: usize, h: usize, sx: f32, sy: f32, edge: Edge, glow: Option<f32>) -> (Image, bool) {
    let wide = sx.max(sy);
    if wide > HALF_RES_SIGMA && w > 3 && h > 3 {
        let level: u32 = if wide > QUARTER_RES_SIGMA { 2 } else { 1 };
        let scale = 4f32.powi(level as i32);
        let rv = pyramid::resample_variance(level) as f32;
        let at_level = |s: f32| (s * s / scale - rv).max(0.0).sqrt();
        let half = match glow {
            Some(t) => pyramid::down2_map(img, w, h, |p| above(p, t)),
            None => pyramid::down2_map(img, w, h, |p| p),
        };
        if level == 1 {
            return (gauss(&half, at_level(sx), at_level(sy), edge), true);
        }
        let quarter = gauss(&pyramid::down2_smooth(&half), at_level(sx), at_level(sy), edge);
        return (pyramid::up2(&quarter, half.width, half.height), true);
    }
    (small_blur(img, w, h, sx, sy, edge, glow), false)
}

/// A slide along one axis, motion-blurred, at a cost that doesn't depend on how long the
/// streak is. Channel `c` of the output pixel at `x` (along the axis) is the source averaged
/// over the offsets `spans[c] = (lo, hi)` px, that is over the source positions
/// `[x + ½ − hi, x + ½ − lo]`. Each pixel is taken as constant over its width, so the average
/// is a difference of the row's running sums; a span of exactly 1 px is then linear
/// interpolation, and shorter spans (no motion blur) are widened to that. Alpha is the largest
/// of the three channels' alphas (as in [`scale_slide`]). The picture is
/// changed in place; up and down is the same on its columns.
fn streak(img: &mut [Px], w: usize, h: usize, vertical: bool, spans: [(f32, f32); 3], edge: Edge) {
    if w == 0 || h == 0 {
        return;
    }
    let spans = spans.map(|(a, b)| {
        let (lo, hi) = (f64::from(a.min(b)), f64::from(a.max(b)));
        let m = (lo + hi) / 2.0;
        if hi - lo < 1.0 { (m - 0.5, m + 0.5) } else { (lo, hi) }
    });
    let repeat = edge == Edge::Repeat;
    let lines = |n: usize, band: &mut [Px]| {
        let (mut sum, mut line) = (vec![[0.0f64; 4]; n + 1], vec![[0.0f32; 4]; n]);
        for out in band.chunks_exact_mut(n) {
            line.copy_from_slice(out);
            streak_line(&line, out, &mut sum, &spans, repeat);
            // One value that is no number spoils the sums of its whole row: transparent.
            if !sum[n].iter().all(|v| v.is_finite()) {
                out.iter_mut().filter(|o| !o.iter().all(|c| c.is_finite())).for_each(|o| *o = [0.0; 4]);
            }
        }
    };
    if vertical {
        par::columns(img, w, |strip| lines(h, strip));
    } else {
        par::rows(img, w, |_, band| lines(w, band));
    }
}

/// One row of [`streak`]: `out[x]` from `line` and its running sums (`sum`, `line.len() + 1`
/// long, overwritten).
fn streak_line(line: &[Px], out: &mut [Px], sum: &mut [[f64; 4]], spans: &[(f64, f64); 3], repeat: bool) {
    let n = line.len();
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return;
    };
    let mut acc = [0.0f64; 4];
    for (s, p) in sum.iter_mut().skip(1).zip(line) {
        for c in 0..4 {
            acc[c] += f64::from(p[c]);
        }
        *s = acc;
    }
    let nf = n as f64;
    let total = sum[n];
    // The integral of the line from 0 to `s`, every channel: past the ends, the end pixels
    // repeated, or nothing.
    let integral = |s: f64| -> [f64; 4] {
        if s.is_nan() || s <= 0.0 {
            let s = if repeat && s.is_finite() { s } else { 0.0 };
            return first.map(|v| s * f64::from(v));
        }
        if s >= nf {
            let s = if repeat && s.is_finite() { s - nf } else { 0.0 };
            return [0, 1, 2, 3].map(|c| total[c] + s * f64::from(last[c]));
        }
        let j = (s as usize).min(n - 1);
        let t = s - j as f64;
        [0, 1, 2, 3].map(|c| sum[j][c] + t * f64::from(line[j][c]))
    };
    // Pixel x reads `integral(x + ½ − hi)` and `integral(x + ½ − lo)`: whole steps of one
    // pixel, so each end is `sum[x + j] + t · line[x + j]` with the same `j` and `t` all along
    // the row; only near the ends of the row does it need the general case.
    let ends = spans.map(|(lo, hi)| {
        let split = |e: f64| {
            let f = e.floor();
            (f as i64, e - f)
        };
        (split(0.5 - hi), split(0.5 - lo), 1.0 / (hi - lo))
    });
    let at = |x: usize, (j, t): (i64, f64)| -> [f64; 4] {
        let i = x as i64 + j;
        if i >= 0 && (i as usize) < n {
            let i = i as usize;
            let (s, p) = (sum[i], line[i]);
            [s[0] + t * f64::from(p[0]), s[1] + t * f64::from(p[1]), s[2] + t * f64::from(p[2]), s[3] + t * f64::from(p[3])]
        } else {
            integral(i as f64 + t)
        }
    };
    let same = spans[0] == spans[1] && spans[1] == spans[2];
    // Pixels whose ends all lie inside the row: the same sums without a test for each.
    let low = ends.iter().map(|e| e.0.0.min(e.1.0)).min().unwrap_or(0);
    let high = ends.iter().map(|e| e.0.0.max(e.1.0)).max().unwrap_or(0);
    let start = low.saturating_neg().clamp(0, n as i64) as usize;
    let stop = (n as i64).saturating_sub(high.max(0)).clamp(start as i64, n as i64) as usize;
    let done = if same { start } else { stop };
    for (c, &((ja, ta), (jb, tb), k)) in ends.iter().enumerate() {
        if same || start == stop {
            break;
        }
        let run = |j: i64| {
            let i = (start as i64 + j) as usize;
            (&sum[i..i + stop - start], &line[i..i + stop - start])
        };
        let ((sa, la), (sb, lb)) = (run(ja), run(jb));
        for ((((o, a), pa), b), pb) in out[start..stop].iter_mut().zip(sa).zip(la).zip(sb).zip(lb) {
            let one = |c: usize| (((b[c] + tb * f64::from(pb[c])) - (a[c] + ta * f64::from(pa[c]))) * k) as f32;
            let alpha = one(3);
            o[3] = if c == 0 { alpha.max(0.0) } else { majestic_core::fast::max(o[3], alpha) };
            o[c] = one(c);
        }
    }
    for (x, o) in out.iter_mut().enumerate() {
        if x >= start && x < done {
            continue;
        }
        if same {
            let (ea, eb, k) = ends[0];
            let (a, b) = (at(x, ea), at(x, eb));
            *o = [0, 1, 2, 3].map(|c| ((b[c] - a[c]) * k) as f32);
            continue;
        }
        let mut alpha = 0.0f32;
        for (c, &(ea, eb, k)) in ends.iter().enumerate() {
            let (a, b) = (at(x, ea), at(x, eb));
            o[c] = ((b[c] - a[c]) * k) as f32;
            alpha = alpha.max(((b[3] - a[3]) * k) as f32);
        }
        o[3] = alpha;
    }
}

/// The most motion-blur samples per pixel when Scale moves or Slide goes at an angle (a slide
/// left/right or up/down is streaked by [`streak`] at any length).
const MAX_SAMPLES: usize = 8;
/// Transforms looked at across the shutter to find how far a slide streaks.
const PROBES: usize = 16;

/// Scale, anchor, slide offset and RGB split at one moment (see [`transform`]).
type Xf = (f32, [f32; 2], [f32; 2], f32);

/// Horizontal strips knocked sideways: `shift` px at most, red and blue `split` of it further
/// apart, wrapping around the frame.
fn slices(src: &[Px], w: usize, height: f32, shift: f32, share: f32, split: f32, id: u32) -> Vec<Px> {
    let mut out = src.to_vec();
    if w == 0 {
        return out;
    }
    par::rows(&mut out, w, |y0, band| {
        for (i, orow) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + i;
            // Strips don't sit on a fixed grid: each twitch starts them somewhere else.
            let strip = ((y as f32 + unit(hash32(id ^ 0x51)) * height) / height) as u32;
            let h = hash2(strip, id, 0x511ce);
            if unit(h) >= share {
                continue;
            }
            let d = (unit(hash32(h)) - 0.5) * 2.0 * shift;
            let at = [d * (1.0 + split), d, d * (1.0 - split)].map(|v| v.round() as i64);
            let Some(row) = src.get(y * w..y * w + w) else { continue };
            for (x, o) in orow.iter_mut().enumerate() {
                let q = at.map(|d| row[(x as i64 - d).rem_euclid(w as i64) as usize]);
                *o = [q[0][0], q[1][1], q[2][2], q[0][3].max(q[1][3]).max(q[2][3])];
            }
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return Ok(());
    }
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if finite_or(p.f("amount"), 100.0) <= 0.0 {
        return Ok(());
    }
    let fps = finite_or(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let px_scale = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let edge = if p.e("edges") == 1 { Edge::Repeat } else { Edge::Transparent };
    let f = |id: &str, fallback: f64, lo: f64, hi: f64| finite_or(p.f(id), fallback).clamp(lo, hi) as f32;

    // What twitches at this frame (and, for Scale and Slide, across its shutter).
    let jump = strength(p, Op::Time, time, fps).filter(|(_, tw)| tw.envelope > 0.3).map(|(k, _)| {
        let frames = (k.abs().min(1.0) * f("timeMax", 5.0, 1.0, 120.0)).round().max(1.0);
        let forward = match p.e("timeFrames") {
            1 => false,
            2 => true,
            _ => k > 0.0,
        };
        time + f64::from(if forward { frames } else { -frames }) / fps
    });
    let (wf, hf) = (w as f32, h as f32);
    let moving = |x: &Xf| x.0 != 1.0 || x.2 != [0.0, 0.0];
    let shutter = if p.b("motionBlur") { f("shutter", 180.0, 0.0, 720.0) / 360.0 } else { 0.0 };
    let (t0, t1) = (time - f64::from(shutter) / (2.0 * fps), time + f64::from(shutter) / (2.0 * fps));
    // Every frame: the jolt is a jump from the previous frame's position, so the streak trails
    // back only `Shutter / 360 × ¼` of the way towards it (an eighth at 180°), not the whole jump,
    // which would smear every frame.
    let every = p.b("everyFrame");
    let (now_x, prev_x) = if every && shutter > 0.0 {
        (transform(p, time, fps, wf, hf, px_scale), transform(p, time - 1.0 / fps, fps, wf, hf, px_scale))
    } else {
        ((1.0, [0.0, 0.0], [0.0, 0.0], 0.0), (1.0, [0.0, 0.0], [0.0, 0.0], 0.0))
    };
    let trail = f64::from(shutter) * 0.25;
    let at = |u: f64| -> Xf {
        if every {
            let k = (trail * u) as f32;
            (now_x.0 + (prev_x.0 - now_x.0) * k, now_x.1, [now_x.2[0] + (prev_x.2[0] - now_x.2[0]) * k, now_x.2[1] + (prev_x.2[1] - now_x.2[1]) * k], now_x.3)
        } else {
            transform(p, t0 + (t1 - t0) * u, fps, wf, hf, px_scale)
        }
    };
    let probes: Vec<Xf> = if shutter > 0.0 {
        (0..=PROBES).map(|i| at(i as f64 / PROBES as f64)).collect()
    } else {
        vec![transform(p, time, fps, wf, hf, px_scale)]
    };
    let moves = probes.iter().any(moving);
    let blur = strength(p, Op::Blur, time, fps);
    let col = strength(p, Op::Color, time, fps);
    let light = strength(p, Op::Light, time, fps);
    let cut = strength(p, Op::Slices, time, fps);
    if jump.is_none() && !moves && blur.is_none() && col.is_none() && light.is_none() && cut.is_none() {
        // Nothing twitches: the frame stays as it is, untouched.
        return Ok(());
    }

    // The picture so far: another frame (Time), or the new picture Scale or Slide made; `None`
    // while it is still the frame itself, which Blur, Color and Light then change in place
    // (no copy of a frame only they touch).
    let mut cur: Option<Vec<Px>> = jump.and_then(|t| host.frame_at(t)).filter(|v| v.len() == w * h);

    // Scale and slide, motion-blurred across the shutter.
    if moves {
        let along = |axis: usize| probes.iter().all(|x| x.2[1 - axis] == 0.0);
        let axis = if along(0) {
            Some(0)
        } else if along(1) {
            Some(1)
        } else {
            None
        };
        if let Some(axis) = axis {
            // Left/right or up/down: one streak from the nearest to the farthest offset.
            let lo = probes.iter().map(|x| x.2[axis]).fold(f32::INFINITY, f32::min);
            let hi = probes.iter().map(|x| x.2[axis]).fold(f32::NEG_INFINITY, f32::max);
            if lo != 0.0 || hi != 0.0 {
                let split = probes.iter().map(|x| x.3).fold(0.0f32, f32::max);
                let k = [1.0 + split, 1.0, 1.0 - split];
                let img = cur.as_deref_mut().unwrap_or(frame.pixels);
                streak(img, w, h, axis == 1, k.map(|k| (lo * k, hi * k)), edge);
            }
        }
        // Scale (and a slide at an angle): the resampled pictures at a few moments, averaged.
        // Slid first, scaled after: `src(a + (q − a)/s − o)` either way.
        let rest = |x: &Xf| -> Xf { if axis.is_some() { (x.0, x.1, [0.0, 0.0], 0.0) } else { *x } };
        let others: Vec<Xf> = probes.iter().map(rest).collect();
        if others.iter().any(moving) {
            let diag = (wf * wf + hf * hf).sqrt();
            let travel = |u: &Xf, v: &Xf| {
                ((u.2[0] - v.2[0]).powi(2) + (u.2[1] - v.2[1]).powi(2)).sqrt() + (u.0 - v.0).abs() * diag
            };
            let dist: f32 = others.windows(2).map(|q| travel(&q[0], &q[1])).sum();
            let n = ((dist / 3.0).ceil() as usize).clamp(1, MAX_SAMPLES);
            let xf: Vec<Xf> = if shutter > 0.0 && n > 1 {
                (0..n).map(|i| rest(&at((i as f64 + 0.5) / n as f64))).collect()
            } else {
                vec![rest(&transform(p, time, fps, wf, hf, px_scale))]
            };
            let next = scale_slide(cur.as_deref().unwrap_or(frame.pixels), w, h, &xf, edge);
            cur = Some(next);
        }
    }

    // Slices.
    if let Some((k, tw)) = cut {
        let height = (f("sliceHeight", 24.0, 1.0, 2000.0) * px_scale).max(1.0);
        let shift = k.abs() * f("sliceShift", 120.0, 0.0, 4000.0) * px_scale;
        let (share, split) = (f("sliceShare", 35.0, 0.0, 100.0) / 100.0, f("sliceSplit", 20.0, 0.0, 100.0) / 100.0);
        cur = Some(slices(cur.as_deref().unwrap_or(frame.pixels), w, height, shift, share, split, tw.id));
    }

    // Blur.
    if let Some((k, _)) = blur {
        let sigma = k.abs() * f("blurSize", 12.0, 0.0, 500.0) * px_scale;
        let aspect = f("blurAspect", 0.0, -100.0, 100.0) / 100.0;
        let (sx, sy) = (sigma * (1.0 - aspect.max(0.0)), sigma * (1.0 + aspect.min(0.0)));
        if sx > 0.05 || sy > 0.05 {
            let mode = p.e("blurMode");
            let glow = (mode != 0).then(|| f("blurThreshold", 50.0, 0.0, 100.0) / 100.0);
            let (b, half) = blurred(cur.as_deref().unwrap_or(frame.pixels), w, h, sx, sy, edge, glow);
            let g = k.abs().min(1.0);
            let dst: &mut [Px] = match cur.as_mut() {
                Some(v) => v,
                None => frame.pixels,
            };
            par::rows(dst, w, |y0, band| {
                let (mut up, mut scratch) = (vec![[0.0f32; 4]; w], Vec::with_capacity(b.width));
                for (i, orow) in band.chunks_exact_mut(w).enumerate() {
                    let y = y0 + i;
                    let brow: &[Px] = if half {
                        pyramid::up2_row(&b, y, &mut up, &mut scratch);
                        &up
                    } else {
                        b.data.get(y * w..y * w + w).unwrap_or(&[])
                    };
                    for (o, q) in orow.iter_mut().zip(brow) {
                        match mode {
                            0 => *o = *q,
                            1 => {
                                for c in 0..3 {
                                    o[c] += q[c] * g;
                                }
                            }
                            2 => {
                                for c in 0..3 {
                                    o[c] = o[c] + q[c] * g - o[c] * q[c] * g;
                                }
                            }
                            _ => {
                                for c in 0..3 {
                                    o[c] = o[c].max(q[c] * g);
                                }
                            }
                        }
                    }
                }
            });
        }
    }

    // Colour and light: one matrix, one tint and one gain per pixel.
    let hue = col.map(|(k, _)| hue_matrix((k * f("hue", 90.0, 0.0, 180.0)).to_radians()));
    let colorize = col.map_or(0.0, |(k, _)| (k.abs() * f("colorize", 0.0, 0.0, 100.0) / 100.0).min(1.0));
    let tint = p.color("tint");
    let tl = (0.2126 * tint[0] + 0.7152 * tint[1] + 0.0722 * tint[2]).max(1e-4);
    let gain = light.map(|(k, _)| {
        let k = match p.e("lightMode") {
            1 => k.abs(),
            2 => -k.abs(),
            _ => k,
        };
        (k * f("exposure", 1.5, 0.0, 8.0)).exp2()
    });
    // A new picture goes into the frame (anything not finite as transparent).
    let finite = |v: Px| if v.iter().all(|c| c.is_finite()) { v } else { [0.0; 4] };
    if hue.is_some() || gain.is_some() {
        let m = hue.unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let g = gain.unwrap_or(1.0);
        let grade = |[r, gg, b, a]: Px| -> Px {
            let mut c = [0.0f32; 3];
            for (i, v) in c.iter_mut().enumerate() {
                *v = m[i][0] * r + m[i][1] * gg + m[i][2] * b;
            }
            if colorize > 0.0 {
                let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                for (i, v) in c.iter_mut().enumerate() {
                    *v += (tint[i] / tl * l - *v) * colorize;
                }
            }
            let mut px = [0.0, 0.0, 0.0, a];
            for i in 0..3 {
                px[i] = (c[i] * g).max(0.0);
            }
            px
        };
        match cur.as_deref() {
            Some(img) => par::each(frame.pixels, |i, o| *o = finite(grade(img[i]))),
            None => par::each(frame.pixels, |_, o| *o = grade(*o)),
        }
    } else if let Some(img) = cur {
        par::each(frame.pixels, |i, o| *o = finite(img[i]));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
