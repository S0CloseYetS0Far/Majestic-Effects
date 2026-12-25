//! # M_SwishPan
//!
//! A whip pan out (a transition: *Transition Completion* 0 % untouched, 100 % gone): the layer
//! slides off along *Direction*, *Distance* % of the frame, smeared by motion blur in
//! proportion to its speed, as when a camera whips round between two shots.
//!
//! The position follows the *Easing* curve `e(p)` (Whip: slow start, a fast middle, slow end;
//! Accelerate: slow start, leaves at full speed; Linear). The blur at each moment is a box
//! streak *Blur* % × the speed `e′(p)` × the distance × ¼ long (the distance the layer would
//! travel in a quarter of the transition at that speed). Left/right and up/down pans blur
//! exactly with running sums along the rows or columns (any length, same cost); other angles
//! use two passes of up to 6 samples (a coarse and a fine comb: 36 even samples). Past the edge of the layer is transparent, so whatever is below shows through.
//!
//! (1.20.0) Two more easings: **Bounce** (whips past and settles back, as a whip-out that
//! springs) and **Snap** (a sharp quintic: almost still, then gone in an instant). *RGB Split*
//! sends red further and blue less far than green along the whip, so fast motion tears into
//! colour; *Rotate* turns the layer and *Scale* % grows or shrinks it as it leaves.
//! To bring a layer in, choose *Transition* = Whip On (or key 100 → 0 %) and turn Direction
//! round for a matching pan.
//!
//! *Slow In* / *Slow Out* slow the ends further, on top of the easing. *Edges* = Tile or Reflect
//! fills what the pan uncovers with the picture again (fading out over the second half), *Center*
//! is what Rotate and Scale turn about, *Blur Angle* turns the streak away from the direction of
//! travel and *Brightness* lifts or dims the picture as it passes. *Red / Green / Blue Blur*
//! give each colour its own streak length and *Offset Darks* lifts the darks mid-pan.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded, WRAPS, Wrap};
use majestic_core::transition::{PROGRESS, progress};
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    angle("direction", "Direction", -90.0),
    slider("distance", "Distance %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("blur", "Blur %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    popup("easing", "Easing", &["Whip", "Accelerate", "Linear", "Bounce", "Snap"], 0),
    // 1.20.0
    slider("rgbSplit", "RGB Split %", 0.0, 0.0, 100.0, 0.0, 50.0, 0),
    angle("rotate", "Rotate", 0.0),
    slider("scale", "Scale % (at the end)", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    popup("transition", "Transition", &["Whip Off", "Whip On"], 0),
    slider("slowIn", "Slow In %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("slowOut", "Slow Out %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("edges", "Edges", WRAPS, 0),
    point("center", "Center", [0.5, 0.5]),
    angle("blurAngle", "Blur Angle", 0.0),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    // 1.23.0
    slider("redBlur", "Red Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("greenBlur", "Green Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blueBlur", "Blue Blur %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offsetDarks", "Offset Darks %", 0.0, -800.0, 200.0, -100.0, 100.0, 0),
    // Added in 1.24.
    slider("blurBias", "Blur Bias %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.swishpan",
    name: "M_SwishPan",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Whip / swish pan transition: the layer slides off in any direction with speed-matched motion blur.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The easing curve: 0 Whip (cubic in-out), 1 Accelerate (cubic in), 2 Linear.
pub fn ease(kind: usize, p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    match kind {
        1 => p * p * p,
        2 => p,
        3 => {
            // Out past the end and back: an overshoot that settles.
            let c = 1.70158 * 1.525;
            if p < 0.5 {
                (2.0 * p).powi(2) * ((c + 1.0) * 2.0 * p - c) / 2.0
            } else {
                ((2.0 * p - 2.0).powi(2) * ((c + 1.0) * (p * 2.0 - 2.0) + c) + 2.0) / 2.0
            }
        }
        4 => {
            if p < 0.5 {
                16.0 * p.powi(5)
            } else {
                1.0 - (2.0 - 2.0 * p).powi(5) / 2.0
            }
        }
        _ => {
            if p < 0.5 {
                4.0 * p * p * p
            } else {
                1.0 - (2.0 - 2.0 * p).powi(3) / 2.0
            }
        }
    }
}

/// Its slope.
pub fn speed(kind: usize, p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if kind >= 3 {
        let e = 1e-3;
        return ((ease(kind, (p + e).min(1.0)) - ease(kind, (p - e).max(0.0))) / (2.0 * e)).abs();
    }
    match kind {
        1 => 3.0 * p * p,
        2 => 1.0,
        _ => {
            if p < 0.5 {
                12.0 * p * p
            } else {
                3.0 * (2.0 - 2.0 * p).powi(2)
            }
        }
    }
}

/// `t` (0–1) with its ends slowed by `slow_in` / `slow_out` (0–1): a cubic with end slopes
/// `1 − slow`, and its slope. Both 0 is `t` itself.
pub fn timing(t: f32, slow_in: f32, slow_out: f32) -> (f32, f32) {
    if slow_in <= 0.0 && slow_out <= 0.0 {
        return (t, 1.0);
    }
    let (m0, m1) = (1.0 - slow_in, 1.0 - slow_out);
    let (t2, t3) = (t * t, t * t * t);
    let v = (t3 - 2.0 * t2 + t) * m0 + (3.0 * t2 - 2.0 * t3) + (t3 - t2) * m1;
    let d = (3.0 * t2 - 4.0 * t + 1.0) * m0 + (6.0 * t - 6.0 * t2) + (3.0 * t2 - 2.0 * t) * m1;
    (v.clamp(0.0, 1.0), d.max(0.0))
}

/// Turn and size of the layer about a point as it leaves.
struct Turn {
    sin: f32,
    cos: f32,
    scale: f32,
    center: [f32; 2],
}

impl Turn {
    fn still(&self) -> bool {
        self.sin == 0.0 && (self.scale - 1.0).abs() <= 1e-4
    }

    /// Where the turned layer shows frame point (`x`, `y`) from.
    fn back(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.center[0], y - self.center[1]);
        let k = 1.0 / self.scale.max(1e-3);
        (self.center[0] + (dx * self.cos + dy * self.sin) * k, self.center[1] + (-dx * self.sin + dy * self.cos) * k)
    }
}

/// `out(p)` = the mean of `src(p − along·t)` for `|t| ≤ blur/2`: an exact-length box streak at
/// any angle from running sums, the same cost for any length. The picture is read along parallel
/// lines one pixel apart (their major axis is the one `along` is closer to), each line is
/// box-averaged, and every output pixel takes the two lines around it. `src` may wrap or turn:
/// it is asked for any point, inside the frame or not.
fn streak(out: &mut [Px], w: usize, h: usize, along: [f32; 2], blur: f32, src: impl Fn(f32, f32) -> Px + Sync) {
    let tall = along[1].abs() > along[0].abs();
    let (major, minor) = if tall { (along[1], along[0]) } else { (along[0], along[1]) };
    // Box length measured along the major axis; far past the frame it no longer changes much.
    let len = (blur * major.abs()).min(3.0 * (w + h) as f32);
    if len.is_nan() || len <= 1.0 {
        par::rows(out, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                *o = src((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            }
        });
        return;
    }
    let (mw, mh) = if tall { (h, w) } else { (w, h) };
    let k = minor / major;
    let lean = k * (mw as f32 - 0.5);
    let v0 = (0.5 - (k * 0.5).max(lean)).floor() - 1.0;
    let lines = (mh as f32 - 0.5 - (k * 0.5).min(lean) - v0).ceil() as usize + 2;
    let pad = (len / 2.0).ceil() as usize + 1;
    // Only the part of each line inside the frame is kept (about one frame in all), so the lines
    // are made a few at a time: (first column, values) of each.
    const GROUP: usize = 16;
    let boxed: Vec<Vec<(usize, Vec<Px>)>> = par::jobs(lines.div_ceil(GROUP), |g| {
        let mut line = vec![[0.0f32; 4]; mw + 2 * pad];
        let mut sum = vec![[0.0f64; 4]; mw + 2 * pad + 1];
        (g * GROUP..lines.min((g + 1) * GROUP))
            .map(|r| {
                let v = v0 + r as f32;
                // The columns where this line passes within a pixel of the frame.
                let (xa, xb) = if k == 0.0 {
                    (0, mw)
                } else {
                    let (a, b) = ((-1.5 - v) / k - 0.5, (mh as f32 + 1.5 - v) / k - 0.5);
                    (a.min(b).floor().clamp(0.0, mw as f32) as usize, (a.max(b).ceil() + 1.0).clamp(0.0, mw as f32) as usize)
                };
                if xa >= xb {
                    return (0, Vec::new());
                }
                // Samples at whole columns from `xa − pad`.
                let n = xb - xa + 2 * pad;
                let first = xa as f32 - pad as f32 + 0.5;
                for (i, s) in line.iter_mut().take(n).enumerate() {
                    let m = first + i as f32;
                    let c = v + k * m;
                    *s = if tall { src(c, m) } else { src(m, c) };
                }
                let mut out = vec![[0.0f32; 4]; xb - xa];
                box_line(&line[..n], &mut out, &mut sum, -len / 2.0 - pad as f32, len / 2.0 - pad as f32);
                (xa, out)
            })
            .collect()
    });
    let at = |r: usize, m: usize| -> Px {
        let found = boxed.get(r / GROUP).and_then(|g| g.get(r % GROUP));
        found.and_then(|(xa, v)| v.get(m.checked_sub(*xa)?)).copied().unwrap_or([0.0; 4])
    };
    par::rows(out, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let (m, n) = if tall { (y, x) } else { (x, y) };
            let r = (n as f32 + 0.5 - k * (m as f32 + 0.5) - v0).max(0.0);
            let j = (r as usize).min(lines.saturating_sub(2));
            let f = (r - j as f32).clamp(0.0, 1.0);
            let (a, b) = (at(j, m), at(j + 1, m));
            *o = [0, 1, 2, 3].map(|c| a[c] + (b[c] - a[c]) * f);
        }
    });
}

/// The layer moved (and turned) by sampling, repeated past its edges as `wrap` says, and
/// streaked along another way than it travels if asked.
#[allow(clippy::too_many_arguments)]
fn pan_wide(pixels: &mut [Px], w: usize, h: usize, dir: [f32; 2], off: f32, along: [f32; 2], blur: f32, wrap: Wrap, turn: &Turn) {
    let src = Padded::of(w, h, pixels, if wrap == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    streak(pixels, w, h, along, blur, |x, y| {
        let (x, y) = turn.back(x - dir[0] * off, y - dir[1] * off);
        src.at(wrap.fold(x, w as f32), wrap.fold(y, h as f32))
    });
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, d: f64, lo: f64, hi: f64| fin(p.f(id), d).clamp(lo, hi) as f32;
    let mut raw = progress(p.f("progress"));
    if p.e("transition") == 1 {
        raw = 1.0 - raw;
    }
    if w == 0 || h == 0 || raw <= 0.0 {
        return Ok(());
    }
    if raw >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let (pr, slope) = timing(raw, num("slowIn", 0.0, 0.0, 100.0) / 100.0, num("slowOut", 0.0, 0.0, 100.0) / 100.0);
    let a = fin(p.f("direction"), -90.0).to_radians();
    let dir = [a.sin() as f32, -a.cos() as f32];
    let (wf, hf) = (w as f32, h as f32);
    // How far the layer has to go along the direction to leave the frame.
    let extent = wf * dir[0].abs() + hf * dir[1].abs();
    let dist = extent * (num("distance", 100.0, 0.0, 400.0) / 100.0);
    let kind = p.e("easing").min(4);
    let off = ease(kind, pr) * dist;
    let blur = speed(kind, pr) * slope * dist * 0.25 * (num("blur", 100.0, 0.0, 1000.0) / 100.0);
    // Rotate and scale as it leaves (about Center), before the streak.
    let rot = (fin(p.f("rotate"), 0.0) as f32).to_radians() * ease(kind, pr);
    let (sin, cos) = rot.sin_cos();
    let c = p.point("center", [w as f64, h as f64]);
    let turn = Turn {
        sin: if rot == 0.0 { 0.0 } else { sin },
        cos,
        scale: 1.0 + (num("scale", 100.0, 10.0, 1000.0) / 100.0 - 1.0) * ease(kind, pr),
        center: [c[0] as f32, c[1] as f32],
    };
    let wrap = Wrap::from_index(p.e("edges").min(2));
    let blur_angle = fin(p.f("blurAngle"), 0.0) % 360.0;
    let wide = wrap != Wrap::No || blur_angle != 0.0;
    let along = if blur_angle == 0.0 {
        dir
    } else {
        let b = a + blur_angle.to_radians();
        [b.sin() as f32, -b.cos() as f32]
    };
    if !wide && !turn.still() {
        let src = Padded::of(w, h, frame.pixels, Edge::Transparent);
        par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (x, y) = turn.back((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                *px = src.at(x, y);
            }
        });
    }
    // Where the streak sits on the moving picture: behind it (0) or ahead of it (100).
    let bias = num("blurBias", 50.0, 0.0, 100.0) / 100.0 - 0.5;
    let pan = |px: &mut [[f32; 4]], off: f32, blur: f32| {
        let off = off + bias * blur;
        if wide {
            pan_wide(px, w, h, dir, off, along, blur.max(1.0), wrap, &turn);
        } else {
            whip(px, w, h, dir, off, blur);
        }
    };
    let split = num("rgbSplit", 0.0, 0.0, 100.0) / 100.0;
    let per = ["redBlur", "greenBlur", "blueBlur"].map(|id| num(id, 100.0, 0.0, 1000.0) / 100.0);
    if split > 0.0 || per != [per[1]; 3] {
        let src = par::to_vec(frame.pixels);
        // One colour at a time, gathered into the frame: no more than one copy each way.
        frame.pixels.fill([0.0; 4]);
        let (mut px, mut done) = (Vec::new(), None);
        for (c, (k, own)) in [1.0 + split, 1.0, 1.0 - split].into_iter().zip(per).enumerate() {
            // (Two colours that move alike are made once.)
            if done != Some((k, own)) {
                drop(std::mem::take(&mut px));
                px = par::to_vec(&src);
                pan(&mut px, off * k, blur * k.max(0.2) * own);
                done = Some((k, own));
            }
            par::each(frame.pixels, |i, o| {
                o[c] = px[i][c];
                o[3] += px[i][3] / 3.0;
            });
        }
    } else {
        pan(frame.pixels, off, blur * per[1]);
    }
    // Brightness changes while passing; a repeated picture never leaves, so it fades out.
    let gain = 1.0 + (num("brightness", 100.0, 0.0, 1000.0) / 100.0 - 1.0) * (raw * std::f32::consts::PI).sin().max(0.0);
    let t = ((raw - 0.5) / 0.5).clamp(0.0, 1.0);
    let fade = if wrap == Wrap::No { 1.0 } else { 1.0 - t * t * (3.0 - 2.0 * t) };
    // Lifts (or crushes) the darks while passing.
    let lift = num("offsetDarks", 0.0, -800.0, 200.0) / 100.0 * (raw * std::f32::consts::PI).sin().max(0.0);
    if gain != 1.0 || fade != 1.0 || lift != 0.0 {
        let k = gain * fade;
        let lift = lift * fade;
        par::each(frame.pixels, |_, px| {
            let a = px[3];
            let c = |v: f32| if lift == 0.0 { v * k } else { (v * k + lift * a).max(0.0) };
            *px = [c(px[0]), c(px[1]), c(px[2]), a * fade];
        });
    }
    Ok(())
}

/// The layer moved `off` px along `dir` and streaked over `blur` px.
pub fn whip(pixels: &mut [[f32; 4]], w: usize, h: usize, dir: [f32; 2], off: f32, blur: f32) {
    let blur = blur.max(1.0);
    // Left/right or up/down (the usual whip): an exact box blur from running sums along each
    // row or column, the same cost for any length.
    if dir[1].abs() < 1e-4 || dir[0].abs() < 1e-4 {
        let horizontal = dir[1].abs() < 1e-4;
        let sign = if horizontal { dir[0].signum() } else { dir[1].signum() };
        let (lo, hi) = (sign * off - blur / 2.0, sign * off + blur / 2.0);
        let buffers = |len: usize| (vec![[0.0f32; 4]; len], vec![[0.0f64; 4]; len + 1]);
        if horizontal {
            par::rows(pixels, w, |_, band| {
                let (mut line, mut sum) = buffers(w);
                for row in band.chunks_exact_mut(w) {
                    line.copy_from_slice(row);
                    box_line(&line, row, &mut sum, lo, hi);
                }
            });
        } else {
            // Columns as rows of a transposed copy, blurred at once, then transposed back.
            let mut cols = vec![[0.0f32; 4]; w * h];
            par::rows(&mut cols, h, |x0, band| {
                let (mut line, mut sum) = buffers(h);
                for (i, out) in band.chunks_exact_mut(h).enumerate() {
                    for (y, v) in line.iter_mut().enumerate() {
                        *v = pixels[y * w + x0 + i];
                    }
                    box_line(&line, out, &mut sum, lo, hi);
                }
            });
            par::each(pixels, |i, px| *px = cols[(i % w) * h + i / w]);
        }
        return;
    }
    // Any other angle.
    let src = Padded::of(w, h, pixels, Edge::Transparent);
    streak(pixels, w, h, dir, blur, |x, y| src.at(x - dir[0] * off, y - dir[1] * off));
}

/// `out[i]` = the mean of `line` over the source span `[i + ½ − hi, i + ½ − lo]` (each pixel a
/// constant over its width, transparent past the ends), from running sums in `sum`.
pub fn box_line(line: &[[f32; 4]], out: &mut [[f32; 4]], sum: &mut [[f64; 4]], lo: f32, hi: f32) {
    let n = line.len();
    let mut acc = [0.0f64; 4];
    for (s, p) in sum.iter_mut().skip(1).zip(line) {
        for c in 0..4 {
            acc[c] += f64::from(p[c]);
        }
        *s = acc;
    }
    let integral = |x: f64| -> [f64; 4] {
        if x.is_nan() || x <= 0.0 {
            return [0.0; 4];
        }
        if x >= n as f64 {
            return sum[n];
        }
        let j = (x as usize).min(n - 1);
        let t = x - j as f64;
        [0, 1, 2, 3].map(|c| sum[j][c] + t * f64::from(line[j][c]))
    };
    let (lo, hi) = (f64::from(lo), f64::from(hi));
    let k = 1.0 / (hi - lo).max(1e-6);
    for (i, o) in out.iter_mut().enumerate() {
        let centre = i as f64 + 0.5;
        let (a, b) = (integral(centre - hi), integral(centre - lo));
        *o = [0, 1, 2, 3].map(|c| ((b[c] - a[c]) * k) as f32);
    }
}

#[cfg(test)]
mod tests;
