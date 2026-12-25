//! # M_MotionTransition
//!
//! Transitions that move the layer away (*Transition Completion* 0 % untouched, 100 % gone;
//! key 100 → 0 % to bring a layer in). With `e` the eased progress:
//!
//! * **Card Flip**: the layer turns about its vertical centre line, in perspective (focal
//!   length = the frame diagonal), darkening as it turns, until it is edge-on (90°) and gone.
//!   Each output column is mapped back in closed form: a point `X` across the card shows at
//!   `x = X·cosθ·f / (f + X·sinθ)`, so `X = x·f / (f·cosθ − x·sinθ)`, and its height is scaled
//!   by `f / (f + X·sinθ)`.
//! * **Film Roll**: the picture slips up out of the gate like film off its sprockets, blurred
//!   along the roll by its speed (running sums down each column, any length at the same
//!   cost), with the black frame line between frames showing.
//! * **TV Channel Change**: the picture squeezes to a bright horizontal line, then to a dot, as
//!   an old set switching off, with static rising.
//! * **Strip Slide**: horizontal strips (*Strip Size*) slide off, alternately left and right,
//!   each a little later than the one above.
//! * **Parallax Strips**: vertical strips rise off at different random speeds.
//! * **Hyper Push** / **Hyper Pull**: the layer shoots away into the distance or rushes past
//!   the camera, with zoom blur.
//! * **Flutter Cut**: the layer flickers off and on, faster and more often off, until gone.
//! * **Swish 3D**: the layer swings away in 3D (swivels up to 100°, tilts 25°, slides right and
//!   recedes), seen through a camera with focal length = the frame diagonal, motion-blurred
//!   over the poses of the last moment and fading out at the end. Each pixel's ray from the
//!   camera is intersected with the layer's plane (closed form).
//!
//! *Blur* % scales the motion blur.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::transition::{PROGRESS, progress};
use majestic_core::{Error, Frame, MAX_PIXELS, Px};

pub const STYLES: &[&str] =
    &["Card Flip", "Film Roll", "TV Channel Change", "Strip Slide", "Parallax Strips", "Hyper Push", "Hyper Pull", "Flutter Cut", "Swish 3D"];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 0),
    slider("strip", "Strip Size", 80.0, 2.0, 5000.0, 10.0, 400.0, 1),
    slider("blur", "Blur %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.motiontransition",
    name: "M_MotionTransition",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Moving transitions: card flip, film roll, TV channel change, strip slide, parallax strips, hyper push, hyper pull, flutter cut, swish 3D.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Cubic ease in-out.
pub fn ease(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (2.0 - 2.0 * p).powi(3) / 2.0 }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let pr = progress(p.f("progress"));
    if w == 0 || h == 0 || pr <= 0.0 {
        return Ok(());
    }
    if pr >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let style = p.e("style").min(STYLES.len() - 1);
    let blur = (fin(p.f("blur"), 100.0).clamp(0.0, 400.0) / 100.0) as f32;
    let strip = (fin(p.f("strip"), 80.0).max(2.0) as f32 * s).max(1.0);
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    let e = ease(pr);
    if style == 7 {
        // Flutter cut: on/off flicker, more often off as it goes.
        let slot = (fin(time, 0.0) * 24.0).floor() as i64 as u32;
        let off = unit(hash2(slot, 0xf1, seed)) < pr * pr * 1.2 + pr * 0.2;
        let k = if off { 0.0 } else { 1.0 - pr * 0.3 };
        majestic_core::par::each(frame.pixels, |_, px| *px = px.map(|v| v * k));
        return Ok(());
    }
    if style == 1 {
        film_roll(frame.pixels, w, h, e, ease(pr - 0.02).max(0.0), blur);
        return Ok(());
    }
    let src = Padded::of(w, h, frame.pixels, Edge::Transparent);
    let diag = (wf * wf + hf * hf).sqrt();
    // Motion-blur samples along the way: (offset fraction, weight).
    let speed_blur = |v: f32| ((v * blur / 3.0).ceil() as usize).clamp(1, 16);
    // Swish 3D: the poses to average (the last moment's motion).
    let poses: Vec<Pose> = if style == 8 {
        let before = ease((pr - 0.05).max(0.0));
        let n = speed_blur((e - before) * diag * 0.5).min(5);
        (0..n).map(|k| Pose::swish(before + (e - before) * (k as f32 + 1.0) / n as f32, wf, diag)).collect()
    } else {
        vec![]
    };
    let swish_fade = 1.0 - ((pr - 0.6) / 0.4).clamp(0.0, 1.0);
    // Card flip's angle is the same for every pixel.
    let (flip_sin, flip_cos) = (e * std::f32::consts::FRAC_PI_2).sin_cos();
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let px: Px = match style {
                0 => {
                    let (sn, cs) = (flip_sin, flip_cos);
                    let f = diag;
                    let xo = x - cx;
                    let den = f * cs - xo * sn;
                    if den <= 1e-3 {
                        [0.0; 4]
                    } else {
                        let xs = xo * f / den;
                        let k = f / (f + xs * sn);
                        if xs.abs() > cx {
                            [0.0; 4]
                        } else {
                            let q = src.at(cx + xs, cy + (y - cy) / k);
                            let shade = 1.0 - 0.6 * sn;
                            [q[0] * shade, q[1] * shade, q[2] * shade, q[3]]
                        }
                    }
                }
                2 => {
                    // Squeeze to a line (first 60 %), then to a dot.
                    let sy = (1.0 - (pr / 0.6).min(1.0)).max(0.004);
                    let sx = if pr < 0.6 { 1.0 } else { (1.0 - (pr - 0.6) / 0.4).max(0.002) };
                    let q = src.at(cx + (x - cx) / sx, cy + (y - cy) / sy);
                    let glow = 1.0 + 2.0 * (pr / 0.6).min(1.0);
                    let n = (unit(hash2(i as u32 + y0 as u32 * w as u32, (pr * 997.0) as u32, seed)) - 0.5) * pr;
                    [(q[0] * glow + n * q[3]).max(0.0), (q[1] * glow + n * q[3]).max(0.0), (q[2] * glow + n * q[3]).max(0.0), q[3]]
                }
                3 => {
                    let row = (y / strip).floor();
                    let delay = (row * strip / hf) * 0.4;
                    let t = ((pr - delay) / 0.6).clamp(0.0, 1.0);
                    let dir = if (row as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
                    let off = ease(t) * wf * 1.05 * dir;
                    src.at(x - off, y)
                }
                4 => {
                    let col = (x / strip).floor();
                    let sp = 0.6 + 0.8 * unit(hash2(col as i32 as u32, 0x9a, seed));
                    let off = (e * sp).min(1.0).powf(1.5) * hf * 1.6;
                    src.at(x, y + off)
                }
                8 => {
                    let mut acc = [0.0f32; 4];
                    for pose in &poses {
                        if let Some((a, b, shade)) = pose.map_fast(x - cx, y - cy, diag) {
                            let q = src.at(cx + a, cy + b);
                            acc = [acc[0] + q[0] * shade, acc[1] + q[1] * shade, acc[2] + q[2] * shade, acc[3] + q[3]];
                        }
                    }
                    let k = swish_fade / poses.len().max(1) as f32;
                    acc.map(|v| v * k)
                }
                _ => {
                    // Push: shrink to nothing; Pull: grow past the camera.
                    let sc = if style == 5 { 1.0 - e * 0.98 } else { 1.0 + e * e * 12.0 };
                    let vel = if style == 5 { 0.98 } else { 24.0 * e } * 0.05 * blur;
                    let n = speed_blur(vel * 20.0);
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let s2 = sc * (1.0 + vel * ((k as f32 + 0.5) / n as f32 - 0.5));
                        let q = src.at(cx + (x - cx) / s2, cy + (y - cy) / s2);
                        for c in 0..4 {
                            acc[c] += q[c];
                        }
                    }
                    let fade = if style == 6 { 1.0 - ((pr - 0.5) / 0.5).clamp(0.0, 1.0) } else { 1.0 };
                    acc.map(|v| v / n as f32 * fade)
                }
            };
            *o = px.map(|v| if v.is_finite() { v } else { 0.0 });
        }
    });
    Ok(())
}

/// The layer's plane in 3D: its centre and its x and y axes, camera at (0, 0, −f) looking
/// down +z through the frame (z = 0).
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub c: [f32; 3],
    pub u: [f32; 3],
    pub v: [f32; 3],
}

impl Pose {
    /// The Swish 3D pose at eased progress `e`: swivel (about y) up to 100°, tilt (about x)
    /// 25°, slide right 30 % of the width and recede 1.5 diagonals.
    pub fn swish(e: f32, w: f32, diag: f32) -> Pose {
        let (st, ct) = (e * 100f32.to_radians()).sin_cos();
        let (sp, cp) = (e * 25f32.to_radians()).sin_cos();
        Pose { c: [e * w * 0.3, 0.0, e * diag * 1.5], u: [ct, st * sp, -st * cp], v: [0.0, cp, sp] }
    }

    /// The layer point (from its centre) seen at frame point (`sx`, `sy`) (from the frame
    /// centre), and how lit it is (darker as it turns edge-on); `None` past the horizon.
    pub fn map(&self, sx: f32, sy: f32, f: f32) -> Option<(f32, f32, f32)> {
        let (u, v) = (self.u, self.v);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let d = [sx, sy, f];
        let den = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
        if den.abs() < 1e-6 {
            return None;
        }
        let oc = [self.c[0], self.c[1], self.c[2] + f];
        let t = (n[0] * oc[0] + n[1] * oc[1] + n[2] * oc[2]) / den;
        if t <= 0.0 {
            return None;
        }
        let hc = [t * d[0] - self.c[0], t * d[1] - self.c[1], t * d[2] - f - self.c[2]];
        let a = u[0] * hc[0] + u[1] * hc[1] + u[2] * hc[2];
        let b = v[0] * hc[0] + v[1] * hc[1] + v[2] * hc[2];
        Some((a, b, 0.5 + 0.5 * n[2].abs()))
    }
}

impl Pose {
    /// [`Pose::map`] with the plane's normal and the constant terms worked out once per call
    /// site: the same result, a third of the arithmetic (every term is linear in the ray).
    #[inline(always)]
    pub fn map_fast(&self, sx: f32, sy: f32, f: f32) -> Option<(f32, f32, f32)> {
        let (u, v, c) = (self.u, self.v, self.c);
        let n = self.normal();
        let den = n[0] * sx + n[1] * sy + n[2] * f;
        let k = n[0] * c[0] + n[1] * c[1] + n[2] * (c[2] + f);
        if den.abs() < 1e-6 || k / den <= 0.0 {
            return None;
        }
        let t = k / den;
        let oc = [c[0], c[1], c[2] + f];
        let a = t * (u[0] * sx + u[1] * sy + u[2] * f) - (u[0] * oc[0] + u[1] * oc[1] + u[2] * oc[2]);
        let b = t * (v[0] * sx + v[1] * sy + v[2] * f) - (v[0] * oc[0] + v[1] * oc[1] + v[2] * oc[2]);
        Some((a, b, 0.5 + 0.5 * n[2].abs()))
    }

    /// `u × v`.
    #[inline(always)]
    pub fn normal(&self) -> [f32; 3] {
        let (u, v) = (self.u, self.v);
        [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    }
}

/// Film Roll: the frame slides up by `e` of a frame-plus-bar and is box-blurred along the roll
/// by its speed (from `e` and the eased progress a moment earlier, `e_before`). Each column
/// of the film strip (the frame, then a black frame line 10 % tall, then nothing) is summed
/// once; every output pixel is then a difference of two running sums.
pub fn film_roll(px: &mut [Px], w: usize, h: usize, e: f32, e_before: f32, blur: f32) {
    let hf = h as f32;
    let bar = (hf * 0.1).ceil() as usize;
    let len = h + bar;
    let off = e * (len as f32);
    let vel = ((e - e_before) / 0.02 * hf * 0.08 * blur).max(1.0);
    // Each column is worked out as a row of a transposed buffer, then transposed back.
    let mut cols = vec![[0.0f32; 4]; w * h];
    majestic_core::par::rows(&mut cols, h, |x0, band| {
        let mut sum = vec![[0.0f64; 4]; len + 1];
        for (i, col) in band.chunks_exact_mut(h).enumerate() {
            let x = x0 + i;
            let mut acc = [0.0f64; 4];
            for j in 0..len {
                let v = if j < h { px.get(j * w + x).copied().unwrap_or([0.0; 4]) } else { [0.0, 0.0, 0.0, 1.0] };
                for c in 0..4 {
                    acc[c] += f64::from(v[c]);
                }
                sum[j + 1] = acc;
            }
            let integral = |t: f64| -> [f64; 4] {
                if t.is_nan() || t <= 0.0 {
                    return [0.0; 4];
                }
                if t >= len as f64 {
                    return sum[len];
                }
                let j = (t as usize).min(len - 1);
                let f = t - j as f64;
                [0, 1, 2, 3].map(|c| sum[j][c] + f * (sum[j + 1][c] - sum[j][c]))
            };
            for (y, o) in col.iter_mut().enumerate() {
                let centre = y as f64 + 0.5 + f64::from(off);
                let (a, b) = (centre - f64::from(vel) / 2.0, centre + f64::from(vel) / 2.0);
                let (ia, ib) = (integral(a), integral(b));
                *o = [0, 1, 2, 3].map(|c| ((ib[c] - ia[c]) / (b - a)) as f32);
            }
        }
    });
    majestic_core::par::each(px, |i, p| *p = cols[(i % w) * h + i / w].map(|v| if v.is_finite() { v.max(0.0) } else { 0.0 }));
}

#[cfg(test)]
mod tests;
