//! # M_FlowRetime
//!
//! Slow motion, speed ramps and freeze frames with in-between frames made from the motion of
//! the picture: the effect works out where every pixel goes from one source frame to the next
//! (optical flow) and builds the missing frames by moving the pixels part of the way, instead
//! of repeating or cross-fading whole frames.
//!
//! It needs frames at any time, which only the **native helper** can ask EffectCraft for (a
//! WebAssembly plug-in only sees the neighbouring frames), so M_FlowRetime is in the helper and
//! has no `.wasm`.
//!
//! **Source Layer.** By default it retimes its own layer (footage or a precomp). EffectCraft
//! gives an adjustment layer no frames at other times, so on an adjustment layer pick the clip
//! in *Source Layer*: the effect then reads that layer's frames (with its masks and effects,
//! centred on this layer and without its Transform) and shows them retimed in place of the
//! picture below. Source times count from the start of the effect's own layer. Without a
//! Source Layer on an adjustment layer it leaves the picture unchanged and says why (⚠ after
//! its name in Effect Controls).
//!
//! ## How it works
//!
//! 1. **Source time.** *Speed* mode plays the source at a (keyframeable) speed in percent from
//!    the start of the layer's source: the source time at layer time `t` is
//!    `first + ∫ speed(τ)/100 dτ` from `first` (where the source starts) to `t`. The integral is
//!    taken by the trapezoid rule over one-frame steps, with the speed from EffectCraft
//!    (`params_at`), so ramps are exact at frame times. The steps go in blocks of 8: a block
//!    whose two ends have the same speed is constant (`v · length`, what its trapezoids add up
//!    to), any other is read and added frame by frame (see [`played`]), so a frame far into the
//!    clip costs a few dozen reads instead of one per frame. *Source Frame* mode instead
//!    takes the source frame number directly (keyframe it for full control: a ramp, a hold, a
//!    reverse).
//! 2. **Which frames.** The source has frames every `1/R` seconds (*Input Frame Rate* `R`, or
//!    the composition's when 0). The source position `u = (s − first) · R` is clamped to the
//!    source's frames; it lies between frame `k = ⌊u⌋` and `k + 1`, a fraction `w = u − k` of
//!    the way.
//! 3. **In-between.** *Nearest Frame* shows frame `round(u)`. *Frame Blend* mixes the two frames
//!    `(1 − w)·A + w·B`. *Motion Flow* estimates the motion both ways, `F₀₁` (A to B) and `F₁₀`
//!    (B to A), and approximates the motion from the in-between frame back to each of them as
//!    in Jiang et al., "Super SloMo" (CVPR 2018), assuming straight, steady motion:
//!
//!    ```text
//!    F_w→0 = −(1 − w)·w·F₀₁ + w²·F₁₀        F_w→1 = (1 − w)²·F₀₁ − w·(1 − w)·F₁₀
//!    ```
//!
//!    Pixel `x` of the new frame is `A(x + F_w→0)` and `B(x + F_w→1)` mixed by time: `(1 − w)`
//!    and `w`, each times a **visibility** weight. Where something is covered up or uncovered
//!    between the frames, its vectors don't agree both ways: the forward-backward error
//!    `e = |F₀₁(p) + F₁₀(p + F₀₁(p))|` at the point `p` read in A (and likewise in B) is large,
//!    and the weight `1 / (1 + (e/σ)²)`, `σ = 0.5 px + 5 %` of the motion, takes that frame's
//!    pixel less into account, so the other frame (which still sees the area) fills it in.
//!    A point that falls outside one frame (picture entering or leaving at the edge) is taken
//!    from the other frame alone.
//! 4. **Motion blur.** With *Shutter Angle* above 0 the result is blurred along the motion it
//!    has at its own speed (the vectors times the source frames played per output frame), with
//!    the same path blur as M_FlowMotionBlur ([`majestic_core::flow::path_blur`]).
//! 5. **Reuse.** The pyramids and both flows of a pair of source frames are kept
//!    ([`majestic_core::flowcache`], keyed by a hash of the frames' pixels and the settings), so
//!    the other output frames between the same two source frames (one more at 50 %, three at
//!    25 %) only warp, and the next pair builds one new pyramid instead of two.
//!
//! Vectors come from the pictures alone. On moderate motion the in-betweens are clean; where
//! objects cross, overlap or move very fast, edges can stretch or ghost, as with any
//! flow-based retime. Lower speeds of such shots look best with *Frame Blend*.
//!
//! ## Parameters
//!
//! | id | name | default | |
//! |---|---|---|---|
//! | `mode` | Time Mode | Speed | Source Frame, Stretch to Duration or Fit to Length |
//! | `speed` | Speed % | 50 | playback speed, −1000 to 1000 % (negative plays backwards) |
//! | `frame` | Source Frame | 0 | the source frame to show in Source Frame mode (fractions in between) |
//! | `inputRate` | Input Frame Rate | 0 | frames per second of the source; 0 = the composition's |
//! | `method` | Frame Interpolation | Motion Flow | Nearest Frame, Frame Blend or Motion Flow |
//! | `detail` | Vector Detail | Half | Full, Half or Quarter resolution vectors |
//! | `smoothness` | Vector Smoothness | 3 | window radius, 1–16 |
//! | `limit` | Motion Limit | 500 | longest vector in layer pixels per frame |
//! | `shutter` | Shutter Angle | 0 | motion blur, degrees of a frame, 0–720 |
//! | `samples` | Max Samples | 16 | motion blur samples per pixel at most, 2–64 |
//! | `source` | Source Layer | None | the layer to retime (None = this layer) |
//! | `startFrame` | Start Frame | 0 | source frame that Speed and Stretch start from |
//! | `duration` | Duration % | 200 | Stretch: the new length against the old |
//! | `length` | Output Length | 300 | Fit: frames the whole source is spread over |
//! | `emphasize` | Emphasize Edges % | 0 | outlines count for more when the motion is measured |

use majestic_core::cut;
use majestic_core::flow::{self, Flow, Settings};
use majestic_core::flowcache;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, layer, popup, slider,
};
use majestic_core::sample::{Edge, Padded};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Time Mode", &["Speed", "Source Frame", "Stretch to Duration", "Fit to Length"], 0),
    slider("speed", "Speed %", 50.0, -1000.0, 1000.0, 0.0, 200.0, 1),
    slider(
        "frame",
        "Source Frame",
        0.0,
        -1_000_000.0,
        1_000_000.0,
        0.0,
        300.0,
        2,
    ),
    slider(
        "inputRate",
        "Input Frame Rate",
        0.0,
        0.0,
        1000.0,
        0.0,
        120.0,
        3,
    ),
    popup(
        "method",
        "Frame Interpolation",
        &["Nearest Frame", "Frame Blend", "Motion Flow"],
        2,
    ),
    popup("detail", "Vector Detail", &["Full", "Half", "Quarter"], 1),
    slider(
        "smoothness",
        "Vector Smoothness",
        3.0,
        1.0,
        16.0,
        1.0,
        10.0,
        0,
    ),
    slider("limit", "Motion Limit", 500.0, 0.0, 4000.0, 0.0, 1000.0, 0),
    slider("shutter", "Shutter Angle", 0.0, 0.0, 720.0, 0.0, 360.0, 0),
    slider("samples", "Max Samples", 16.0, 2.0, 64.0, 4.0, 32.0, 0),
    layer("source", "Source Layer"),
    slider("startFrame", "Start Frame (source)", 0.0, -1_000_000.0, 1_000_000.0, 0.0, 300.0, 2),
    slider("duration", "Duration % (Stretch)", 200.0, 1.0, 100_000.0, 25.0, 800.0, 1),
    slider("length", "Output Length in frames (Fit)", 300.0, 2.0, 1_000_000.0, 2.0, 1000.0, 0),
    slider("emphasize", "Emphasize Edges %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Added in 1.24.
    popup("view", "View", &["Result", "Motion Vectors"], 0),
    slider("vectorScale", "Vector View Scale %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.flowretime",
    name: "M_FlowRetime",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Slow motion and speed ramps with in-between frames made by optical flow (or frame blending). Native helper only. On an adjustment layer, set Source Layer to the clip.",
    params: PARAMS,
};

/// The most one-frame steps the speed integral takes (beyond that the steps get longer).
const MAX_STEPS: usize = 4096;
/// Fractions of a frame closer than this to a whole frame show that frame as it is.
const SNAP: f64 = 1e-3;

/// How the in-between frames are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Nearest,
    Blend,
    Flow,
}

/// Where in the source a render reads: frame `k` and the fraction `w` of the way to `k + 1`,
/// the source frames' times, and how many source frames one output frame advances.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub k: i64,
    pub w: f64,
    pub first: f64,
    /// Source frames per second.
    pub rate: f64,
    /// Source frames played per output frame (for the motion blur).
    pub per_frame: f64,
}

impl Position {
    /// Layer time of source frame `k`.
    pub fn time_of(&self, k: i64) -> f64 {
        self.first + k as f64 / self.rate
    }
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

/// The speed (a fraction, 1 = 100 %) at layer time `t`, from EffectCraft, or `fallback`.
fn speed_at(host: &mut dyn TimeHost, t: f64, fallback: f64) -> f64 {
    host.params_at(t)
        .map(|flat| Params::new(PARAMS, &flat).f("speed") / 100.0)
        .map_or(fallback, |v| finite_or(v, fallback))
}

/// One-frame steps per block of the speed integral: a block whose two ends have the same speed
/// is taken as constant, any other is integrated frame by frame.
const BLOCK: usize = 8;

/// `∫ speed/100 dτ` from `a` to `b` (seconds of source played), trapezoid rule over steps of
/// at most one output frame (`1/fps`).
///
/// Each speed is a round trip to EffectCraft (about half a millisecond), so reading it at every
/// frame from the start of the source made a frame a minute in cost close to a second. The
/// steps go in blocks of [`BLOCK`] instead: the speed is read at both ends of a block, and when
/// they are equal the block is constant, `v · (steps · h)`, which is what the frame-by-frame
/// trapezoids add up to then; otherwise each step in it is read and added as before. So a
/// constant speed costs one read per block, and ramps, eases and holds (where the ends differ)
/// are still integrated at every frame. Only a change of speed that starts and ends inside one
/// block (under a third of a second at 30 fps) at the same value would be taken as constant.
fn played(host: &mut dyn TimeHost, a: f64, b: f64, fps: f64, at_b: f64) -> f64 {
    let span = b - a;
    if span.abs() < 1e-12 {
        return 0.0;
    }
    let steps = ((span.abs() * fps).ceil() as usize).clamp(1, MAX_STEPS);
    let h = span / steps as f64;
    let mut speed = |i: usize| {
        if i == steps {
            at_b
        } else {
            speed_at(host, a + i as f64 * h, at_b)
        }
    };
    let mut sum = 0.0;
    let mut i = 0;
    let mut vi = speed(0);
    while i < steps {
        let j = (i + BLOCK).min(steps);
        let vj = speed(j);
        if vj == vi {
            sum += vi * (j - i) as f64 * h;
        } else {
            let mut prev = vi;
            for k in i + 1..=j {
                let v = if k == j { vj } else { speed(k) };
                sum += 0.5 * (prev + v) * h;
                prev = v;
            }
        }
        i = j;
        vi = vj;
    }
    sum
}

/// Where in the source the render at layer time `time` reads.
pub fn position(p: &Params, time: f64, host: &mut dyn TimeHost) -> Position {
    let fps = finite_or(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let rate = match p.f("inputRate") {
        r if r.is_finite() && r > 0.0 => r.clamp(0.1, 1000.0),
        _ => fps,
    };
    let range = host
        .frame_range()
        .filter(|(a, b)| a.is_finite() && b.is_finite() && b > a);
    let first = range.map_or(0.0, |r| r.0);
    let (u, per_frame) = if p.e("mode") == 1 {
        let f = finite_or(p.f("frame"), 0.0);
        // Frames advanced per output frame: the keyframed frame number one frame later.
        let later = host
            .params_at(time + 1.0 / fps)
            .map(|flat| Params::new(PARAMS, &flat).f("frame"))
            .map_or(f, |v| finite_or(v, f));
        (f, later - f)
    } else if p.e("mode") >= 2 {
        // A constant rate: a percentage of the original length, or the whole source spread
        // over a number of frames.
        let step = if p.e("mode") == 2 {
            rate / fps * 100.0 / finite_or(p.f("duration"), 200.0).clamp(1.0, 100_000.0)
        } else {
            let out = finite_or(p.f("length"), 300.0).clamp(2.0, 1_000_000.0).round();
            let frames = range.map_or(out, |(a, b)| ((b - a) * rate - 1e-6).ceil());
            (frames - 1.0).max(0.0) / (out - 1.0)
        };
        let start = if p.e("mode") == 2 { finite_or(p.f("startFrame"), 0.0) } else { 0.0 };
        (start + (time - first) * fps * step, step)
    } else {
        let speed = finite_or(p.f("speed"), 100.0) / 100.0;
        let s = first + played(host, first, time, fps, speed);
        ((s - first) * rate + finite_or(p.f("startFrame"), 0.0), speed * rate / fps)
    };
    // Clamp to the source's frames (frame 0 to the last one that starts before the end).
    let u = match range {
        Some((a, b)) => {
            let last = (((b - a) * rate - 1e-6).ceil() - 1.0).max(0.0);
            u.clamp(0.0, last)
        }
        None => u,
    };
    let u = finite_or(u, 0.0).clamp(-1e9, 1e9);
    let mut k = u.floor();
    let mut w = u - k;
    if w < SNAP {
        w = 0.0;
    } else if w > 1.0 - SNAP {
        k += 1.0;
        w = 0.0;
    }
    Position {
        k: k as i64,
        w,
        first,
        rate,
        per_frame: finite_or(per_frame, 0.0),
    }
}

/// The frame `w` of the way from `a` to `b` by optical flow (see the module notes), and the
/// motion it has per source frame.
/// `edges` (0–1) sharpens the copies the motion is measured on, so that outlines count for more.
pub fn flow_between(a: &Image, b: &Image, w: f32, s: &Settings, edges: f32) -> (Vec<Px>, Flow) {
    let (wd, ht) = (a.width, a.height);
    // Both pyramids and both flows come from the cache when this pair was worked out for an
    // earlier output frame (at 50 % speed every other frame, at 25 % three in four).
    let measured = |i: &Image| {
        if edges <= 0.0 {
            return flowcache::pyramid(&i.data, wd, ht);
        }
        let mut soft = i.clone();
        majestic_core::blur::gaussian(&mut soft, 2.0, 2.0);
        majestic_core::par::each(&mut soft.data, |k, o| {
            let q = i.data[k];
            *o = [0, 1, 2, 3].map(|c| if c < 3 { q[c] + (q[c] - o[c]) * 3.0 * edges } else { q[c] });
        });
        flowcache::pyramid(&soft.data, wd, ht)
    };
    let (pa, pb) = (measured(a), measured(b));
    let (f01, f10) = (flowcache::flow(&pa, &pb, s), flowcache::flow(&pb, &pa, s));
    let (f01, f10): (&Flow, &Flow) = (&f01, &f10);
    let (sa, sb) = (Padded::new(a, Edge::Repeat), Padded::new(b, Edge::Repeat));
    let mut out = vec![[0.0f32; 4]; wd * ht];
    let mut motion = Flow::zero(wd, ht);
    let (u, t) = (1.0 - w, w);
    // Forward-backward disagreement at point p of the frame `there` flows from.
    let error = |there: &Flow, back: &Flow, px: f32, py: f32| {
        let v = there.at(px, py);
        let r = back.at(px + v[0], py + v[1]);
        let (ex, ey) = (v[0] + r[0], v[1] + r[1]);
        let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
        let sigma = 0.5 + 0.05 * len;
        1.0 / (1.0 + (ex * ex + ey * ey) / (sigma * sigma))
    };
    majestic_core::par::rows(&mut out, wd, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(wd)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            for (x, o) in row.iter_mut().enumerate() {
                let i = y * wd + x;
                let (Some(&g), Some(&h)) = (f01.d.get(i), f10.d.get(i)) else {
                    continue;
                };
                let t0 = [-u * t * g[0] + t * t * h[0], -u * t * g[1] + t * t * h[1]];
                let t1 = [u * u * g[0] - t * u * h[0], u * u * g[1] - t * u * h[1]];
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let (ax, ay) = (cx + t0[0], cy + t0[1]);
                let (bx, by) = (cx + t1[0], cy + t1[1]);
                // A point read from outside a frame is unknown there (it only repeats the
                // edge), so the other frame, if it has the point, gives it alone.
                let inside = |px: f32, py: f32| {
                    if px >= 0.0 && py >= 0.0 && px <= wd as f32 && py <= ht as f32 {
                        1.0
                    } else {
                        0.0
                    }
                };
                let mut wa = u * error(f01, f10, ax, ay) * inside(ax, ay);
                let mut wb = t * error(f10, f01, bx, by) * inside(bx, by);
                if wa + wb < 1e-6 {
                    (wa, wb) = (u, t);
                }
                let inv = 1.0 / (wa + wb);
                let (pa, pb) = (sa.at(ax, ay), sb.at(bx, by));
                for c in 0..4 {
                    o[c] = (pa[c] * wa + pb[c] * wb) * inv;
                }
            }
        }
    });
    majestic_core::par::rows(&mut motion.d, wd, |y0, band| {
        let start = y0 * wd;
        for (i, m) in band.iter_mut().enumerate() {
            if let (Some(g), Some(h)) = (f01.d.get(start + i), f10.d.get(start + i)) {
                // Average of the two estimates of one source frame's motion.
                *m = [0.5 * (g[0] - h[0]), 0.5 * (g[1] - h[1])];
            }
        }
    });
    (out, motion)
}

/// The picture darkened, with a line from each grid point along its motion (a dot at the start).
fn vector_lines(px: &mut [Px], w: usize, h: usize, m: &Flow, scale: f32) {
    for p in px.iter_mut() {
        for v in p.iter_mut().take(3) {
            *v *= 0.5;
        }
    }
    // About 60 lines across.
    let step = (w / 60).max(8);
    let mut dot = |x: f32, y: f32, c: Px| {
        if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h
            && let Some(p) = px.get_mut(y as usize * w + x as usize)
        {
            *p = c;
        }
    };
    for gy in (step / 2..h).step_by(step) {
        for gx in (step / 2..w).step_by(step) {
            let v = m.at(gx as f32 + 0.5, gy as f32 + 0.5);
            let (dx, dy) = (v[0] * scale, v[1] * scale);
            if !(dx.is_finite() && dy.is_finite()) {
                continue;
            }
            let n = dx.abs().max(dy.abs()).min(400.0).ceil().max(1.0);
            let len = dx.hypot(dy);
            let k = if len > 400.0 { 400.0 / len } else { 1.0 };
            for i in 0..=n as usize {
                let t = i as f32 / n * k;
                dot(gx as f32 + dx * t, gy as f32 + dy * t, [0.2, 1.0, 0.3, 1.0]);
            }
            dot(gx as f32, gy as f32, [1.0, 1.0, 1.0, 1.0]);
        }
    }
}

/// Why nothing happens on an adjustment layer without a Source Layer (shown on the effect).
pub const NEEDS_SOURCE: &str = "M_FlowRetime: no frames to retime here. EffectCraft gives adjustment layers no frames at other times: set Source Layer to the clip below (or apply the effect to the clip itself).";

/// Where the frames come from: this layer's input, or the layer chosen in Source Layer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    Own,
    Layer,
}

/// The source at layer time `t`, on this frame's grid.
fn read(host: &mut dyn TimeHost, from: From, t: f64) -> Option<Vec<Px>> {
    match from {
        From::Own => host.frame_at(t),
        From::Layer => host.layer_at("source", t),
    }
}

/// One frame of the source, on this frame's grid (`None` when EffectCraft has none there).
fn source(
    host: &mut dyn TimeHost,
    from: From,
    pos: &Position,
    k: i64,
    w: usize,
    h: usize,
) -> Option<Image> {
    let px = read(host, from, pos.time_of(k))?;
    // The fetched pixels themselves, not a copy (133 MB a frame at 4K).
    (px.len() == w * h).then_some(Image {
        width: w,
        height: h,
        data: px,
    })
}

/// Render at layer time `time`, reading source frames from `host`.
pub fn render(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    host: &mut dyn TimeHost,
) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return Ok(());
    }
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let method = match p.e("method") {
        0 => Method::Nearest,
        1 => Method::Blend,
        _ => Method::Flow,
    };
    let from = if p.layer("source").is_some() {
        From::Layer
    } else {
        From::Own
    };
    let pos = position(p, time, host);
    let s = Settings::from_params(p.e("detail"), p.f("smoothness"), p.f("limit"), frame.scale);
    let shutter = (finite_or(p.f("shutter"), 0.0).clamp(0.0, 720.0) / 360.0) as f32;
    let blur = shutter > 0.0 && pos.per_frame.abs() > 1e-6;
    let wt = pos.w as f32;

    if p.e("view") == 1 {
        // The motion measured from the frame at the position to the next one, as lines.
        if let (Some(a), Some(b)) = (source(host, from, &pos, pos.k, w, h), source(host, from, &pos, pos.k + 1, w, h)) {
            let m = flowcache::flow(&flowcache::pyramid(&a.data, w, h), &flowcache::pyramid(&b.data, w, h), &s);
            majestic_core::par::copy(frame.pixels, &a.data);
            let scale = (finite_or(p.f("vectorScale"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
            vector_lines(frame.pixels, w, h, &m, scale);
        }
        return Ok(());
    }

    // The two frames around the position (only one when it is on a frame or Nearest is used).
    let (k, wt) = if method == Method::Nearest {
        (pos.k + i64::from(wt >= 0.5), 0.0)
    } else {
        (pos.k, wt)
    };
    let Some(mut a) = source(host, from, &pos, k, w, h) else {
        // Nothing there (outside the source): leave the frame as it is. With no frame even at
        // the current time this is an adjustment layer, which has none at other times.
        if from == From::Own && read(host, from, time).is_none() {
            return Err(Error::Message(NEEDS_SOURCE));
        }
        return Ok(());
    };
    let b = if wt > 0.0 || blur {
        source(host, from, &pos, k + 1, w, h)
    } else {
        None
    };
    // Nothing moves from one shot into the next: at a cut the nearer frame is shown whole.
    let cut = method == Method::Flow && b.as_ref().is_some_and(|b| cut::between(&a.data, &b.data, w, h));
    let (b, wt) = if cut {
        if wt >= 0.5 {
            // The first frame of the next shot, and the one after it for the motion blur.
            a = b.unwrap_or(a);
            let after = if blur { source(host, from, &pos, k + 2, w, h) } else { None };
            (after.filter(|n| !cut::between(&a.data, &n.data, w, h)), 0.0)
        } else {
            (None, 0.0)
        }
    } else {
        (b, wt)
    };
    let (pixels, motion) = match (&b, method) {
        (Some(b), Method::Flow) if wt > 0.0 => {
            let edges = (finite_or(p.f("emphasize"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
            let (px, m) = flow_between(&a, b, wt, &s, edges);
            (px, Some(m))
        }
        (Some(b), Method::Blend) if wt > 0.0 => {
            let px = majestic_core::par::map(a.data.len().min(b.data.len()), |i| {
                let (p, q) = (a.data[i], b.data[i]);
                [0, 1, 2, 3].map(|c| p[c] + (q[c] - p[c]) * wt)
            });
            (px, None)
        }
        // A whole source frame: the frame itself (copied only if the motion blur below still
        // needs it to track the motion).
        _ => (if blur { a.data.clone() } else { std::mem::take(&mut a.data) }, None),
    };
    let mut out = Image {
        width: w,
        height: h,
        data: pixels,
    };
    if blur {
        let m = match (motion, &b) {
            (Some(m), _) => Some(m),
            // No flow yet (a whole frame, or Nearest / Blend): the motion from A to the next
            // frame, or from the previous one to A at the source's last frame.
            (None, Some(b)) => {
                let (pa, pb) = (flowcache::pyramid(&a.data, w, h), flowcache::pyramid(&b.data, w, h));
                Some(flowcache::flow(&pa, &pb, &s).as_ref().clone())
            }
            (None, None) => source(host, from, &pos, k - 1, w, h).filter(|b| !cut::between(&a.data, &b.data, w, h)).map(|before| {
                let pb = flowcache::pyramid(&before.data, w, h);
                flowcache::flow(&pb, &flowcache::pyramid(&a.data, w, h), &s)
                    .as_ref()
                    .clone()
            }),
        };
        if let Some(m) = m {
            let ahead = m.scaled(pos.per_frame as f32);
            let behind = ahead.negated();
            let samples = finite_or(p.f("samples"), 16.0).round().clamp(2.0, 64.0) as usize;
            out.data = flow::path_blur(&out, &ahead, &behind, shutter, samples, Edge::Repeat);
        }
    }
    if out.data.len() == frame.pixels.len() {
        majestic_core::par::copy(frame.pixels, &out.data);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
