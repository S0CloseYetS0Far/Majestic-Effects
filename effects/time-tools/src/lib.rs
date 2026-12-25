//! # M_TimeTools
//!
//! Effects made from other frames of the layer (native helper only: they ask EffectCraft for
//! the layer at other times, which only a helper can):
//!
//! * **Trails**: *Echoes* earlier frames, *Echo Step* frames apart, each *Decay* % weaker than
//!   the one before, combined with the current frame: **Add** (light streaks), **Maximum** (the
//!   brightest of each), **Behind** (the echoes under the current frame) or **Blend** (a weighted
//!   average: a soft motion smear).
//! * **RGB Time Offset**: red, green and blue each from its own frame (*Red / Green / Blue
//!   Offset*, in frames, + later, − earlier): moving things split into colours.
//! * **Freeze Frame**: the frame at *Freeze At* (seconds of layer time), held.
//! * **Reverse**: the layer played backwards between its first and last frame.
//! * **Time Average**: the mean of *Frames* frames centred on this one: moving things blur or
//!   vanish, still things stay (ghostly crowds, long exposures).
//! * **Time Displace**: each pixel shows a frame up to *Max Frames* back, chosen by its
//!   brightness or its position (top to bottom, left to right: the slit-scan "time slice").
//!
//! * Trails: *Diffuse* (1.20.0) blurs each echo more the older it is (echo k by k × Diffuse px):
//!   trails that dissolve into haze.
//! * **Jitter Frames** (1.20.0): every *Jitter Changes / s*, the layer jumps to a random frame
//!   up to *Jitter Range* frames before or after: stuttering, nervous time.
//! * **Pixel Mosh** (1.20.0): datamosh. Every *Mosh Every* frames a clean frame is kept; in
//!   between, that frame's pixels are pushed along the current motion (optical flow from the
//!   previous frame, averaged over *Mosh Block* px blocks like a codec's motion vectors), more
//!   with every frame since: the picture smears and bleeds the way corrupted video does.
//!
//! * Trails also tint and hue-shift each echo, colour and fade the current frame, scatter the
//!   echoes and offer Screen, In Front and Minimum.
//! * Freeze Frame with *Hold Frames* holds every frame that long instead: a lower frame rate.
//! * Time Displace with *Black / White Shift* picks the frames for dark and bright (either way
//!   in time, from the current or the first frame), can blend between frames, and cuts the
//!   picture into *Slices* each a few frames later than the last.
//!
//! At most 32 frames are read per render. *Mix* blends with the current frame.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::LUMA_709;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Trails", "RGB Time Offset", "Freeze Frame", "Reverse", "Time Average", "Time Displace", "Jitter Frames", "Pixel Mosh"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Time Effect", MODES, 0),
    slider("echoes", "Echoes", 5.0, 1.0, 31.0, 1.0, 16.0, 0),
    slider("step", "Echo Step (frames)", 2.0, 1.0, 60.0, 1.0, 10.0, 0),
    slider("decay", "Decay %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("echoBlend", "Echo Blend", &["Add", "Maximum", "Behind", "Blend", "Screen", "In Front", "Minimum"], 2),
    slider("redOffset", "Red Offset (frames)", -4.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("greenOffset", "Green Offset (frames)", 0.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("blueOffset", "Blue Offset (frames)", 4.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("freezeAt", "Freeze At (seconds)", 0.0, -100_000.0, 100_000.0, 0.0, 60.0, 3),
    slider("frames", "Frames (Average)", 9.0, 2.0, 31.0, 2.0, 31.0, 0),
    slider("maxFrames", "Max Frames (Displace)", 15.0, 1.0, 31.0, 1.0, 31.0, 0),
    popup("displaceBy", "Displace By", &["Brightness", "Top to Bottom", "Left to Right", "Slices"], 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // 1.20.0
    slider("diffuse", "Diffuse (Trails)", 0.0, 0.0, 200.0, 0.0, 20.0, 1),
    slider("jitterRange", "Jitter Range (frames)", 3.0, 1.0, 60.0, 1.0, 15.0, 0),
    slider("jitterRate", "Jitter Changes / s", 12.0, 0.1, 120.0, 1.0, 30.0, 1),
    slider("moshEvery", "Mosh Every (frames)", 24.0, 2.0, 600.0, 2.0, 120.0, 0),
    slider("moshBlock", "Mosh Block", 16.0, 2.0, 256.0, 4.0, 64.0, 0),
    slider("moshAmount", "Mosh Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    // Added after 1.20.0. Trails:
    color("echoColor", "Echo Color (per echo)", [1.0, 1.0, 1.0, 1.0]),
    slider("echoHue", "Echo Hue Shift (per echo)", 0.0, -3600.0, 3600.0, -180.0, 180.0, 1),
    color("newColor", "New Frame Color", [1.0, 1.0, 1.0, 1.0]),
    slider("newOpacity", "New Frame Opacity %", 100.0, 0.0, 1000.0, 0.0, 100.0, 0),
    slider("scatter", "Scatter (per echo)", 0.0, 0.0, 500.0, 0.0, 20.0, 1),
    slider("amountX", "Diffuse and Scatter X %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("amountY", "Diffuse and Scatter Y %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("brightness", "Brightness % (Trails, Average)", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    // Freeze Frame
    slider("hold", "Hold Frames (Freeze, 0 = off)", 0.0, 0.0, 600.0, 0.0, 30.0, 0),
    slider("holdStart", "Hold Start Frame", 0.0, 0.0, 1_000_000.0, 0.0, 300.0, 0),
    // Time Displace
    slider("blackShift", "Black Shift (frames)", 0.0, -600.0, 600.0, -30.0, 30.0, 0),
    slider("whiteShift", "White Shift (frames)", 0.0, -600.0, 600.0, -30.0, 30.0, 0),
    popup("shiftFrom", "Shift From", &["Current Frame", "First Frame"], 0),
    checkbox("interpolate", "Interpolate Frames (Displace)", false),
    angle("sliceDirection", "Slice Direction", 90.0),
    slider("sliceCount", "Slice Count", 12.0, 1.0, 1000.0, 2.0, 100.0, 0),
    slider("sliceOffset", "Slice Offset (frames)", 1.0, -60.0, 60.0, -10.0, 10.0, 0),
    // Pixel Mosh
    slider("moshVary", "Mosh Vary Interval %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("moshBlockY", "Mosh Block Height (0 = square)", 0.0, 0.0, 256.0, 0.0, 64.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.timetools",
    name: "M_TimeTools",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Trails and echoes, RGB time offset, freeze frame, reverse, time average and time displace (slit-scan). Native helper only.",
    params: PARAMS,
};

/// Frames at most read per render.
pub const MAX_READS: usize = 32;

fn luma(p: &Px) -> f32 {
    if p[3] <= 1e-6 {
        return 0.0;
    }
    (LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]) / p[3]
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 || !time.is_finite() {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let n = w * h;
    let range = host.frame_range();
    let mut get = |t: f64| host.frame_at(t).filter(|v| v.len() == n);
    let count = |id: &str, fb: f64, hi: f64| fin(p.f(id), fb).clamp(1.0, hi).round() as usize;
    let cur: &[Px] = frame.pixels;
    let out: Vec<Px> = match p.e("mode").min(MODES.len() - 1) {
        6 => {
            let range = fin(p.f("jitterRange"), 3.0).clamp(1.0, 60.0).round() as i64;
            let rate = fin(p.f("jitterRate"), 12.0).clamp(0.1, 120.0);
            let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
            let slot = (time * rate).floor() as i64 as u32;
            let r = majestic_core::noise::unit(majestic_core::noise::hash2(slot, 0x717e, seed));
            let off = (r * (2 * range + 1) as f32).floor() as i64 - range;
            if off == 0 {
                return Ok(());
            }
            match get(time + off as f64 / fps) {
                Some(f) => f,
                None => return Ok(()),
            }
        }
        7 => {
            let every = fin(p.f("moshEvery"), 24.0).clamp(2.0, 600.0).round();
            let now = (time * fps + 1e-6).floor();
            let vary = fin(p.f("moshVary"), 0.0).clamp(0.0, 100.0) / 100.0;
            let k = if vary > 0.0 {
                // Each interval's clean frame comes late by a random part of it.
                let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
                let anchor = |j: f64| j * every + (f64::from(majestic_core::noise::unit(majestic_core::noise::hash2(j as i64 as u32, 0x305a, seed))) * vary * (every - 1.0)).floor();
                let j = (now / every).floor();
                now - if anchor(j) <= now { anchor(j) } else { anchor(j - 1.0) }
            } else {
                now.rem_euclid(every)
            };
            if k < 0.5 {
                return Ok(());
            }
            let (Some(anchor), Some(prev)) = (get(time - k / fps), get(time - 1.0 / fps)) else { return Ok(()) };
            // Motion into this frame: cur(p) came from prev(p + d).
            let flow = majestic_core::flow::Pair::new(&prev, cur, w, h).flow(&majestic_core::flow::Settings::default(), true);
            let b = fin(p.f("moshBlock"), 16.0).clamp(2.0, 256.0) as usize;
            let tall = fin(p.f("moshBlockY"), 0.0).clamp(0.0, 256.0) as usize;
            let c = if tall == 0 { b } else { tall.max(2) };
            let (bw, bh) = (w.div_ceil(b), h.div_ceil(c));
            let mut blocks = vec![[0.0f32; 3]; bw * bh];
            // One band per row of blocks: each block still adds its pixels in picture order.
            par::rows(&mut blocks, bw, |by0, band| {
                let end = ((by0 + band.len() / bw) * c).min(h) * w;
                for i in by0 * c * w..end {
                    let (q, d) = (&mut band[(i / w / c - by0) * bw + (i % w) / b], flow.d[i]);
                    q[0] += d[0];
                    q[1] += d[1];
                    q[2] += 1.0;
                }
            });
            let amt = (fin(p.f("moshAmount"), 100.0).clamp(0.0, 400.0) / 100.0) as f32 * k as f32;
            let src = majestic_core::sample::Padded::of(w, h, &anchor, majestic_core::sample::Edge::Repeat);
            par::map(n, |i| {
                let q = blocks[(i / w / c) * bw + (i % w) / b];
                let (dx, dy) = (q[0] / q[2].max(1.0), q[1] / q[2].max(1.0));
                src.at((i % w) as f32 + 0.5 + dx * amt, (i / w) as f32 + 0.5 + dy * amt)
            })
        }
        0 => {
            let echoes = count("echoes", 5.0, (MAX_READS - 1) as f64);
            let step = count("step", 2.0, 60.0) as f64;
            let keep = (1.0 - fin(p.f("decay"), 30.0).clamp(0.0, 100.0) / 100.0) as f32;
            let blend = p.e("echoBlend");
            let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
            let xy = ["amountX", "amountY"].map(|id| fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0);
            let diffuse = fin(p.f("diffuse"), 0.0).clamp(0.0, 200.0) * sc;
            let scatter = (fin(p.f("scatter"), 0.0).clamp(0.0, 500.0) * sc) as f32;
            let tint = p.color("echoColor");
            let hue = fin(p.f("echoHue"), 0.0).clamp(-3600.0, 3600.0);
            let new_color = p.color("newColor");
            let new_opacity = (fin(p.f("newOpacity"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
            let gain = (fin(p.f("brightness"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
            let mut acc = vec![if blend == 6 { [f32::MAX; 4] } else { [0.0f32; 4] }; n];
            let mut total = 0.0f32;
            let mut wt = 1.0f32;
            let mut seen = 0;
            for k in 1..=echoes {
                wt *= keep;
                if wt <= 1e-4 {
                    break;
                }
                let Some(mut f) = get(time - k as f64 * step / fps) else { continue };
                if diffuse * xy[0].max(xy[1]) > 0.05 {
                    let mut img = majestic_core::Image::from_pixels(w, h, &f);
                    let sg = diffuse * k as f64;
                    majestic_core::blur::gaussian(&mut img, sg * xy[0], sg * xy[1]);
                    f = img.data;
                }
                if scatter > 0.0 {
                    let (rx, ry) = (scatter * k as f32 * xy[0] as f32, scatter * k as f32 * xy[1] as f32);
                    f = par::map(n, |i| {
                        let hh = majestic_core::noise::hash2(i as u32, k as u32, 0x5ca7);
                        let x = (i % w) as f32 + (majestic_core::noise::unit(hh) - 0.5) * 2.0 * rx;
                        let y = (i / w) as f32 + (majestic_core::noise::unit(majestic_core::noise::hash32(hh)) - 0.5) * 2.0 * ry;
                        let at = |v: f32, len: usize| (v.round().max(0.0) as usize).min(len - 1);
                        f[at(y, h) * w + at(x, w)]
                    });
                }
                let col = [0, 1, 2].map(|c| tint[c].max(0.0).powi(k as i32));
                if col != [1.0; 3] || hue != 0.0 {
                    let m = majestic_core::finish::hue_sat(hue * k as f64, 1.0);
                    par::each(&mut f, |_, q| {
                        let rgb = if hue != 0.0 { [0, 1, 2].map(|c| (m[c][0] * q[0] + m[c][1] * q[1] + m[c][2] * q[2]).max(0.0)) } else { [q[0], q[1], q[2]] };
                        *q = [rgb[0] * col[0], rgb[1] * col[1], rgb[2] * col[2], q[3]];
                    });
                }
                seen += 1;
                total += wt;
                par::each(&mut acc, |i, a| {
                    let q = f[i].map(|v| v * wt);
                    *a = match blend {
                        1 => [0, 1, 2, 3].map(|c| a[c].max(q[c])),
                        4 => [0, 1, 2, 3].map(|c| a[c] + q[c] - a[c] * q[c].min(1.0)),
                        // In Front: nearer echoes over farther ones.
                        5 => [0, 1, 2, 3].map(|c| a[c] + q[c] * (1.0 - a[3]).max(0.0)),
                        6 => [0, 1, 2, 3].map(|c| a[c].min(q[c])),
                        _ => [0, 1, 2, 3].map(|c| a[c] + q[c]),
                    };
                });
            }
            if seen == 0 {
                return Ok(());
            }
            par::map(n, |i| {
                let (mut o, a) = (cur[i], acc[i]);
                for c in 0..3 {
                    o[c] *= new_color[c].max(0.0) * new_opacity;
                }
                o[3] = (o[3] * new_opacity).min(1.0);
                let mut px = match blend {
                    0 => [o[0] + a[0], o[1] + a[1], o[2] + a[2], (o[3] + a[3]).min(1.0)],
                    1 => [o[0].max(a[0]), o[1].max(a[1]), o[2].max(a[2]), o[3].max(a[3])],
                    3 => {
                        let t = 1.0 + total;
                        [0, 1, 2, 3].map(|c| (o[c] + a[c]) / t)
                    }
                    4 => [0, 1, 2, 3].map(|c| o[c] + a[c] - o[c] * a[c].min(1.0)),
                    5 => [0, 1, 2, 3].map(|c| a[c] + o[c] * (1.0 - a[3]).max(0.0)),
                    6 => [0, 1, 2, 3].map(|c| o[c].min(a[c])),
                    _ => {
                        // Echoes behind: their weighted average, under the current frame.
                        let e = a.map(|v| (v / total.max(1e-6)).max(0.0));
                        let k = 1.0 - o[3];
                        [0, 1, 2, 3].map(|c| o[c] + e[c] * k * keep.max(0.25))
                    }
                };
                for c in 0..3 {
                    px[c] *= gain;
                }
                px
            })
        }
        1 => {
            let off = ["redOffset", "greenOffset", "blueOffset"].map(|id| fin(p.f(id), 0.0).clamp(-60.0, 60.0).round());
            let frames: Vec<Option<Vec<Px>>> = off.iter().map(|o| if *o == 0.0 { None } else { get(time + o / fps) }).collect();
            par::map(n, |i| {
                let o = &cur[i];
                let mut px = *o;
                let mut a = 0.0f32;
                for c in 0..3 {
                    let src = frames[c].as_ref().and_then(|f| f.get(i)).unwrap_or(o);
                    px[c] = src[c];
                    a = a.max(src[3]);
                }
                px[3] = a;
                px
            })
        }
        2 => {
            let hold = fin(p.f("hold"), 0.0).clamp(0.0, 600.0).round();
            let at = if hold >= 1.0 {
                // Each frame held for `hold` frames, counting from Hold Start.
                let start = fin(p.f("holdStart"), 0.0).clamp(0.0, 1e6).round();
                let now = (time * fps + 1e-6).floor();
                if now < start {
                    return Ok(());
                }
                (start + ((now - start) / hold).floor() * hold) / fps
            } else {
                fin(p.f("freezeAt"), 0.0)
            };
            match get(at) {
                Some(f) => f,
                None => return Ok(()),
            }
        }
        3 => {
            let Some((start, end)) = range else { return Ok(()) };
            let t = (start + end - 1.0 / fps - time).clamp(start, end);
            match get(t) {
                Some(f) => f,
                None => return Ok(()),
            }
        }
        4 => {
            let frames = count("frames", 9.0, (MAX_READS - 1) as f64);
            let half = frames as f64 / 2.0;
            let mut acc = vec![[0.0f32; 4]; n];
            let mut got = 0.0f32;
            for k in 0..frames {
                let dt = (k as f64 - half + 0.5).round();
                let other = if dt == 0.0 { None } else { get(time + dt / fps) };
                let Some(f) = (if dt == 0.0 { Some(cur) } else { other.as_deref() }) else { continue };
                got += 1.0;
                par::each(&mut acc, |i, a| {
                    for c in 0..4 {
                        a[c] += f[i][c];
                    }
                });
            }
            if got <= 1.0 {
                return Ok(());
            }
            let gain = (fin(p.f("brightness"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32 / got;
            let one = 1.0 / got;
            par::map(n, |i| {
                let a = acc[i];
                [a[0] * gain, a[1] * gain, a[2] * gain, a[3] * one]
            })
        }
        _ if p.e("displaceBy") == 3
            || p.b("interpolate")
            || p.e("shiftFrom") == 1
            || fin(p.f("blackShift"), 0.0) != 0.0
            || fin(p.f("whiteShift"), 0.0) != 0.0 =>
        {
            let by = p.e("displaceBy");
            let max = count("maxFrames", 15.0, (MAX_READS - 1) as f64) as f32;
            let shift = |id: &str| fin(p.f(id), 0.0).clamp(-600.0, 600.0).round() as f32;
            let (black, mut white) = (shift("blackShift"), shift("whiteShift"));
            if black == 0.0 && white == 0.0 {
                white = -max;
            }
            let slices = fin(p.f("sliceCount"), 12.0).clamp(1.0, 1000.0).round() as f32;
            let each = fin(p.f("sliceOffset"), 1.0).clamp(-60.0, 60.0).round() as f32;
            let a = fin(p.f("sliceDirection"), 90.0).to_radians();
            let (dx, dy) = (a.sin() as f32, -a.cos() as f32);
            // The frame's extent along the slice direction.
            let span = (dx.abs() * w as f32 + dy.abs() * h as f32).max(1.0);
            let low = (dx.min(0.0) * w as f32) + (dy.min(0.0) * h as f32);
            let (lo, hi) = if by == 3 {
                let far = -each * (slices - 1.0);
                (far.min(0.0), far.max(0.0))
            } else {
                (black.min(white), black.max(white))
            };
            // Every frame between the two ends, or every few when there are too many.
            let stride = ((hi - lo) / (MAX_READS - 2) as f32).ceil().max(1.0);
            let reads = ((hi - lo) / stride).ceil() as usize + 1;
            let origin = if p.e("shiftFrom") == 1 { range.map_or(0.0, |r| r.0) } else { time };
            let frames: Vec<Option<Vec<Px>>> = (0..reads)
                .map(|j| {
                    let t = origin + f64::from((lo + j as f32 * stride).min(hi)) / fps;
                    if (t - time).abs() < 1e-9 { Some(par::to_vec(cur)) } else { get(t) }
                })
                .collect();
            let interp = p.b("interpolate");
            par::map(n, |i| {
                let o = &cur[i];
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let s = match by {
                    3 => {
                        let along = ((x * dx + y * dy - low) / span).clamp(0.0, 0.999_999);
                        -(along * slices).floor() * each
                    }
                    _ => {
                        let v = match by {
                            1 => (i / w) as f32 / (h.max(2) - 1) as f32,
                            2 => (i % w) as f32 / (w.max(2) - 1) as f32,
                            _ => luma(o).clamp(0.0, 1.0),
                        };
                        black + (white - black) * v
                    }
                };
                let at = ((s - lo) / stride).clamp(0.0, (reads - 1) as f32);
                let read = |j: usize| frames.get(j).and_then(|f| f.as_ref()).and_then(|f| f.get(i)).copied().unwrap_or(*o);
                if interp {
                    let j = at.floor();
                    let (a, b, t) = (read(j as usize), read((j as usize + 1).min(reads - 1)), at - j);
                    [0, 1, 2, 3].map(|c| a[c] + (b[c] - a[c]) * t)
                } else {
                    read(at.round() as usize)
                }
            })
        }
        _ => {
            let max = count("maxFrames", 15.0, (MAX_READS - 1) as f64);
            let mut frames: Vec<Option<Vec<Px>>> = vec![Some(par::to_vec(cur))];
            for k in 1..=max {
                frames.push(get(time - k as f64 / fps));
            }
            let by = p.e("displaceBy");
            par::map(n, |i| {
                let o = &cur[i];
                let v = match by {
                    1 => (i / w) as f32 / (h.max(2) - 1) as f32,
                    2 => (i % w) as f32 / (w.max(2) - 1) as f32,
                    _ => luma(o).clamp(0.0, 1.0),
                };
                let k = (v * max as f32).round() as usize;
                // The nearest frame there is, going back towards the current one.
                (0..=k.min(max)).rev().find_map(|j| frames.get(j).and_then(|f| f.as_ref()).and_then(|f| f.get(i)).copied()).unwrap_or(*o)
            })
        }
    };
    par::each(frame.pixels, |i, px| {
        let (o, q) = (*px, out[i]);
        for c in 0..4 {
            let v = o[c] + (q[c] - o[c]) * mix;
            px[c] = if v.is_finite() { v } else { 0.0 };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
