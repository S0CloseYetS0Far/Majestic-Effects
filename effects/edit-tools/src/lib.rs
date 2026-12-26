//! # M_EditTools
//!
//! Editing effects that read the layer at other times (native helper only):
//!
//! * **Random Edits**: the clip cut into *Segment* frame pieces, each playing from a random
//!   point within *Range* seconds (seeded): an instant jump-cut edit.
//! * **Reverse Edits**: each *Segment* piece plays backwards.
//! * **Repair Frames**: a frame that differs from both neighbours by more than *Threshold* %
//!   while the neighbours agree (a flash frame, a dropout, a damaged frame) is replaced by the
//!   average of its neighbours.
//! * **Motion Detect**: the difference from the previous frame times *Gain*, as a white matte
//!   or highlighted over the picture.
//! * **Cut To Dissolve**: a hard cut found within *Frames* of this one (the brightness of
//!   consecutive frames jumps by more than *Threshold* %) is turned into a dissolve *Frames*
//!   long.
//! * **Field Remove**: interlacing removed: the lines of one field (*Field*) are kept and the
//!   others rebuilt from the lines above and below; *Both* keeps every line and rebuilds only
//!   where the fields comb (something moved between them).
//!
//! Also: *Edits Start* and *Reverse All* for the edits; a *First Bad Frame* and count to repair
//! by hand, by cross fade or following the motion; motion detect with a delay, brighter or
//! darker only, in colour and composited over the picture; a given *Cut Frame*, easing and
//! gamma for the dissolve.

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
use majestic_core::noise::{hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px, par};
use std::rc::Rc;

pub const MODES: &[&str] = &["Random Edits", "Reverse Edits", "Repair Frames", "Motion Detect", "Cut To Dissolve", "Field Remove"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Edit", MODES, 0),
    slider("segment", "Segment (frames)", 5.0, 1.0, 600.0, 1.0, 60.0, 0),
    slider("range", "Range (seconds)", 4.0, 0.0, 3600.0, 0.0, 30.0, 2),
    slider("threshold", "Threshold %", 12.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("frames", "Frames (Dissolve)", 6.0, 2.0, 120.0, 2.0, 48.0, 0),
    slider("gain", "Gain %", 100.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    popup("motionOutput", "Motion Output", &["Matte", "Highlight", "Multiply", "Add", "Screen", "Difference", "Overlay", "Subtract"], 0),
    popup("field", "Field", &["Upper (even lines)", "Lower (odd lines)", "Both (rebuild moving areas)"], 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("editsStart", "Edits Start Frame", 0.0, -1_000_000.0, 1_000_000.0, 0.0, 300.0, 0),
    checkbox("reverseAll", "Reverse All (Reverse Edits)", false),
    slider("badFrame", "First Bad Frame (0 = find)", 0.0, 0.0, 1_000_000.0, 0.0, 300.0, 0),
    slider("badCount", "Bad Frame Count", 1.0, 1.0, 30.0, 1.0, 10.0, 0),
    popup("repairWith", "Repair With", &["Cross Fade", "Motion"], 0),
    slider("delay", "Delay Frames (Motion)", 1.0, -600.0, 600.0, -12.0, 12.0, 0),
    popup("motionKind", "Motion", &["All", "Brighter", "Darker"], 0),
    slider("motionSat", "Motion Color %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("motionOffset", "Motion Offset Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("cutFrame", "Cut Frame (0 = find)", 0.0, 0.0, 1_000_000.0, 0.0, 300.0, 0),
    slider("ease", "Slow In and Out", 2.0, 0.1, 10.0, 0.5, 4.0, 2),
    slider("gamma", "Dissolve Gamma", 1.0, 0.1, 10.0, 0.5, 3.0, 2),
    slider("combThreshold", "Moving Threshold % (Field Both)", 5.0, 0.0, 100.0, 0.0, 30.0, 1),
    popup("fieldSpeed", "Field Speed", &["Same Speed", "Half Speed (a frame per field)"], 0),
    popup("fieldOrder", "Field Order (Half Speed)", &["Lower First", "Upper First"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.edittools",
    name: "M_EditTools",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Random and reverse edits, frame repair, motion detect, cut-to-dissolve and field removal. Native helper only.",
    params: PARAMS,
};

fn luma(p: &Px) -> f32 {
    LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]
}

/// Mean absolute brightness difference of two frames, on every 4th pixel each way.
pub fn diff(a: &[Px], b: &[Px], w: usize) -> f32 {
    let (mut s, mut n) = (0.0f64, 0.0f64);
    let h = a.len() / w.max(1);
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            if let (Some(p), Some(q)) = (a.get(y * w + x), b.get(y * w + x)) {
                s += f64::from((luma(p) - luma(q)).abs());
                n += 1.0;
            }
        }
    }
    (s / n.max(1.0)) as f32
}

/// The frame `t` of the way from `a` to `b`, following the motion between them.
fn moved(a: &[Px], b: &[Px], t: f32, w: usize, h: usize) -> Vec<Px> {
    if majestic_core::cut::between(a, b, w, h) {
        return par::to_vec(if t < 0.5 { a } else { b }); // nothing moves across a scene cut
    }
    let settings = majestic_core::flow::Settings::default();
    // Motion from b back to a: b(p) came from a(p + d).
    let flow = majestic_core::flow::Pair::new(a, b, w, h).flow(&settings, true);
    let sa = majestic_core::sample::Padded::of(w, h, a, majestic_core::sample::Edge::Repeat);
    let sb = majestic_core::sample::Padded::of(w, h, b, majestic_core::sample::Edge::Repeat);
    par::map(w * h, |i| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let d = flow.d.get(i).copied().unwrap_or([0.0, 0.0]);
        let p = sa.at(x + d[0] * (1.0 - t), y + d[1] * (1.0 - t));
        let q = sb.at(x - d[0] * t, y - d[1] * t);
        [0, 1, 2, 3].map(|c| p[c] + (q[c] - p[c]) * t)
    })
}

/// The even (or odd) lines of `src` kept, the others rebuilt from the lines above and below.
fn one_field(src: &[Px], w: usize, h: usize, keep_even: bool) -> Vec<Px> {
    par::map(w * h, |i| {
        let (x, y) = (i % w, i / w);
        if (y % 2 == 0) == keep_even || h < 2 {
            return src[i];
        }
        let up = if y > 0 { src[(y - 1) * w + x] } else { src[(y + 1).min(h - 1) * w + x] };
        let dn = if y + 1 < h { src[(y + 1) * w + x] } else { up };
        [0, 1, 2, 3].map(|c| (up[c] + dn[c]) / 2.0)
    })
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 || !time.is_finite() {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let n = w * h;
    let range = host.frame_range();
    let mut get = |t: f64| host.frame_at(t).filter(|v| v.len() == n);
    let thr = (fin(p.f("threshold"), 12.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seg = fin(p.f("segment"), 5.0).clamp(1.0, 600.0).round() / fps;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let origin = range.map_or(0.0, |r| r.0);
    // Segments count from Edits Start.
    let edits = fin(p.f("editsStart"), 0.0).clamp(-1e6, 1e6).round() / fps;
    let out: Option<Vec<Px>> = match p.e("mode").min(MODES.len() - 1) {
        0 => {
            let k = ((time - edits) / seg + 1e-9).floor();
            let start = edits + k * seg;
            let span = fin(p.f("range"), 4.0).clamp(0.0, 3600.0);
            let jump = (f64::from(unit(hash2(k as i64 as u32, 0xed17, seed))) - 0.5) * 2.0 * span;
            let mut t = start + jump + (time - start);
            if let Some((a, b)) = range {
                t = t.clamp(a, (b - 1.0 / fps).max(a));
            }
            get(t)
        }
        1 => match range {
            // The whole clip backwards.
            Some((a, b)) if p.b("reverseAll") => get((a + b - 1.0 / fps - time).clamp(a, b)),
            _ => {
                let k = ((time - edits) / seg + 1e-9).floor();
                let start = edits + k * seg;
                get(start + (seg - 1.0 / fps) - (time - start))
            }
        },
        2 if fin(p.f("badFrame"), 0.0).round() >= 1.0 => {
            let first = fin(p.f("badFrame"), 0.0).clamp(1.0, 1e6).round();
            let count = fin(p.f("badCount"), 1.0).clamp(1.0, 30.0).round();
            let at = ((time - origin) * fps + 1e-6).floor() - first;
            if at < 0.0 || at >= count {
                None
            } else {
                // Rebuilt between the last good frame and the next one.
                let (a, b) = (get(origin + (first - 1.0) / fps), get(origin + (first + count) / fps));
                let t = ((at + 1.0) / (count + 1.0)) as f32;
                match (a, b) {
                    (Some(a), Some(b)) if p.e("repairWith") == 1 => Some(moved(&a, &b, t, w, h)),
                    (Some(a), Some(b)) => Some(par::map(n, |i| [0, 1, 2, 3].map(|c| a[i][c] + (b[i][c] - a[i][c]) * t))),
                    (one, other) => one.or(other),
                }
            }
        }
        2 => {
            let (prev, next) = (get(time - 1.0 / fps), get(time + 1.0 / fps));
            match (prev, next) {
                (Some(a), Some(b)) => {
                    let (da, db, dab) = (diff(frame.pixels, &a, w), diff(frame.pixels, &b, w), diff(&a, &b, w));
                    if da > thr && db > thr && dab < thr * 0.5 {
                        Some(if p.e("repairWith") == 1 { moved(&a, &b, 0.5, w, h) } else { par::map(n, |i| [0, 1, 2, 3].map(|c| (a[i][c] + b[i][c]) / 2.0)) })
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        3 => {
            let delay = fin(p.f("delay"), 1.0).clamp(-600.0, 600.0).round();
            get(time - delay / fps).map(|prev| {
                let gain = (fin(p.f("gain"), 100.0).max(0.0) / 100.0) as f32;
                let output = p.e("motionOutput");
                let kind = p.e("motionKind");
                let sat = (fin(p.f("motionSat"), 100.0).clamp(0.0, 400.0) / 100.0) as f32;
                let offset = (fin(p.f("motionOffset"), 0.0).clamp(-800.0, 200.0) / 100.0) as f32;
                let src: &[Px] = frame.pixels;
                par::map(n, |i| {
                    let (c, q) = (src[i], prev[i]);
                    // What got brighter, what got darker, or both.
                    let d = [0, 1, 2].map(|j| {
                        let v = c[j] - q[j];
                        match kind {
                            1 => v.max(0.0),
                            2 => (-v).max(0.0),
                            _ => v.abs(),
                        }
                    });
                    let grey = d[0].max(d[1]).max(d[2]);
                    let m = [0, 1, 2].map(|j| ((grey + (d[j] - grey) * sat) * gain + offset).clamp(0.0, 1.0));
                    let with = |f: fn(f32, f32) -> f32| [f(c[0], m[0]), f(c[1], m[1]), f(c[2], m[2]), c[3]];
                    match output {
                        1 => {
                            let k = m[0].max(m[1]).max(m[2]);
                            [c[0] * (0.35 + 0.65 * k) + k * 0.6, c[1] * (0.35 + 0.65 * k), c[2] * (0.35 + 0.65 * k), c[3]]
                        }
                        2 => with(|a, b| a * b),
                        3 => with(|a, b| a + b),
                        4 => with(|a, b| a + b - a * b.min(1.0)),
                        5 => with(|a, b| (a - b).abs()),
                        6 => with(|a, b| if a < 0.5 { 2.0 * a * b } else { 1.0 - 2.0 * (1.0 - a).max(0.0) * (1.0 - b) }),
                        7 => with(|a, b| (a - b).max(0.0)),
                        _ => [m[0], m[1], m[2], 1.0],
                    }
                })
            })
        }
        4 => {
            let frames = fin(p.f("frames"), 6.0).clamp(2.0, 120.0).round() as i64;
            let half = frames / 2;
            // Consecutive frames around this one; find the biggest jump above the threshold.
            let ts: Vec<f64> = (-half..=half).map(|k| time + k as f64 / fps).collect();
            let mut live = Some(frame.pixels.to_vec());
            let mut read = |t: f64| if (t - time).abs() < 1e-9 { live.take() } else { get(t) };
            // The pair either side of the cut: its index, how big the jump is, and both frames.
            let mut cut: Option<(usize, f32, Rc<Vec<Px>>, Rc<Vec<Px>>)> = None;
            // A Cut Frame given: the first frame of the second shot, and only its pair is read.
            let given = fin(p.f("cutFrame"), 0.0).clamp(0.0, 1e6).round();
            if given >= 1.0 {
                let t = origin + given / fps;
                if let Some(i) = ts.iter().position(|v| (v - t).abs() < 0.5 / fps).filter(|i| *i > 0)
                    && let (Some(a), Some(b)) = (read(ts[i - 1]), read(ts[i]))
                {
                    cut = Some((i, 1.0, Rc::new(a), Rc::new(b)));
                }
            } else {
                // Only the last frame and the best pair are held.
                let mut before: Option<Rc<Vec<Px>>> = None;
                for (i, t) in ts.iter().enumerate() {
                    let here = read(*t).map(Rc::new);
                    if let (Some(a), Some(b)) = (&before, &here) {
                        let d = diff(a, b, w);
                        if d > thr && cut.as_ref().is_none_or(|c| d > c.1) {
                            cut = Some((i, d, a.clone(), b.clone()));
                        }
                    }
                    before = here;
                }
            }
            cut.map(|(i, _, before, after)| {
                // Cut between ts[i-1] and ts[i]: dissolve across `frames` centred on it.
                let cut_t = (ts[i - 1] + ts[i]) / 2.0;
                let a = ((time - cut_t) * fps / frames as f64 + 0.5).clamp(0.0, 1.0) as f32;
                // Slow In and Out: an S curve, then the gamma of the mix.
                let ease = fin(p.f("ease"), 2.0).clamp(0.1, 10.0) as f32;
                let gamma = fin(p.f("gamma"), 1.0).clamp(0.1, 10.0) as f32;
                let a = if a <= 0.0 || a >= 1.0 || ease == 1.0 { a } else { a.powf(ease) / (a.powf(ease) + (1.0 - a).powf(ease)) };
                let g = |v: f32| if gamma == 1.0 { v } else { majestic_core::fast::min(v.max(0.0).powf(gamma), 65_504.0) };
                let back = |v: f32| if gamma == 1.0 { v } else { majestic_core::fast::min(v.max(0.0).powf(1.0 / gamma), 65_504.0) };
                // The side the current frame is on stays live; the other is held at the cut.
                let (pre, post): (&[Px], &[Px]) = if time < cut_t { (frame.pixels, &after) } else { (&before, frame.pixels) };
                par::map(n, |i| {
                    let (x, y) = (pre[i], post[i]);
                    let mix = |c: usize| back(g(x[c]) + (g(y[c]) - g(x[c])) * a);
                    [mix(0), mix(1), mix(2), x[3] + (y[3] - x[3]) * a]
                })
            })
        }
        // Each field becomes a frame of its own: the clip at half speed, without the combing.
        _ if p.e("fieldSpeed") == 1 => {
            let n_out = ((time - origin) * fps + 1e-6).floor();
            let second = n_out.rem_euclid(2.0) >= 1.0;
            let upper = (p.e("fieldOrder") == 1) != second;
            get(origin + (n_out / 2.0).floor() / fps).map(|src| one_field(&src, w, h, upper))
        }
        _ if p.e("field") == 2 => {
            let thr = (fin(p.f("combThreshold"), 5.0).clamp(0.0, 100.0) / 100.0) as f32;
            let src: &[Px] = frame.pixels;
            Some(par::map(n, |i| {
                let (x, y) = (i % w, i / w);
                let c = src[i];
                if y == 0 || y + 1 >= h {
                    return c;
                }
                let (up, dn) = (src[(y - 1) * w + x], src[(y + 1) * w + x]);
                // Comb teeth: the line differs from both neighbours the same way.
                let (a, b) = (luma(&c) - luma(&up), luma(&c) - luma(&dn));
                if a * b > 0.0 && a.abs().min(b.abs()) > thr { [0, 1, 2, 3].map(|j| (c[j] * 2.0 + up[j] + dn[j]) / 4.0) } else { c }
            }))
        }
        _ => Some(one_field(frame.pixels, w, h, p.e("field") == 0)),
    };
    if let Some(o) = out {
        par::each(frame.pixels, |i, px| *px = o[i].map(|v| if v.is_finite() { v } else { 0.0 }));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
