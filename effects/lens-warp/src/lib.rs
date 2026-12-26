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
//! * **Puff**: bright parts of the picture swell (negative Amount: shrivel), up the slope of its
//!   brightness smoothed over *Puff Smoothness* px.
//!
//! *Shape Height* and *Shape Rotation* make the round warps (Bubble, Vortex, Ripples, Magnify,
//! Puddle) elliptical. See [`adjust`] for the amounts per axis and colour and the picture's own
//! zoom, turn and shift; *Edges* can tile or reflect the picture.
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

use majestic_core::fast::Fraction as _;
use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::noise::{hash2, unit};
use majestic_core::params::{self, AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Padded, Wrap};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

use majestic_core::adjust::{self, Adjust};

pub const MODES: &[&str] = &["Bubble", "Vortex", "Fish-Eye", "Polar", "Waves", "Ripples", "Magnify", "Waves 2", "Puddle", "Puff"];

pub const PARAMS: &[ParamDef] = &params::join::<{ OWN.len() + adjust::ADJUST.len() + MORE.len() }>(&[OWN, adjust::ADJUST, MORE]);

const OWN: &[ParamDef] = &[
    popup("mode", "Warp", MODES, 0),
    point("center", "Center", [0.5, 0.5]),
    slider("radius", "Radius", 300.0, 0.0, 20_000.0, 0.0, 1500.0, 1),
    slider("amount", "Amount %", 50.0, -400.0, 400.0, -100.0, 100.0, 1),
    slider("height", "Wave Height", 20.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("wavelength", "Wavelength", 80.0, 1.0, 10_000.0, 5.0, 500.0, 1),
    slider("speed", "Wave Speed (cycles/s)", 1.0, -100.0, 100.0, -5.0, 5.0, 2),
    angle("direction", "Wave Direction", 0.0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 3),
    // 1.20.0
    angle("direction2", "Direction 2 (Waves 2)", 60.0),
    slider("wave2", "Wave 2 Size %", 70.0, 5.0, 500.0, 10.0, 200.0, 0),
    slider("drops", "Drops (Puddle)", 6.0, 1.0, 64.0, 1.0, 24.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

/// Added after [`adjust::ADJUST`].
const MORE: &[ParamDef] = &[
    angle("phase", "Wave Phase", 0.0),
    slider("shapeHeight", "Shape Height %", 100.0, 5.0, 2000.0, 25.0, 400.0, 0),
    angle("shapeAngle", "Shape Rotation", 0.0),
    slider("inner", "Inner Radius", 0.0, 0.0, 20_000.0, 0.0, 500.0, 1),
    slider("vortexSpeed", "Vortex Speed (turns/s)", 0.0, -100.0, 100.0, -2.0, 2.0, 2),
    slider("lensEdge", "Lens Edge Width % (Magnify)", 50.0, 0.1, 100.0, 0.1, 100.0, 1),
    angle("polarAngle", "Polar Angle", 0.0),
    slider("polarRepeats", "Polar Repeats", 1.0, 0.01, 100.0, 0.25, 8.0, 2),
    slider("polarInner", "Polar Inner Radius %", 0.0, -500.0, 500.0, 0.0, 100.0, 1),
    slider("polarOuter", "Polar Outer Radius %", 100.0, -500.0, 500.0, 10.0, 200.0, 1),
    slider("wave2Height", "Wave 2 Height %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("wave2Speed", "Wave 2 Speed %", 130.0, -1000.0, 1000.0, -300.0, 300.0, 0),
    slider("puffSmooth", "Puff Smoothness", 40.0, 1.0, 1000.0, 2.0, 200.0, 1),
    angle("displaceAngle", "Wave Displace Angle", 0.0),
    angle("displaceAngle2", "Wave 2 Displace Angle", 0.0),
    // Added in 1.24.
    slider("innerSoft", "Inner Softness (Ripples, Puddle)", 0.0, 0.0, 20_000.0, 0.0, 500.0, 1),
    slider("outerSoft", "Outer Softness (Ripples, Puddle)", 0.0, 0.0, 20_000.0, 0.0, 500.0, 1),
    slider("polarSoftOuter", "Polar Soften Outer Edge %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("polarSoftInner", "Polar Soften Inner Edge %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("polarSoftSeam", "Polar Soften Seam %", 0.0, 0.0, 50.0, 0.0, 25.0, 1),
    popup("edgesY", "Vertical Edges", &["Same as Edges", "Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 0),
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
    /// Height of the round warps' shape against its width, and its turn (sine, cosine).
    pub tall: f32,
    pub tilt: [f32; 2],
    pub inner: f32,
    pub spin: f32,
    pub edge: f32,
    /// Polar: turn (in turns), repeats, inner and outer radius (fractions of half the diagonal).
    pub polar: [f32; 4],
    pub height2: f32,
    /// Which way the two wave trains push: their direction turned by the displace angles.
    push: [[f32; 2]; 2],
    /// A round warp with an elliptical shape.
    shaped: bool,
    /// Ripples and Puddle: widths of the fades at the inner and outer radius (0 = built in).
    soft: [f32; 2],
    /// Polar: soft outer edge, inner edge and seam, as fractions.
    polar_soft: [f32; 3],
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
        let (ts, tc) = f("shapeAngle", 0.0).to_radians().sin_cos();
        let shaped = (f("shapeHeight", 100.0) != 100.0 || ts != 0.0) && matches!(p.e("mode"), 0 | 1 | 5 | 6);
        let pct = |id: &str, fb: f64| (f(id, fb).clamp(-10_000.0, 10_000.0) / 100.0) as f32;
        let shift = f("phase", 0.0) / 360.0;
        // The waves run across `direction`; the push is along it unless turned.
        let push = [("direction", 0.0, "displaceAngle"), ("direction2", 60.0, "displaceAngle2")].map(|(d, fb, turn)| {
            let v = (f(d, fb) + f(turn, 0.0)).to_radians();
            [v.sin() as f32, -v.cos() as f32]
        });
        Warp {
            tall: pct("shapeHeight", 100.0).clamp(0.05, 20.0),
            tilt: [ts as f32, tc as f32],
            inner: (f("inner", 0.0).clamp(0.0, 20_000.0) * s) as f32,
            spin: (f("vortexSpeed", 0.0).clamp(-100.0, 100.0) * t) as f32,
            edge: pct("lensEdge", 50.0).clamp(0.001, 1.0),
            polar: [
                (f("polarAngle", 0.0) / 360.0).fraction() as f32,
                f("polarRepeats", 1.0).clamp(0.01, 100.0) as f32,
                pct("polarInner", 0.0),
                pct("polarOuter", 100.0),
            ],
            height2: pct("wave2Height", 100.0).max(0.0),
            push,
            shaped,
            soft: ["innerSoft", "outerSoft"].map(|id| (f(id, 0.0).clamp(0.0, 20_000.0) * s) as f32),
            polar_soft: [pct("polarSoftOuter", 0.0).clamp(0.0, 1.0), pct("polarSoftInner", 0.0).clamp(0.0, 1.0), pct("polarSoftSeam", 0.0).clamp(0.0, 0.5)],
            mode: p.e("mode"),
            c: [c[0] as f32, c[1] as f32],
            radius: (f("radius", 300.0).max(0.0) * s) as f32,
            k: (f("amount", 50.0).clamp(-400.0, 400.0) / 100.0) as f32,
            height: (f("height", 20.0).max(0.0) * s) as f32,
            wavelength: (f("wavelength", 80.0).max(1.0) * s) as f32,
            phase: (f("speed", 1.0) * t + shift).fraction() as f32,
            dir: [a.sin() as f32, -a.cos() as f32],
            half_diag: ((w * w + h * h) as f32).sqrt() / 2.0,
            size: [w as f32, h as f32],
            dir2: {
                let a2 = f("direction2", 60.0).to_radians();
                [a2.sin() as f32, -a2.cos() as f32]
            },
            wavelength2: (f("wavelength", 80.0).max(1.0) * s * f("wave2", 70.0).clamp(5.0, 500.0) / 100.0) as f32,
            phase2: (f("speed", 1.0) * t * f("wave2Speed", 130.0).clamp(-1000.0, 1000.0) / 100.0 + shift).fraction() as f32,
            cycles: (f("speed", 1.0) * t) as f32,
            drops: f("drops", 6.0).clamp(1.0, 64.0) as u32,
            seed: f("seed", 0.0).clamp(0.0, 1e9) as u32,
        }
    }

    /// Where output point `p` reads the picture.
    #[inline(always)]
    pub fn source(&self, p: [f32; 2]) -> [f32; 2] {
        // Elliptical shapes: into the shape's own frame (turned, its height made equal to its
        // width) and back.
        let at = if self.shaped { self.into_shape(p, self.c) } else { p };
        let q = self.round(at);
        if !self.shaped {
            return q;
        }
        let [s, co] = self.tilt;
        let (x, y) = (q[0] - self.c[0], (q[1] - self.c[1]) * self.tall);
        [self.c[0] + x * co - y * s, self.c[1] + x * s + y * co]
    }

    /// Where Polar looks: angle (0–1 across, the seam at 0) and radius (0 inner – 1 outer).
    #[inline(always)]
    fn polar_at(&self, p: [f32; 2]) -> [f32; 2] {
        let d = [p[0] - self.c[0], p[1] - self.c[1]];
        let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
        // Angle (from straight up, clockwise) across the width, radius down the height.
        let ang = (atan2_turns(d[0], -d[1]) + 0.5).fraction();
        let [turn, repeats, lo, hi] = self.polar;
        let ang = if turn == 0.0 && repeats == 1.0 { ang } else { ((ang - turn) * repeats).fraction() };
        let span = if (hi - lo).abs() < 1e-3 { 1e-3 } else { hi - lo };
        [ang, (r / self.half_diag.max(1.0) - lo) / span]
    }

    /// Polar with soft edges or seam at output point `p`: the read point, a second one and its
    /// share (the other side of the seam), and how much of the pixel is left.
    fn soft_polar(&self, p: [f32; 2]) -> ([f32; 2], Option<([f32; 2], f32)>, f32) {
        let [a, v] = self.polar_at(p);
        let m = self.k.clamp(0.0, 1.0);
        let to = |a: f32| [p[0] + (a * self.size[0] - p[0]) * m, p[1] + (v * self.size[1] - p[1]) * m];
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let [outer, inner, seam] = self.polar_soft;
        let mut fade = 1.0;
        if outer > 0.0 {
            fade *= smooth((1.0 - v) / outer);
        }
        if inner > 0.0 {
            fade *= smooth(v / inner);
        }
        // Half and half on the seam itself, so both sides meet.
        let near = a.min(1.0 - a);
        let other = (near < seam).then(|| (to(1.0 - a), 0.5 * smooth(1.0 - near / seam)));
        (to(a), other, 1.0 - m * (1.0 - fade))
    }

    fn into_shape(&self, p: [f32; 2], c: [f32; 2]) -> [f32; 2] {
        let [s, co] = self.tilt;
        let (x, y) = (p[0] - c[0], p[1] - c[1]);
        [c[0] + x * co + y * s, c[1] + (-x * s + y * co) / self.tall]
    }

    #[inline(always)]
    fn round(&self, p: [f32; 2]) -> [f32; 2] {
        let d = [p[0] - self.c[0], p[1] - self.c[1]];
        let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let t = if self.radius > 0.0 { r / self.radius } else { f32::INFINITY };
        let scaled = |f: f32| [self.c[0] + d[0] * f, self.c[1] + d[1] * f];
        match self.mode {
            1 => {
                if t >= 1.0 {
                    return p;
                }
                let t = if self.inner > 0.0 { ((r - self.inner) / (self.radius - self.inner).max(1.0)).clamp(0.0, 1.0) } else { t };
                let turn = (self.k + self.spin) * (1.0 - t) * (1.0 - t);
                let (s, co) = (sin_turns(turn), sin_turns(turn + 0.25));
                [self.c[0] + d[0] * co - d[1] * s, self.c[1] + d[0] * s + d[1] * co]
            }
            2 => {
                let rho = r / self.half_diag.max(1.0);
                scaled((1.0 + self.k * rho * rho).max(0.0))
            }
            3 => {
                let [a, v] = self.polar_at(p);
                let polar = [a * self.size[0], v * self.size[1]];
                let m = self.k.clamp(0.0, 1.0);
                [p[0] + (polar[0] - p[0]) * m, p[1] + (polar[1] - p[1]) * m]
            }
            4 => {
                let across = [-self.dir[1], self.dir[0]];
                let s = p[0] * across[0] + p[1] * across[1];
                let off = self.height * sin_turns(s / self.wavelength - self.phase);
                [p[0] + self.push[0][0] * off, p[1] + self.push[0][1] * off]
            }
            5 => {
                if t >= 1.0 || r < 1e-4 {
                    return p;
                }
                let [si, so] = self.soft;
                let fall = if so > 0.0 { ((self.radius - r) / so).clamp(0.0, 1.0) } else { (1.0 - t) * (1.0 - t) };
                // Still inside the inner radius, coming in over half a wavelength.
                let over = if si > 0.0 { si } else { self.wavelength * 0.5 };
                let rise = if self.inner > 0.0 || si > 0.0 { ((r - self.inner) / over).clamp(0.0, 1.0) } else { 1.0 };
                let nr = r + self.height * sin_turns(r / self.wavelength - self.phase) * fall * rise;
                scaled(nr / r)
            }
            7 => {
                let mut q = p;
                for (dir, push, wl, ph, amp) in [(self.dir, self.push[0], self.wavelength, self.phase, 1.0), (self.dir2, self.push[1], self.wavelength2, self.phase2, self.height2)] {
                    let across = [-dir[1], dir[0]];
                    let s = p[0] * across[0] + p[1] * across[1];
                    let off = self.height * 0.7 * amp * sin_turns(s / wl - ph);
                    q = [q[0] + push[0] * off, q[1] + push[1] * off];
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
                    let mut d = [p[0] - c[0], p[1] - c[1]];
                    if self.tall != 1.0 || self.tilt != [0.0, 1.0] {
                        let e = self.into_shape(p, c);
                        d = [e[0] - c[0], e[1] - c[1]];
                    }
                    let r2 = d[0] * d[0] + d[1] * d[1];
                    let ring = age * self.radius.max(1.0);
                    // Far from this drop's ring: nothing to add (and no square root).
                    let reach = (3.0 + self.phase_shift()) * self.wavelength;
                    let (near, far) = ((ring - 3.0 * self.wavelength).max(0.0), ring + reach);
                    if r2 > far * far || r2 < near * near {
                        continue;
                    }
                    let r = r2.sqrt();
                    let x = (r - ring) / self.wavelength - self.phase_shift();
                    if x.abs() > 3.0 || r < 1e-3 {
                        continue;
                    }
                    let mut amp = self.height * (1.0 - age) * majestic_core::fast::exp(-x * x) * sin_turns(x);
                    let [si, so] = self.soft;
                    if so > 0.0 {
                        amp *= ((self.radius - r) / so).clamp(0.0, 1.0);
                    }
                    if si > 0.0 {
                        amp *= ((r - self.inner) / si).clamp(0.0, 1.0);
                    }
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
                let b = ((t - (1.0 - self.edge)) / self.edge).clamp(0.0, 1.0);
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

    /// Puddle's rings are born at speed 0 too, so its phase only comes from *Wave Phase*.
    fn phase_shift(&self) -> f32 {
        (self.phase - self.cycles.fraction()).fraction()
    }

    /// True when the warp moves nothing.
    pub fn is_identity(&self) -> bool {
        match self.mode {
            0..=3 | 6 | 9 => (self.k == 0.0 && !(self.mode == 1 && self.spin != 0.0)) || (self.radius <= 0.0 && matches!(self.mode, 0 | 1 | 6)),
            _ => self.height == 0.0 || (matches!(self.mode, 5 | 8) && self.radius <= 0.0),
        }
    }
}

/// Puff's displacement: up the slope of the picture's own smoothed brightness, so bright parts
/// swell (or, with a negative Amount, shrivel). Worked out on a smaller copy.
fn puff(pixels: &[Px], w: usize, h: usize, smooth: f32, k: f32) -> impl Fn(f32, f32) -> [f32; 2] + Sync + use<> {
    let step = ((smooth / 4.0) as usize).clamp(1, 64);
    let (gw, gh) = (w.div_ceil(step) + 1, h.div_ceil(step) + 1);
    let mut small = Image::new(gw, gh);
    par::each(&mut small.data, |i, o| {
        let (x0, y0) = ((i % gw) * step, (i / gw) * step);
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for y in (y0.min(h - 1)..(y0 + step).min(h).max(y0.min(h - 1) + 1)).step_by((step / 4).max(1)) {
            for x in (x0.min(w - 1)..(x0 + step).min(w).max(x0.min(w - 1) + 1)).step_by((step / 4).max(1)) {
                if let Some(q) = pixels.get(y * w + x) {
                    let v = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2];
                    sum += if v.is_finite() { v.clamp(0.0, 4.0) } else { 0.0 };
                    n += 1.0;
                }
            }
        }
        *o = [sum / n.max(1.0), 0.0, 0.0, 1.0];
    });
    let sg = f64::from(smooth / step as f32);
    majestic_core::blur::gaussian(&mut small, sg, sg);
    let field = Padded::of(gw, gh, &small.data, majestic_core::sample::Edge::Repeat);
    let inv = 1.0 / step as f32;
    let gain = smooth * 2.5 * k;
    move |x: f32, y: f32| {
        let (u, v) = (x * inv, y * inv);
        let dx = field.at(u + 0.5, v)[0] - field.at(u - 0.5, v)[0];
        let dy = field.at(u, v + 0.5)[0] - field.at(u, v - 0.5)[0];
        [dx * inv * gain, dy * inv * gain]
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
    let edges = p.e("edges");
    let adj = Adjust::new(p, w, h, frame.scale, edges);
    if warp.is_identity() && !adj.moves_picture() {
        return Ok(());
    }
    let puffed = (warp.mode == 9).then(|| {
        let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
        let v = p.f("puffSmooth");
        let smooth = (if v.is_finite() { v.clamp(1.0, 1000.0) } else { 40.0 } * s) as f32;
        puff(frame.pixels, w, h, smooth.max(0.5), warp.k)
    });
    // Puddle adds up every drop: worked out on a grid (its rings are smooth) and interpolated.
    let ripples = (warp.mode == 8).then(|| {
        // Many drops are never worked out finer than every other pixel (the host has a budget).
        let step = ((warp.wavelength / 16.0) as usize).clamp(1, 4).max(if warp.drops > 16 { 2 } else { 1 });
        majestic_core::fill::coarse_field(w, h, step, |x, y| {
            let q = warp.source([x, y]);
            [q[0] - x, q[1] - y, 0.0, 0.0]
        })
    });
    let src = Padded::of(w, h, frame.pixels, Adjust::edge(edges));
    let plain = adj.plain();
    let wraps = edges >= 2;
    let softened = warp.mode == 3 && warp.k > 0.0 && warp.polar_soft != [0.0; 3];
    // Vertical Edges of its own: each axis is wrapped or held here instead.
    let vertical = p.e("edgesY").min(4);
    let split = (vertical > 0 && vertical - 1 != edges).then(|| [edges, vertical - 1]);
    if softened || split.is_some() {
        render_general(frame, &warp, p, edges, split, softened, puffed, ripples);
        return Ok(());
    }
    // The plain loop on its own: nothing but the warp (and the wrap) per pixel.
    if plain && puffed.is_none() && !warp.shaped && ripples.is_none() {
        plain_loop(frame, &warp, &adj, &src, wraps);
        return Ok(());
    }
    par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let at = [(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5];
            let q = if let Some(f) = &puffed {
                let d = f(at[0], at[1]);
                [at[0] + d[0], at[1] + d[1]]
            } else if let Some(d) = ripples.as_ref().and_then(|f| f.get(y0 * w + i)) {
                [at[0] + d[0], at[1] + d[1]]
            } else {
                warp.source(at)
            };
            *px = adj.sample(&src, at, [q[0] - at[0], q[1] - at[1]], [1.0; 3]);
        }
    });
    Ok(())
}

/// A read point folded and held axis by axis (`modes`: the two edge popups).
fn per_axis(q: [f32; 2], size: [f32; 2], modes: [usize; 2]) -> [f32; 2] {
    [0, 1].map(|i| match modes[i] {
        0 => q[i],
        m => {
            let wrap = [Wrap::No, Wrap::Tile, Wrap::Reflect][(m - 1).min(2)];
            wrap.fold(q[i], size[i]).clamp(0.5, (size[i] - 0.5).max(0.5))
        }
    })
}

/// The loop of an unadjusted warp. A function of its own: beside `render_general` it compiles
/// about 30 % slower.
#[inline(never)]
fn plain_loop(frame: &mut Frame, warp: &Warp, adj: &Adjust, src: &Padded, wraps: bool) {
    let (w, warp, adj) = (frame.width, *warp, *adj);
    par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let mut q = warp.round([(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5]);
            if wraps {
                q = adj.fold(q);
            }
            *px = src.at(q[0], q[1]);
        }
    });
}

/// Separate vertical edges and Polar's soft edges: everything the fast loops leave out.
#[allow(clippy::too_many_arguments)]
fn render_general(
    frame: &mut Frame,
    warp: &Warp,
    p: &Params,
    edges: usize,
    split: Option<[usize; 2]>,
    softened: bool,
    puffed: Option<impl Fn(f32, f32) -> [f32; 2] + Sync>,
    ripples: Option<Vec<Px>>,
) {
    let (w, h) = (frame.width, frame.height);
    let size = [w as f32, h as f32];
    // With edges of their own the wrap happens here, not in `Adjust`.
    let adj = Adjust::new(p, w, h, frame.scale, if split.is_some() { 0 } else { edges });
    let edge = match split {
        Some(m) if m.contains(&0) => majestic_core::sample::Edge::Transparent,
        Some(_) => majestic_core::sample::Edge::Repeat,
        None => Adjust::edge(edges),
    };
    let src = Padded::of(w, h, frame.pixels, edge);
    let sample = |at: [f32; 2], d: [f32; 2]| -> Px {
        let read = |k: f32| {
            let q = adj.point(at, d, k);
            let q = split.map_or(q, |m| per_axis(q, size, m));
            src.at(q[0], q[1])
        };
        if !adj.splits() {
            return read(adj.rgb[0]);
        }
        let [r, g, b] = adj.rgb.map(read);
        [r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0]
    };
    par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let at = [(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5];
            let delta = |q: [f32; 2]| [q[0] - at[0], q[1] - at[1]];
            *px = if softened {
                let (q, other, fade) = warp.soft_polar(at);
                let mut out = sample(at, delta(q));
                if let Some((q, share)) = other {
                    let b = sample(at, delta(q));
                    out = [0, 1, 2, 3].map(|c| out[c] + (b[c] - out[c]) * share);
                }
                out.map(|v| v * fade)
            } else if let Some(f) = &puffed {
                sample(at, f(at[0], at[1]))
            } else if let Some(d) = ripples.as_ref().and_then(|f| f.get(y0 * w + i)) {
                sample(at, [d[0], d[1]])
            } else {
                sample(at, delta(warp.source(at)))
            };
        }
    });
}

#[cfg(test)]
mod tests;
