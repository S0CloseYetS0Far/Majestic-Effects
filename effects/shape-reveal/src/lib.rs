//! # M_ShapeReveal
//!
//! (1.20.0) *Diffuse* scatters the edge: each pixel reads the wipe at a random point up to
//! Diffuse px away, so the edge breaks into a band of loose pixels (a diffusion wipe).
//!
//! A geometric transition: as *Transition Completion* goes from 0 to 100 %, the layer is wiped
//! away in a shape (a straight line, a clock hand, a growing iris, blinds or a checkerboard),
//! revealing what is below. An optional coloured line can ride along the edge.
//!
//! ## How it works
//!
//! Every pixel gets a **reveal value** `s` in 0–1 (when in the transition it disappears), and
//! the shared threshold reveal ([`majestic_core::transition`]) removes pixels with `s` below a
//! threshold that sweeps from just under 0 to just over 1, with a smoothstep soft edge. With
//! `d = P − Center` for pixel centre `P`, `a` the *Direction* (0° up, 90° right) and
//! `(u, v)` the offset turned into the direction's frame (`u` along it, `v` across):
//!
//! * **Linear**: `s = (u − u_min)/(u_max − u_min)`, the position along the direction measured
//!   between the frame's extreme corners: the edge travels across the frame in the direction.
//! * **Clock**: `s` = the angle of `d` measured clockwise from the direction, in turns: a
//!   hand sweeping once around Center.
//! * **Circle / Diamond / Rectangle / Star**: an iris growing from Center, with
//!   `s = shape(u, v) / max`: the shape's "radius function" (`√(u² + v²)`, `|u| + |v|`,
//!   `max(|dx|/W, |dy|/H)` with the frame's half sizes (a frame-shaped rectangle, which ignores
//!   the Direction), or a star's), divided by its largest value
//!   on the frame's border so the iris has just covered the frame at 100 %. The star is a
//!   star polygon with Count points (at least 2) and valleys at half the points' radius: the
//!   angle is folded into half a point's sector, `θ` in 0…π/n, where the star's edge runs
//!   straight from the tip `P = (1, 0)` to the valley `V = ½·(cos π/n, sin π/n)`. With `N`
//!   the edge's normal, `(ρ·sin π/n, 1 − ρ·cos π/n)` for `ρ = ½`, the ray at `θ` meets the
//!   edge at distance `R(θ) = N·P / N·(cos θ, sin θ)`, and the star's value is `r / R(θ)`:
//!   1 on the unit star, with straight sides at every size.
//! * **Blinds**: Linear's value repeated *Count* times, `s = fract(Count·t)`: every slat wipes
//!   at once.
//! * **Checkerboard**: squares of side `(u_max − u_min)/Count`; half of them (by the parity of
//!   their row + column) wipe during the first half of the transition and the rest in the
//!   second, each along the direction: `s = (parity + local u)/2`.
//!
//! *Reverse* uses `1 − s`: the iris closes towards Center instead of opening, the wipe runs
//! backwards and the clock turns anticlockwise.
//!
//! **Pixel-sized edges.** *Feather* and *Edge Width* are in pixels. They are turned into `s`
//! units with the rate at which `s` changes per pixel, `|∇s|`: `1/(u_max − u_min)` for Linear,
//! `Count` times that for Blinds, `1/(2·side)` for Checkerboard, `1/max` for the irises (`1/(max·W)` or `1/(max·H)` for the
//! Rectangle, whose value is already divided by the half sizes) and
//! `1/(2πr)` for Clock at distance `r` (capped near the centre). So a 20 px feather looks the
//! same in every shape.
//!
//! **Edge line.** With an *Edge Width*, a line of *Edge Color* is drawn over the cut,
//! `|d| < width/2` (antialiased over one pixel), so the wipe has a visible border. The
//! threshold margin includes it, so it is gone at 0 % and 100 %.

//!
//! **More controls.** *Transition* = Wipe On brings the layer in instead. *Width %* stretches the
//! irises across their direction; *Star Inner %* sets how deep the star's valleys are.
//! *Gradient %* adds a ramp along *Gradient Angle*, so parallel shapes also sweep. *Grunge* px
//! roughens the edge with noise (*Grunge Size*, *Grunge Speed*). The edge line has *Opacity*,
//! *Softness* and *Shift* (off the cut), and *Glow* adds light of *Glow Color* around it.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Blend, blend, light_alpha};
use majestic_core::fast;
use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup,
    slider,
};
use majestic_core::transition::{PROGRESS, bump, keep, progress, threshold};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const SHAPES: &[&str] = &[
    "Linear",
    "Clock",
    "Circle",
    "Diamond",
    "Rectangle",
    "Star",
    "Blinds",
    "Checkerboard",
];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("shape", "Shape", SHAPES, 0),
    angle("direction", "Direction", 90.0),
    point("center", "Center", [0.5, 0.5]),
    // Layer pixels.
    slider("feather", "Feather", 0.0, 0.0, 2000.0, 0.0, 300.0, 1),
    // Blinds and checkerboard squares across the frame; star points.
    slider("count", "Count", 8.0, 1.0, 200.0, 1.0, 50.0, 0),
    checkbox("reverse", "Reverse", false),
    // Layer pixels.
    slider("edgeWidth", "Edge Width", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    color("edgeColor", "Edge Color", [0.75, 0.0, 0.0, 1.0]),
    // 1.20.0: Layer pixels.
    slider("diffuse", "Diffuse", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    popup("transition", "Transition", &["Wipe Off", "Wipe On"], 0),
    slider("aspect", "Width %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("starInner", "Star Inner %", 50.0, 5.0, 100.0, 5.0, 100.0, 0),
    slider("gradient", "Gradient %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("gradientAngle", "Gradient Angle", 90.0),
    // Layer pixels.
    slider("grunge", "Grunge", 0.0, 0.0, 1000.0, 0.0, 200.0, 1),
    slider("grungeSize", "Grunge Size", 40.0, 2.0, 2000.0, 4.0, 300.0, 1),
    slider("grungeSpeed", "Grunge Speed", 0.0, 0.0, 100.0, 0.0, 10.0, 2),
    slider("edgeOpacity", "Edge Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("edgeSoftness", "Edge Softness", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    slider("edgeShift", "Edge Shift", 0.0, -1000.0, 1000.0, -100.0, 100.0, 1),
    slider("glow", "Edge Glow %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowWidth", "Glow Width", 40.0, 1.0, 2000.0, 1.0, 300.0, 1),
    color("glowColor", "Glow Color", [1.0, 1.0, 1.0, 1.0]),
    // 1.23.0
    slider("glowRed", "Glow Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowGreen", "Glow Width Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowBlue", "Glow Width Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowNoise", "Glow Noise %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("glowNoiseSpeed", "Glow Noise Speed", 2.0, 0.0, 100.0, 0.0, 10.0, 2),
    angle("rectAngle", "Rectangle Angle", 0.0),
    popup("checkerStyle", "Checker Style", &["Wipe Across", "Grow Squares"], 0),
    // Added in 1.24.
    slider("clockOpen", "Clock Wedge Opening %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("diffusePicture", "Diffuse Picture", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.shapereveal",
    name: "M_ShapeReveal",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Geometric transition: wipe the layer away with a line, clock hand, iris (circle, diamond, rectangle, star), blinds or checkerboard, with feather and an edge line.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Linear,
    Clock,
    Circle,
    Diamond,
    Rectangle,
    Star,
    Blinds,
    Checkerboard,
}

impl Shape {
    pub fn from_index(i: usize) -> Shape {
        match i {
            1 => Shape::Clock,
            2 => Shape::Circle,
            3 => Shape::Diamond,
            4 => Shape::Rectangle,
            5 => Shape::Star,
            6 => Shape::Blinds,
            7 => Shape::Checkerboard,
            _ => Shape::Linear,
        }
    }
}

/// Clock feathers are capped at this many `s` units near the centre (where a pixel spans a
/// large angle).
const MAX_SOFT: f32 = 0.25;

/// Everything about the wipe that doesn't depend on the pixel.
pub struct Wipe {
    shape: Shape,
    center: [f64; 2],
    /// Direction (along) and across unit vectors.
    along: [f32; 2],
    across: [f32; 2],
    /// Range of `u` over the frame.
    u_min: f32,
    inv_extent: f32,
    /// Half sizes for the rectangle.
    half: [f32; 2],
    count: f32,
    /// Direction angle in turns (clock start).
    start_turns: f32,
    /// 1 / the iris shape's largest value on the border.
    inv_norm: f32,
    /// Star: points (at least 2) and the edge normal over N·P (see the module docs).
    star_points: f32,
    star_normal: [f32; 2],
    reverse: bool,
    /// How much wider the irises are across their direction.
    stretch: f32,
    /// Cosine and sine of the rectangle's turn.
    pub rect_turn: [f32; 2],
    /// Checkerboard squares grow from their centres instead of wiping across.
    pub grow: bool,
    /// Clock: the share (0–0.5) of the turn covered by a second hand going the other way.
    pub fan: f32,
}

impl Wipe {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        shape: Shape,
        w: usize,
        h: usize,
        center: [f64; 2],
        direction_deg: f64,
        count: f64,
        reverse: bool,
        stretch: f32,
        inner: f64,
    ) -> Wipe {
        let a = direction_deg.to_radians();
        let along = [a.sin() as f32, -a.cos() as f32];
        let across = [-along[1], along[0]];
        let (wf, hf) = (w as f64, h as f64);
        let corners = [[0.0, 0.0], [wf, 0.0], [0.0, hf], [wf, hf]];
        let rel = |p: [f64; 2]| [(p[0] - center[0]) as f32, (p[1] - center[1]) as f32];
        let us: Vec<f32> = corners
            .iter()
            .map(|p| {
                let d = rel(*p);
                d[0] * along[0] + d[1] * along[1]
            })
            .collect();
        let u_min = us.iter().cloned().fold(f32::MAX, f32::min);
        let u_max = us.iter().cloned().fold(f32::MIN, f32::max);
        let extent = fast::max(u_max - u_min, 1e-3);
        let mut wipe = Wipe {
            shape,
            center,
            along,
            across,
            u_min,
            inv_extent: 1.0 / extent,
            half: [
                fast::max(w as f32 / 2.0, 0.5),
                fast::max(h as f32 / 2.0, 0.5),
            ],
            count: count.round().clamp(1.0, 200.0) as f32,
            start_turns: fast::atan2_turns(along[1], along[0]),
            inv_norm: 1.0,
            star_points: 2.0,
            star_normal: [1.0, 0.0],
            reverse,
            stretch,
            rect_turn: [1.0, 0.0],
            grow: false,
            fan: 0.0,
        };
        if shape == Shape::Star {
            let rho = inner;
            let n = (count.round().clamp(2.0, 200.0)) as f32;
            let half = std::f64::consts::PI / n as f64;
            let normal = [rho * half.sin(), 1.0 - rho * half.cos()];
            // N·P with P = (1, 0).
            let np = normal[0];
            wipe.star_points = n;
            wipe.star_normal = [(normal[0] / np) as f32, (normal[1] / np) as f32];
        }
        if matches!(
            shape,
            Shape::Circle | Shape::Diamond | Shape::Rectangle | Shape::Star
        ) {
            // The iris value is positively homogeneous in the offset, so its largest value on
            // the frame is on the border: sample the border densely (and the corners).
            let mut m = 1e-6f32;
            let n = 1024;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                for p in [[t * wf, 0.0], [t * wf, hf], [0.0, t * hf], [wf, t * hf]] {
                    let d = rel(p);
                    m = fast::max(m, wipe.iris(d));
                }
            }
            // A little over, so the iris has covered the frame just before 100 %.
            wipe.inv_norm = 1.0 / (m * 1.002);
        }
        wipe
    }

    /// Turns the rectangle by `degrees` clockwise. Call before rendering.
    pub fn turn_rectangle(&mut self, degrees: f64, w: usize, h: usize) {
        let a = (degrees % 360.0).to_radians();
        if self.shape != Shape::Rectangle || a == 0.0 || !a.is_finite() {
            return;
        }
        self.rect_turn = [a.cos() as f32, a.sin() as f32];
        // It has to grow until the corners of the frame are inside.
        let corners = [[0.0, 0.0], [w as f64, 0.0], [0.0, h as f64], [w as f64, h as f64]];
        let m = corners.iter().map(|p| self.iris([(p[0] - self.center[0]) as f32, (p[1] - self.center[1]) as f32])).fold(1e-6, fast::max);
        self.inv_norm = 1.0 / (m * 1.002);
    }

    /// Offset `d` in the turned rectangle's frame.
    #[inline(always)]
    fn turned(&self, d: [f32; 2]) -> [f32; 2] {
        let [c, s] = self.rect_turn;
        [d[0] * c + d[1] * s, d[1] * c - d[0] * s]
    }

    /// The raw iris value of offset `d` (before normalising).
    #[inline(always)]
    fn iris(&self, d: [f32; 2]) -> f32 {
        let u = d[0] * self.along[0] + d[1] * self.along[1];
        let v = (d[0] * self.across[0] + d[1] * self.across[1]) / self.stretch;
        match self.shape {
            Shape::Diamond => u.abs() + v.abs(),
            Shape::Rectangle => {
                let d = self.turned(d);
                fast::max(d[0].abs() / (self.half[0] * self.stretch), d[1].abs() / self.half[1])
            }
            Shape::Star => {
                let r = (u * u + v * v).sqrt();
                // Position within the point's sector (0 at a tip, ½ at a valley), folded to
                // half a sector, as an angle in turns.
                let phi = fast::atan2_turns(v, u) * self.star_points;
                let f = phi - phi.floor();
                let theta = fast::min(f, 1.0 - f) / self.star_points;
                let (cos, sin) = (fast::sin_turns(theta + 0.25), fast::sin_turns(theta));
                r * (self.star_normal[0] * cos + self.star_normal[1] * sin)
            }
            _ => (u * u + v * v).sqrt(),
        }
    }

    /// The reveal value `s` (0–1) at buffer point (`x`, `y`) and its rate of change per pixel.
    #[inline(always)]
    pub fn at(&self, x: f64, y: f64) -> (f32, f32) {
        let d = [(x - self.center[0]) as f32, (y - self.center[1]) as f32];
        let u = d[0] * self.along[0] + d[1] * self.along[1];
        let t = fast::clamp((u - self.u_min) * self.inv_extent, 0.0, 1.0);
        let (s, rate) = match self.shape {
            Shape::Linear => (t, self.inv_extent),
            Shape::Blinds => {
                let k = t * self.count;
                (
                    fast::clamp(k - k.floor(), 0.0, 1.0),
                    self.inv_extent * self.count,
                )
            }
            Shape::Checkerboard => {
                let v = d[0] * self.across[0] + d[1] * self.across[1];
                let cell = self.count * self.inv_extent;
                let (cu, cv) = ((u - self.u_min) * cell, v * cell);
                let (fu, fv) = (cu.floor(), cv.floor());
                let parity = ((fu as i64 + fv as i64) & 1) as f32;
                if self.grow {
                    let from_centre = 2.0 * fast::max((cu - fu - 0.5).abs(), (cv - fv - 0.5).abs());
                    ((parity + fast::clamp(from_centre, 0.0, 1.0)) * 0.5, cell)
                } else {
                    ((parity + fast::clamp(cu - fu, 0.0, 1.0)) * 0.5, 0.5 * cell)
                }
            }
            Shape::Clock => {
                let a = fast::atan2_turns(d[1], d[0]) - self.start_turns;
                let r = (d[0] * d[0] + d[1] * d[1]).sqrt();
                let turn = fast::clamp(a - a.floor(), 0.0, 1.0);
                let rate = 1.0 / (std::f32::consts::TAU * fast::max(r, 0.5));
                let c = self.fan;
                if c <= 0.0 {
                    (turn, rate)
                } else if turn <= 1.0 - c {
                    (turn / (1.0 - c), rate / (1.0 - c))
                } else {
                    ((1.0 - turn) / c, rate / c)
                }
            }
            Shape::Rectangle => {
                // max(|dx|/W, |dy|/H) changes by 1/W or 1/H per pixel, whichever term wins.
                let d = self.turned(d);
                let (rx, ry) = (d[0].abs() / (self.half[0] * self.stretch), d[1].abs() / self.half[1]);
                let (v, per_px) = if rx >= ry {
                    (rx, 1.0 / (self.half[0] * self.stretch))
                } else {
                    (ry, 1.0 / self.half[1])
                };
                (
                    fast::clamp(v * self.inv_norm, 0.0, 1.0),
                    self.inv_norm * per_px,
                )
            }
            _ => (
                fast::clamp(self.iris(d) * self.inv_norm, 0.0, 1.0),
                self.inv_norm,
            ),
        };
        (if self.reverse { 1.0 - s } else { s }, rate)
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, d: f64, lo: f64, hi: f64| fin(p.f(id), d).clamp(lo, hi) as f32;
    let mut prog = progress(p.f("progress"));
    if p.e("transition") == 1 {
        prog = 1.0 - prog;
    }
    if w == 0 || h == 0 || prog <= 0.0 {
        return Ok(());
    }
    if prog >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let c = p.point("center", [w as f64, h as f64]);
    let center = if c[0].is_finite() && c[1].is_finite() {
        [c[0].clamp(-1e7, 1e7), c[1].clamp(-1e7, 1e7)]
    } else {
        [w as f64 / 2.0, h as f64 / 2.0]
    };
    let mut wipe = Wipe::new(
        Shape::from_index(p.e("shape")),
        w,
        h,
        center,
        p.f("direction"),
        p.f("count"),
        p.b("reverse"),
        num("aspect", 100.0, 10.0, 1000.0) / 100.0,
        fin(p.f("starInner"), 50.0).clamp(5.0, 100.0) / 100.0,
    );
    wipe.turn_rectangle(p.f("rectAngle"), w, h);
    wipe.grow = p.e("checkerStyle") == 1;
    wipe.fan = num("clockOpen", 0.0, 0.0, 100.0) / 200.0;
    let push = (fin(p.f("diffusePicture") * frame.scale, 0.0).clamp(0.0, 1000.0)) as f32;
    let picture = (push > 0.0).then(|| majestic_core::par::to_vec(frame.pixels));
    let feather = (p.f("feather") * frame.scale) as f32;
    let diffuse = {
        let v = p.f("diffuse") * frame.scale;
        if v.is_finite() { v.clamp(0.0, 1000.0) as f32 } else { 0.0 }
    };
    let edge = (p.f("edgeWidth") * frame.scale) as f32;
    let ec = p.color("edgeColor");
    let ea = fast::clamp(ec[3], 0.0, 1.0) * num("edgeOpacity", 100.0, 0.0, 100.0) / 100.0;
    let px = |id: &str, d: f64, lo: f64, hi: f64| (fin(p.f(id) * frame.scale, d).clamp(lo, hi)) as f32;
    let edge_soft = px("edgeSoftness", 0.0, 0.0, 4000.0);
    let shift = px("edgeShift", 0.0, -4000.0, 4000.0);
    let glow = num("glow", 0.0, 0.0, 1000.0) / 100.0;
    let glow_w = px("glowWidth", 40.0, 1.0, 8000.0);
    let gc = p.color("glowColor").map(|v| if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 });
    let widths = ["glowRed", "glowGreen", "glowBlue"].map(|id| num(id, 100.0, 0.0, 1000.0) / 100.0);
    let widest = widths.into_iter().fold(0.0, fast::max);
    // Flicker along the glow: moving noise, on a coarse grid.
    let glow_noise = num("glowNoise", 0.0, 0.0, 400.0) / 100.0;
    let sparkle = (glow > 0.0 && glow_noise > 0.0).then(|| {
        let size = fast::max(glow_w * 0.5, 4.0);
        let z = (fin(time, 0.0) * f64::from(num("glowNoiseSpeed", 2.0, 0.0, 100.0))) % 4096.0;
        let noise = Gradient::new(0x910f);
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 4.0), |x, y| {
            [(noise.fbm(x / size, y / size, z as f32, 2.0, 0.5) * 2.0).clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
        })
    });
    let gradient = num("gradient", 0.0, 0.0, 1000.0) / 100.0;
    let ramp = (fin(p.f("gradientAngle"), 90.0) % 360.0).to_radians();
    let ramp = [ramp.sin() as f32, -ramp.cos() as f32];
    // The ramp runs 0 to 1 across the frame along its angle.
    let span = fast::max(ramp[0].abs() * w as f32 + ramp[1].abs() * h as f32, 1.0);
    let grunge = px("grunge", 0.0, 0.0, 4000.0);
    let rough = (grunge > 0.0).then(|| {
        let size = px("grungeSize", 40.0, 2.0, 8000.0).max(2.0);
        let z = (fin(time, 0.0) * fin(p.f("grungeSpeed"), 0.0).clamp(0.0, 100.0)) % 4096.0;
        let noise = Gradient::new(0x6a7);
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 4.0), |x, y| {
            [(noise.fbm(x / size, y / size, z as f32, 3.0, 0.6) * 2.0).clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
        })
    });
    let (cx0, cy0) = (w as f32 / 2.0, h as f32 / 2.0);
    let extras = gradient > 0.0 || shift != 0.0 || glow > 0.0 || grunge > 0.0 || picture.is_some();

    // The loop is built twice, so the plain wipe pays nothing for the extra controls.
    macro_rules! wipe_rows {
        ($extra:literal) => {
            majestic_core::par::rows(frame.pixels, w, |y0, band| {
                for (y, row) in band
                    .chunks_exact_mut(w)
                    .enumerate()
                    .map(|(i, r)| (y0 + i, r))
                {
                    let yc = y as f64 + 0.5;
                    for (x, o) in row.iter_mut().enumerate() {
                        // Diffuse: each pixel reads the wipe at a random point up to Diffuse px away, so
                        // the edge breaks into scattered pixels (a diffusion wipe).
                        let (jx, jy) = if diffuse > 0.0 {
                            let hh = majestic_core::noise::hash2(x as u32, y as u32, 0xd1f5);
                            let r = diffuse * majestic_core::noise::unit(majestic_core::noise::hash32(hh)).sqrt();
                            let a = majestic_core::noise::unit(hh) * std::f64::consts::TAU as f32;
                            (f64::from(r * a.cos()), f64::from(r * a.sin()))
                        } else {
                            (0.0, 0.0)
                        };
                        let (mut s, mut rate) = wipe.at(x as f64 + 0.5 + jx, yc + jy);
                        if $extra && gradient > 0.0 {
                            let along = ((x as f32 + 0.5 - cx0) * ramp[0] + (y as f32 + 0.5 - cy0) * ramp[1]) / span + 0.5;
                            s = (s + gradient * along) / (1.0 + gradient);
                            rate = (rate + gradient / span) / (1.0 + gradient);
                        }
                        let soft = fast::min(feather * rate, MAX_SOFT);
                        // The edge line, and one pixel to antialias it, in s units.
                        let (half_line, aa) = if edge > 0.0 {
                            (
                                fast::min(0.5 * edge * rate, MAX_SOFT),
                                fast::min(rate * edge_soft.max(1.0), MAX_SOFT),
                            )
                        } else {
                            (0.0, 0.0)
                        };
                        let shifted = if $extra { fast::clamp(shift * rate, -MAX_SOFT, MAX_SOFT) } else { 0.0 };
                        let halo = if $extra && glow > 0.0 { fast::min(glow_w * widest * rate, MAX_SOFT) } else { 0.0 };
                        let rag = if $extra { fast::min(grunge * rate, MAX_SOFT) } else { 0.0 };
                        if let (true, Some(f)) = ($extra, &rough) {
                            s += rag * f.get(y * w + x).map_or(0.0, |v| v[0]);
                        }
                        // The threshold reaches past everything drawn, so both ends stay exact.
                        let extra = if half_line > 0.0 { half_line + 0.5 * aa + shifted.abs() } else { 0.0 };
                        let extra = if halo > 0.0 { fast::max(extra, halo + shifted.abs()) } else { extra };
                        let d = s - threshold(prog, 0.5 * soft + extra + rag);
                        let k = keep(d, soft);
                        // Diffuse Picture: near the edge the picture is read from scattered points.
                        if let (true, Some(src)) = ($extra, &picture) {
                            let near = fast::clamp(1.0 - d.abs() / fast::max(push * rate, 1e-6), 0.0, 1.0);
                            if near > 0.0 {
                                let hh = majestic_core::noise::hash2(x as u32, y as u32, 0x9d1f);
                                let jump = |h: u32| (majestic_core::noise::unit(h) - 0.5) * 2.0 * push * near;
                                let sx = (x as f32 + 0.5 + jump(hh)).clamp(0.0, (w - 1) as f32) as usize;
                                let sy = (y as f32 + 0.5 + jump(majestic_core::noise::hash32(hh))).clamp(0.0, (h - 1) as f32) as usize;
                                *o = src[sy * w + sx];
                            }
                        }
                        let mut out = [o[0] * k, o[1] * k, o[2] * k, o[3] * k];
                        if half_line > 0.0 {
                            // Coverage of the line: inside |d| < half width, antialiased over a pixel.
                            let la = keep(half_line - (d - shifted).abs(), aa) * ea;
                            if la > 0.0 {
                                // The line laid over the pixel ("over" compositing, premultiplied).
                                let inv = 1.0 - la;
                                out = [
                                    ec[0] * la + out[0] * inv,
                                    ec[1] * la + out[1] * inv,
                                    ec[2] * la + out[2] * inv,
                                    la + out[3] * inv,
                                ];
                            }
                        }
                        if $extra && halo > 0.0 {
                            let mut g = glow * o[3];
                            if let Some(f) = &sparkle {
                                g *= fast::max(1.0 + glow_noise * f.get(y * w + x).map_or(0.0, |v| v[0]), 0.0);
                            }
                            // Each colour reaches its own share of the widest.
                            let l = [0, 1, 2].map(|c| if widths[c] > 0.0 { gc[c] * g * bump((d - shifted) * widest / (halo * widths[c])) } else { 0.0 });
                            if l[0] + l[1] + l[2] > 0.0 {
                                out = blend(out, [l[0], l[1], l[2], light_alpha(l)], Blend::Add);
                            }
                        }
                        *o = out;
                    }
                }
            });
        };
    }
    if extras {
        wipe_rows!(true);
    } else {
        wipe_rows!(false);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
