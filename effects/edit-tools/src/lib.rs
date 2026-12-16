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
//!   others rebuilt from the lines above and below.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const MODES: &[&str] = &["Random Edits", "Reverse Edits", "Repair Frames", "Motion Detect", "Cut To Dissolve", "Field Remove"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Edit", MODES, 0),
    slider("segment", "Segment (frames)", 12.0, 1.0, 600.0, 1.0, 60.0, 0),
    slider("range", "Range (seconds)", 4.0, 0.0, 3600.0, 0.0, 30.0, 2),
    slider("threshold", "Threshold %", 12.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("frames", "Frames (Dissolve)", 12.0, 2.0, 120.0, 2.0, 48.0, 0),
    slider("gain", "Gain %", 400.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    popup("motionOutput", "Motion Output", &["Matte", "Highlight"], 0),
    popup("field", "Field", &["Upper (even lines)", "Lower (odd lines)"], 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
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
    let seg = fin(p.f("segment"), 12.0).clamp(1.0, 600.0).round() / fps;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let out: Option<Vec<Px>> = match p.e("mode").min(MODES.len() - 1) {
        0 => {
            let k = (time / seg).floor();
            let start = k * seg;
            let span = fin(p.f("range"), 4.0).clamp(0.0, 3600.0);
            let jump = (f64::from(unit(hash2(k as i64 as u32, 0xed17, seed))) - 0.5) * 2.0 * span;
            let mut t = start + jump + (time - start);
            if let Some((a, b)) = range {
                t = t.clamp(a, (b - 1.0 / fps).max(a));
            }
            get(t)
        }
        1 => {
            let k = (time / seg).floor();
            let start = k * seg;
            get(start + (seg - 1.0 / fps) - (time - start))
        }
        2 => {
            let (prev, next) = (get(time - 1.0 / fps), get(time + 1.0 / fps));
            match (prev, next) {
                (Some(a), Some(b)) => {
                    let (da, db, dab) = (diff(frame.pixels, &a, w), diff(frame.pixels, &b, w), diff(&a, &b, w));
                    if da > thr && db > thr && dab < thr * 0.5 {
                        Some(a.iter().zip(&b).map(|(x, y)| [0, 1, 2, 3].map(|c| (x[c] + y[c]) / 2.0)).collect())
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        3 => get(time - 1.0 / fps).map(|prev| {
            let gain = (fin(p.f("gain"), 400.0).max(0.0) / 100.0) as f32;
            let highlight = p.e("motionOutput") == 1;
            frame
                .pixels
                .iter()
                .zip(&prev)
                .map(|(c, q)| {
                    let m = ((c[0] - q[0]).abs().max((c[1] - q[1]).abs()).max((c[2] - q[2]).abs()) * gain).min(1.0);
                    if highlight {
                        [c[0] * (0.35 + 0.65 * m) + m * 0.6, c[1] * (0.35 + 0.65 * m), c[2] * (0.35 + 0.65 * m), c[3]]
                    } else {
                        [m, m, m, 1.0]
                    }
                })
                .collect()
        }),
        4 => {
            let frames = fin(p.f("frames"), 12.0).clamp(2.0, 120.0).round() as i64;
            let half = frames / 2;
            // Consecutive frames around this one; find the biggest jump above the threshold.
            let ts: Vec<f64> = (-half..=half).map(|k| time + k as f64 / fps).collect();
            let fs: Vec<Option<Vec<Px>>> = ts.iter().map(|t| if (*t - time).abs() < 1e-9 { Some(frame.pixels.to_vec()) } else { get(*t) }).collect();
            let mut cut: Option<(usize, f32)> = None;
            for i in 1..fs.len() {
                if let (Some(a), Some(b)) = (&fs[i - 1], &fs[i]) {
                    let d = diff(a, b, w);
                    if d > thr && cut.is_none_or(|(_, best)| d > best) {
                        cut = Some((i, d));
                    }
                }
            }
            cut.and_then(|(i, _)| {
                // Cut between ts[i-1] and ts[i]: dissolve across `frames` centred on it.
                let cut_t = (ts[i - 1] + ts[i]) / 2.0;
                let a = ((time - cut_t) * fps / frames as f64 + 0.5).clamp(0.0, 1.0) as f32;
                let before = fs[i - 1].as_ref()?;
                let after = fs[i].as_ref()?;
                // The side the current frame is on stays live; the other is held at the cut.
                let (pre, post): (&[Px], &[Px]) = if time < cut_t { (frame.pixels, after) } else { (before, frame.pixels) };
                Some(pre.iter().zip(post).map(|(x, y)| [0, 1, 2, 3].map(|c| x[c] + (y[c] - x[c]) * a)).collect())
            })
        }
        _ => {
            let keep_even = p.e("field") == 0;
            let src = frame.pixels.to_vec();
            Some(
                (0..n)
                    .map(|i| {
                        let (x, y) = (i % w, i / w);
                        if (y % 2 == 0) == keep_even {
                            return src[i];
                        }
                        let up = if y > 0 { src[(y - 1) * w + x] } else { src[(y + 1).min(h - 1) * w + x] };
                        let dn = if y + 1 < h { src[(y + 1) * w + x] } else { up };
                        [0, 1, 2, 3].map(|c| (up[c] + dn[c]) / 2.0)
                    })
                    .collect(),
            )
        }
    };
    if let Some(o) = out {
        for (px, q) in frame.pixels.iter_mut().zip(&o) {
            *px = q.map(|v| if v.is_finite() { v } else { 0.0 });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
