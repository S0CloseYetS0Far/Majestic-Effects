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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const MODES: &[&str] = &["Trails", "RGB Time Offset", "Freeze Frame", "Reverse", "Time Average", "Time Displace", "Jitter Frames", "Pixel Mosh"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Time Effect", MODES, 0),
    slider("echoes", "Echoes", 5.0, 1.0, 31.0, 1.0, 16.0, 0),
    slider("step", "Echo Step (frames)", 2.0, 1.0, 60.0, 1.0, 10.0, 0),
    slider("decay", "Decay %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("echoBlend", "Echo Blend", &["Add", "Maximum", "Behind", "Blend"], 2),
    slider("redOffset", "Red Offset (frames)", -4.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("greenOffset", "Green Offset (frames)", 0.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("blueOffset", "Blue Offset (frames)", 4.0, -60.0, 60.0, -15.0, 15.0, 0),
    slider("freezeAt", "Freeze At (seconds)", 0.0, -100_000.0, 100_000.0, 0.0, 60.0, 3),
    slider("frames", "Frames (Average)", 9.0, 2.0, 31.0, 2.0, 31.0, 0),
    slider("maxFrames", "Max Frames (Displace)", 15.0, 1.0, 31.0, 1.0, 31.0, 0),
    popup("displaceBy", "Displace By", &["Brightness", "Top to Bottom", "Left to Right"], 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // 1.20.0
    slider("diffuse", "Diffuse (Trails)", 0.0, 0.0, 200.0, 0.0, 20.0, 1),
    slider("jitterRange", "Jitter Range (frames)", 3.0, 1.0, 60.0, 1.0, 15.0, 0),
    slider("jitterRate", "Jitter Changes / s", 12.0, 0.1, 120.0, 1.0, 30.0, 1),
    slider("moshEvery", "Mosh Every (frames)", 24.0, 2.0, 600.0, 2.0, 120.0, 0),
    slider("moshBlock", "Mosh Block", 16.0, 2.0, 256.0, 4.0, 64.0, 0),
    slider("moshAmount", "Mosh Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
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
    let cur: Vec<Px> = frame.pixels.to_vec();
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
            let k = (time * fps + 1e-6).floor().rem_euclid(every);
            if k < 0.5 {
                return Ok(());
            }
            let (Some(anchor), Some(prev)) = (get(time - k / fps), get(time - 1.0 / fps)) else { return Ok(()) };
            // Motion into this frame: cur(p) came from prev(p + d).
            let flow = majestic_core::flow::Pair::new(&prev, &cur, w, h).flow(&majestic_core::flow::Settings::default(), true);
            let b = fin(p.f("moshBlock"), 16.0).clamp(2.0, 256.0) as usize;
            let (bw, bh) = (w.div_ceil(b), h.div_ceil(b));
            let mut blocks = vec![[0.0f32; 3]; bw * bh];
            for (i, d) in flow.d.iter().enumerate() {
                let q = &mut blocks[(i / w / b) * bw + (i % w) / b];
                q[0] += d[0];
                q[1] += d[1];
                q[2] += 1.0;
            }
            let amt = (fin(p.f("moshAmount"), 100.0).clamp(0.0, 400.0) / 100.0) as f32 * k as f32;
            let src = majestic_core::sample::Padded::new(&majestic_core::Image::from_pixels(w, h, &anchor), majestic_core::sample::Edge::Repeat);
            (0..n)
                .map(|i| {
                    let q = blocks[(i / w / b) * bw + (i % w) / b];
                    let (dx, dy) = (q[0] / q[2].max(1.0), q[1] / q[2].max(1.0));
                    src.at((i % w) as f32 + 0.5 + dx * amt, (i / w) as f32 + 0.5 + dy * amt)
                })
                .collect()
        }
        0 => {
            let echoes = count("echoes", 5.0, (MAX_READS - 1) as f64);
            let step = count("step", 2.0, 60.0) as f64;
            let keep = (1.0 - fin(p.f("decay"), 30.0).clamp(0.0, 100.0) / 100.0) as f32;
            let blend = p.e("echoBlend");
            let diffuse = fin(p.f("diffuse"), 0.0).clamp(0.0, 200.0) * if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
            let mut acc = vec![[0.0f32; 4]; n];
            let mut total = 0.0f32;
            let mut wt = 1.0f32;
            let mut seen = 0;
            for k in 1..=echoes {
                wt *= keep;
                if wt <= 1e-4 {
                    break;
                }
                let Some(mut f) = get(time - k as f64 * step / fps) else { continue };
                if diffuse > 0.05 {
                    let mut img = majestic_core::Image::from_pixels(w, h, &f);
                    let sg = diffuse * k as f64;
                    majestic_core::blur::gaussian(&mut img, sg, sg);
                    f = img.data;
                }
                seen += 1;
                total += wt;
                for (a, q) in acc.iter_mut().zip(&f) {
                    for c in 0..4 {
                        a[c] = if blend == 1 { a[c].max(q[c] * wt) } else { a[c] + q[c] * wt };
                    }
                }
            }
            if seen == 0 {
                return Ok(());
            }
            cur.iter()
                .zip(&acc)
                .map(|(o, a)| match blend {
                    0 => [o[0] + a[0], o[1] + a[1], o[2] + a[2], (o[3] + a[3]).min(1.0)],
                    1 => [o[0].max(a[0]), o[1].max(a[1]), o[2].max(a[2]), o[3].max(a[3])],
                    3 => {
                        let t = 1.0 + total;
                        [0, 1, 2, 3].map(|c| (o[c] + a[c]) / t)
                    }
                    _ => {
                        // Echoes behind: their weighted average, under the current frame.
                        let e = a.map(|v| (v / total.max(1e-6)).max(0.0));
                        let k = 1.0 - o[3];
                        [0, 1, 2, 3].map(|c| o[c] + e[c] * k * keep.max(0.25))
                    }
                })
                .collect()
        }
        1 => {
            let off = ["redOffset", "greenOffset", "blueOffset"].map(|id| fin(p.f(id), 0.0).clamp(-60.0, 60.0).round());
            let frames: Vec<Option<Vec<Px>>> = off.iter().map(|o| if *o == 0.0 { None } else { get(time + o / fps) }).collect();
            cur.iter()
                .enumerate()
                .map(|(i, o)| {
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
                .collect()
        }
        2 => match get(fin(p.f("freezeAt"), 0.0)) {
            Some(f) => f,
            None => return Ok(()),
        },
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
                let f = if dt == 0.0 { Some(cur.clone()) } else { get(time + dt / fps) };
                let Some(f) = f else { continue };
                got += 1.0;
                for (a, q) in acc.iter_mut().zip(&f) {
                    for c in 0..4 {
                        a[c] += q[c];
                    }
                }
            }
            if got <= 1.0 {
                return Ok(());
            }
            acc.iter().map(|a| a.map(|v| v / got)).collect()
        }
        _ => {
            let max = count("maxFrames", 15.0, (MAX_READS - 1) as f64);
            let mut frames: Vec<Option<Vec<Px>>> = vec![Some(cur.clone())];
            for k in 1..=max {
                frames.push(get(time - k as f64 / fps));
            }
            let by = p.e("displaceBy");
            cur.iter()
                .enumerate()
                .map(|(i, o)| {
                    let v = match by {
                        1 => (i / w) as f32 / (h.max(2) - 1) as f32,
                        2 => (i % w) as f32 / (w.max(2) - 1) as f32,
                        _ => luma(o).clamp(0.0, 1.0),
                    };
                    let k = (v * max as f32).round() as usize;
                    // The nearest frame there is, going back towards the current one.
                    (0..=k.min(max)).rev().find_map(|j| frames.get(j).and_then(|f| f.as_ref()).and_then(|f| f.get(i)).copied()).unwrap_or(*o)
                })
                .collect()
        }
    };
    for ((px, o), q) in frame.pixels.iter_mut().zip(&cur).zip(&out) {
        for c in 0..4 {
            let v = o[c] + (q[c] - o[c]) * mix;
            px[c] = if v.is_finite() { v } else { 0.0 };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
