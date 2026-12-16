//! # M_LensWarp
//!
//! Classic image warps. Each output point `p` reads the picture at a point `q(p)` (bilinear),
//! with `d = p − Center`, `r = |d|`, `t = r / Radius`:
//!
//! * **Bubble**: inside the radius `q = c + d·(1 − k(1 − t²)²)`, `k` = Amount (+ bulges out like
//!   a lens, − pinches in); 1 at the rim, so the edge is seamless.
//! * **Vortex**: inside the radius `d` turned by `Amount · 360° · (1 − t)²`.
//! * **Fish-Eye**: the whole frame, `q = c + d·(1 + k·ρ²)` with `ρ` = r / half the diagonal:
//!   positive is barrel (a fish-eye lens), negative pincushion.
//! * **Polar**: the frame wrapped around Center (angle → x, radius → y), blended with the
//!   picture by Amount.
//! * **Waves**: the whole frame pushed sideways by `Height · sin(2π(s/Wavelength − Speed·t))`,
//!   `s` the position across *Direction*.
//! * **Ripples**: rings from Center, `q = c + d̂·(r + Height · sin(2π(r/Wavelength − Speed·t)) ·
//!   (1 − t)²)`, fading out at the radius.
//! * **Magnify**: a loupe: inside 85 % of the radius the picture is scaled by `2^(Amount/50)`
//!   (Amount 100 = 4×), and it blends back to 1 at the rim.
//! * **Waves 2** (1.20.0): two wave trains at once, the second along *Direction 2* with
//!   *Wave 2 Size* % of the wavelength and moving 1.3× as fast: choppier water.
//! * **Puddle** (1.20.0): raindrops on a puddle: *Drops* rings, each born at a random spot,
//!   spreading out to *Radius* and dying away over a cycle of 1 / *Speed* seconds (each drop at
//!   its own moment), as a ring-shaped bump `Height · sin(2π(r − R)/Wavelength)` under a
//!   Gaussian envelope one wavelength wide.
//!
//! Amount is in % (−100…100 on the slider). Distances are layer pixels; Waves and Ripples move
//! with time at *Speed* cycles per second.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::noise::{hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Bubble", "Vortex", "Fish-Eye", "Polar", "Waves", "Ripples", "Magnify", "Waves 2", "Puddle"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Warp", MODES, 0),
    point("center", "Center", [0.5, 0.5]),
    slider("radius", "Radius", 300.0, 0.0, 20_000.0, 0.0, 1500.0, 1),
    slider("amount", "Amount %", 50.0, -400.0, 400.0, -100.0, 100.0, 1),
    slider("height", "Wave Height", 20.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("wavelength", "Wavelength", 80.0, 1.0, 10_000.0, 5.0, 500.0, 1),
    slider("speed", "Wave Speed (cycles/s)", 1.0, -100.0, 100.0, -5.0, 5.0, 2),
    angle("direction", "Wave Direction", 0.0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 1),
    // 1.20.0
    angle("direction2", "Direction 2 (Waves 2)", 60.0),
    slider("wave2", "Wave 2 Size %", 70.0, 5.0, 500.0, 10.0, 200.0, 0),
    slider("drops", "Drops (Puddle)", 6.0, 1.0, 64.0, 1.0, 24.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lenswarp",
    name: "M_LensWarp",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Bubble, vortex, fish-eye, polar, waves, ripples and magnify warps around a center, animatable.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The settings of one frame, in buffer pixels.
#[derive(Clone, Copy, Debug)]
pub struct Warp {
    pub mode: usize,
    pub c: [f32; 2],
    pub radius: f32,
    pub k: f32,
    pub height: f32,
    pub wavelength: f32,
    pub phase: f32,
    pub dir: [f32; 2],
    pub half_diag: f32,
    pub size: [f32; 2],
    pub dir2: [f32; 2],
    pub wavelength2: f32,
    pub phase2: f32,
    /// Speed × time, not wrapped (Puddle's drop cycles).
    pub cycles: f32,
    pub drops: u32,
    pub seed: u32,
}

impl Warp {
    pub fn new(p: &Params, w: usize, h: usize, scale: f64, time: f64) -> Warp {
        let f = |id: &str, fb: f64| {
            let v = p.f(id);
            if v.is_finite() { v } else { fb }
        };
        let c = p.point("center", [w as f64, h as f64]);
        let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let a = f("direction", 0.0).to_radians();
        let t = if time.is_finite() { time } else { 0.0 };
        Warp {
            mode: p.e("mode"),
            c: [c[0] as f32, c[1] as f32],
            radius: (f("radius", 300.0).max(0.0) * s) as f32,
            k: (f("amount", 50.0).clamp(-400.0, 400.0) / 100.0) as f32,
            height: (f("height", 20.0).max(0.0) * s) as f32,
            wavelength: (f("wavelength", 80.0).max(1.0) * s) as f32,
            phase: (f("speed", 1.0) * t).rem_euclid(1.0) as f32,
            dir: [a.sin() as f32, -a.cos() as f32],
            half_diag: ((w * w + h * h) as f32).sqrt() / 2.0,
            size: [w as f32, h as f32],
            dir2: {
                let a2 = f("direction2", 60.0).to_radians();
                [a2.sin() as f32, -a2.cos() as f32]
            },
            wavelength2: (f("wavelength", 80.0).max(1.0) * s * f("wave2", 70.0).clamp(5.0, 500.0) / 100.0) as f32,
            phase2: (f("speed", 1.0) * t * 1.3).rem_euclid(1.0) as f32,
            cycles: (f("speed", 1.0) * t) as f32,
            drops: f("drops", 6.0).clamp(1.0, 64.0) as u32,
            seed: f("seed", 0.0).clamp(0.0, 1e9) as u32,
        }
    }

    /// Where output point `p` reads the picture.
    pub fn source(&self, p: [f32; 2]) -> [f32; 2] {
        let d = [p[0] - self.c[0], p[1] - self.c[1]];
        let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let t = if self.radius > 0.0 { r / self.radius } else { f32::INFINITY };
        let scaled = |f: f32| [self.c[0] + d[0] * f, self.c[1] + d[1] * f];
        match self.mode {
            1 => {
                if t >= 1.0 {
                    return p;
                }
                let turn = self.k * (1.0 - t) * (1.0 - t);
                let (s, co) = (sin_turns(turn), sin_turns(turn + 0.25));
                [self.c[0] + d[0] * co - d[1] * s, self.c[1] + d[0] * s + d[1] * co]
            }
            2 => {
                let rho = r / self.half_diag.max(1.0);
                scaled((1.0 + self.k * rho * rho).max(0.0))
            }
            3 => {
                // Angle (from straight up, clockwise) across the width, radius down the height.
                let ang = (atan2_turns(d[0], -d[1]) + 0.5).rem_euclid(1.0);
                let polar = [ang * self.size[0], r / self.half_diag.max(1.0) * self.size[1]];
                let m = self.k.clamp(0.0, 1.0);
                [p[0] + (polar[0] - p[0]) * m, p[1] + (polar[1] - p[1]) * m]
            }
            4 => {
                let across = [-self.dir[1], self.dir[0]];
                let s = p[0] * across[0] + p[1] * across[1];
                let off = self.height * sin_turns(s / self.wavelength - self.phase);
                [p[0] + self.dir[0] * off, p[1] + self.dir[1] * off]
            }
            5 => {
                if t >= 1.0 || r < 1e-4 {
                    return p;
                }
                let fall = (1.0 - t) * (1.0 - t);
                let nr = r + self.height * sin_turns(r / self.wavelength - self.phase) * fall;
                scaled(nr / r)
            }
            7 => {
                let mut q = p;
                for (dir, wl, ph) in [(self.dir, self.wavelength, self.phase), (self.dir2, self.wavelength2, self.phase2)] {
                    let across = [-dir[1], dir[0]];
                    let s = p[0] * across[0] + p[1] * across[1];
                    let off = self.height * 0.7 * sin_turns(s / wl - ph);
                    q = [q[0] + dir[0] * off, q[1] + dir[1] * off];
                }
                q
            }
            8 => {
                let mut q = p;
                for k in 0..self.drops {
                    // Each drop has its own moment in the cycle; a new spot every cycle.
                    let tau = self.cycles + k as f32 / self.drops as f32;
                    let cycle = tau.floor();
                    let age = tau - cycle;
                    let hh = hash2(k, cycle as i32 as u32, self.seed);
                    let c = [unit(hh) * self.size[0], unit(hh.rotate_left(13) ^ 0x5bd1) * self.size[1]];
                    let d = [p[0] - c[0], p[1] - c[1]];
                    let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
                    let ring = age * self.radius.max(1.0);
                    let x = (r - ring) / self.wavelength;
                    if x.abs() > 3.0 || r < 1e-3 {
                        continue;
                    }
                    let amp = self.height * (1.0 - age) * (-x * x).exp() * sin_turns(x);
                    q = [q[0] + d[0] / r * amp, q[1] + d[1] / r * amp];
                }
                q
            }
            6 => {
                if t >= 1.0 {
                    return p;
                }
                let zoom = (self.k * 2.0).exp2();
                let inner = 1.0 / zoom.max(1e-3);
                let b = ((t - 0.85) / 0.15).clamp(0.0, 1.0);
                let b = b * b * (3.0 - 2.0 * b);
                scaled(inner + (1.0 - inner) * b)
            }
            _ => {
                if t >= 1.0 {
                    return p;
                }
                let u = 1.0 - t * t;
                scaled(1.0 - self.k.clamp(-1.0, 0.95) * u * u)
            }
        }
    }

    /// True when the warp moves nothing.
    pub fn is_identity(&self) -> bool {
        match self.mode {
            0..=3 | 6 => self.k == 0.0 || (self.radius <= 0.0 && matches!(self.mode, 0 | 1 | 6)),
            _ => self.height == 0.0 || (matches!(self.mode, 5 | 8) && self.radius <= 0.0),
        }
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let warp = Warp::new(p, w, h, frame.scale, time);
    if warp.is_identity() {
        return Ok(());
    }
    let edge = if p.e("edges") == 1 { Edge::Repeat } else { Edge::Transparent };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let q = warp.source([x, y]);
            *px = src.at(q[0], q[1]);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
