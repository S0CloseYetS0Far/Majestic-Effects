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
//! travel and *Brightness* lifts or dims the picture as it passes.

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
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    angle("direction", "Direction", 90.0),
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

/// The layer moved, then streaked along another way than it travels, or repeated past its
/// edges: it is moved (and turned) by sampling into a buffer with a margin as wide as the
/// streak, which is then streaked and cut back to the frame.
#[allow(clippy::too_many_arguments)]
fn pan_wide(pixels: &mut [[f32; 4]], w: usize, h: usize, dir: [f32; 2], off: f32, along: [f32; 2], blur: f32, wrap: Wrap, turn: &Turn) {
    let margin = |d: f32, n: usize| ((d.abs() * blur / 2.0).ceil() as usize).saturating_add(2).min(n);
    let (mx, my) = (margin(along[0], w), margin(along[1], h));
    let (ew, eh) = (w + 2 * mx, h + 2 * my);
    if ew.saturating_mul(eh) > MAX_PIXELS {
        return;
    }
    let src = Padded::of(w, h, pixels, if wrap == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    let mut wide = vec![[0.0f32; 4]; ew * eh];
    par::rows(&mut wide, ew, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let x = (i % ew) as f32 + 0.5 - mx as f32 - dir[0] * off;
            let y = (y0 + i / ew) as f32 + 0.5 - my as f32 - dir[1] * off;
            let (x, y) = turn.back(x, y);
            *px = src.at(wrap.fold(x, w as f32), wrap.fold(y, h as f32));
        }
    });
    whip(&mut wide, ew, eh, along, 0.0, blur);
    par::each(pixels, |i, px| *px = wide.get((i / w + my) * ew + i % w + mx).copied().unwrap_or([0.0; 4]));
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
    let a = fin(p.f("direction"), 90.0).to_radians();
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
    let pan = |px: &mut [[f32; 4]], off: f32, blur: f32| {
        if wide {
            pan_wide(px, w, h, dir, off, along, blur.max(1.0), wrap, &turn);
        } else {
            whip(px, w, h, dir, off, blur);
        }
    };
    let split = num("rgbSplit", 0.0, 0.0, 100.0) / 100.0;
    if split > 0.0 {
        let src = par::to_vec(frame.pixels);
        let mut chans = Vec::with_capacity(3);
        for k in [1.0 + split, 1.0, 1.0 - split] {
            let mut px = par::to_vec(&src);
            pan(&mut px, off * k, blur * k.max(0.2));
            chans.push(px);
        }
        par::each(frame.pixels, |i, o| {
            *o = [chans[0][i][0], chans[1][i][1], chans[2][i][2], (chans[0][i][3] + chans[1][i][3] + chans[2][i][3]) / 3.0];
        });
    } else {
        pan(frame.pixels, off, blur);
    }
    // Brightness changes while passing; a repeated picture never leaves, so it fades out.
    let gain = 1.0 + (num("brightness", 100.0, 0.0, 1000.0) / 100.0 - 1.0) * (raw * std::f32::consts::PI).sin().max(0.0);
    let t = ((raw - 0.5) / 0.5).clamp(0.0, 1.0);
    let fade = if wrap == Wrap::No { 1.0 } else { 1.0 - t * t * (3.0 - 2.0 * t) };
    if gain != 1.0 || fade != 1.0 {
        let k = [gain * fade, gain * fade, gain * fade, fade];
        par::each(frame.pixels, |_, px| *px = [px[0] * k[0], px[1] * k[1], px[2] * k[2], px[3] * k[3]]);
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
    // Any other angle: two passes of up to 6 samples, a coarse and a fine comb, which together
    // give 36 evenly spaced samples over the streak for the price of 12.
    let n1 = ((blur / 3.0).sqrt().ceil() as usize).clamp(1, 6);
    let n2 = n1;
    let coarse = blur / n1 as f32;
    let fine = coarse / n2 as f32;
    let pass = |src: &[[f32; 4]], spacing: f32, n: usize, shift: f32| -> Vec<[f32; 4]> {
        let offsets: Vec<[f32; 2]> = (0..n)
            .map(|k| {
                let o = shift + spacing * (k as f32 - (n as f32 - 1.0) / 2.0);
                [-dir[0] * o, -dir[1] * o]
            })
            .collect();
        shifted_mean(src, w, h, &offsets)
    };
    let first = pass(pixels, coarse, n1, off);
    let second = pass(&first, fine, n2, 0.0);
    par::copy(pixels, &second);
}

/// The mean of copies of `src` read at `offsets` px from each pixel (bilinear, transparent
/// outside). An offset is the same for every pixel, so its four weights are too: whole rows are
/// shifted and added, instead of looking up every sample.
fn shifted_mean(src: &[[f32; 4]], w: usize, h: usize, offsets: &[[f32; 2]]) -> Vec<[f32; 4]> {
    // (columns, rows, weight) of every source pixel an output pixel reads.
    let mut taps: Vec<(i64, i64, f32)> = Vec::with_capacity(offsets.len() * 4);
    for &[ox, oy] in offsets {
        let (fx, fy) = (ox - ox.floor(), oy - oy.floor());
        for (j, wy) in [(0, 1.0 - fy), (1, fy)] {
            for (i, wx) in [(0, 1.0 - fx), (1, fx)] {
                taps.push((ox.floor() as i64 + i, oy.floor() as i64 + j, wx * wy / offsets.len() as f32));
            }
        }
    }
    let mut out = vec![[0.0f32; 4]; w * h];
    par::rows(&mut out, w, |y0, band| {
        for (y, row) in band.chunks_exact_mut(w).enumerate() {
            for &(dx, dy, k) in &taps {
                let sy = (y0 + y) as i64 + dy;
                // The output columns whose source column lies in the frame.
                let (a, b) = ((-dx).clamp(0, w as i64), (w as i64 - dx).clamp(0, w as i64));
                if k == 0.0 || a >= b || !(0..h as i64).contains(&sy) {
                    continue;
                }
                let from = sy as usize * w + (a + dx) as usize;
                for (o, q) in row[a as usize..b as usize].iter_mut().zip(&src[from..]) {
                    for c in 0..4 {
                        o[c] += q[c] * k;
                    }
                }
            }
        }
    });
    out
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
