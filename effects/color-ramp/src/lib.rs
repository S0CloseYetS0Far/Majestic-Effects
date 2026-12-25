//! # M_ColorRamp
//!
//! A gradient generator: linear, radial, conical, diamond or reflected gradients between two
//! or three colours, repeated or mirrored, dithered against banding, and laid over the layer
//! with the shared generator composite modes ([`majestic_core::fill`]).
//!
//! ## How it works
//!
//! 1. **Gradient position `t`.** With `A` the *Start Point*, `B` the *End Point`, `e = B − A`
//!    and `d = P − A` for pixel centre `P`:
//!    * **Linear**: the projection of `d` on `e`, `t = (d·e) / |e|²`: 0 at A, 1 at B, constant
//!      along lines perpendicular to `e`.
//!    * **Reflected**: `|t|` of Linear, so the ramp runs out both ways from A.
//!    * **Radial**: `t = |d| / |e|`: circles around A, reaching the end colour at B's distance.
//!    * **Conical**: the angle of `d` measured from the direction of `e`, in turns,
//!      `t = (atan2(d) − atan2(e)) mod 1`: a colour wheel sweep around A, starting at B.
//!    * **Diamond**: in the frame along `e` (`u = d·e/|e|²`, `v = d×e/|e|²`), `t = |u| + |v|`: a
//!      square turned to point at B, reaching the end colour at B.
//! 2. **Offset and repeat.** `t` is shifted by `−Offset` (animate it to scroll the gradient),
//!    then outside 0–1 it is clamped (*None*), wrapped `t − ⌊t⌋` (*Repeat*) or folded back and
//!    forth `1 − |(t mod 2) − 1|` (*Mirror*, no seams).
//! 3. **Colour.** The colours are interpolated **premultiplied** (as CSS and SVG gradients are),
//!    so a fade to a transparent colour doesn't darken in the middle. With *Use Middle Color* the
//!    ramp has three stops: Start Color at 0, Middle Color at *Middle Position* and End Color
//!    at 1. *Smooth* interpolation eases each segment with `3s² − 2s³`, softening the visible
//!    "kink" at a stop.
//! 4. **Dither.** Adding triangular noise of about one 8-bit step (`(u₁ + u₂ − 1)/255`, the
//!    standard TPDF dither) before the 8-bit project quantises the colour breaks the visible
//!    bands of a slow gradient into invisible fine grain. In 32 bpc projects, set *Dither* to 0.
//! 5. **Composite.** Replace, Fill Layer Shape, Multiply, Screen or Overlay, with *Opacity*.
//!
//! ## Bounds
//!
//! The gradient fills the layer's buffer. Put it on a solid (Replace) for a full-frame
//! background, on text or a shape with *Fill Layer Shape* for gradient fills, or on an
//! adjustment layer with a blend mode to grade everything below.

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

use majestic_core::fast;
use majestic_core::fill::{Composite, LSB_8, MODES, combine, composite, tpdf};
use majestic_core::finish::hue_sat;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider,
};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    popup(
        "shape",
        "Shape",
        &["Linear", "Radial", "Conical", "Diamond", "Reflected"],
        0,
    ),
    point("start", "Start Point", [0.5, 0.0]),
    point("end", "End Point", [0.5, 1.0]),
    color("startColor", "Start Color", [1.0, 1.0, 1.0, 1.0]),
    color("endColor", "End Color", [0.0, 0.0, 0.0, 1.0]),
    checkbox("useMiddle", "Use Middle Color", false),
    color("middleColor", "Middle Color", [0.75, 0.2, 0.45, 1.0]),
    slider("middle", "Middle Position", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("interpolation", "Interpolation", &["Linear", "Smooth"], 0),
    popup("repeat", "Repeat", &["None", "Repeat", "Mirror"], 0),
    // Percent of the start-to-end distance.
    slider(
        "offset", "Offset", 0.0, -100_000.0, 100_000.0, -100.0, 100.0, 1,
    ),
    // Percent of one 8-bit step.
    slider("dither", "Dither", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("composite", "Composite", MODES, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("inner", "Inner Radius %", 0.0, 0.0, 99.0, 0.0, 99.0, 1),
    slider("relWidth", "Relative Width %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    checkbox("swapColors", "Swap Colors", false),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("darks", "Offset Darks %", 0.0, -800.0, 200.0, -100.0, 100.0, 1),
    slider("saturation", "Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("hue", "Hue Shift", 0.0),
    slider("noise", "Grain %", 0.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    checkbox("useMiddle2", "Use Middle Color 2", false),
    color("middleColor2", "Middle Color 2", [0.5, 0.5, 0.5, 1.0]),
    slider("middle2", "Middle Position 2", 25.0, 0.0, 100.0, 0.0, 100.0, 1),
    checkbox("useMiddle3", "Use Middle Color 3", false),
    color("middleColor3", "Middle Color 3", [0.2, 0.2, 0.2, 1.0]),
    slider("middle3", "Middle Position 3", 75.0, 0.0, 100.0, 0.0, 100.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.colorramp",
    name: "M_ColorRamp",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Gradient generator: linear, radial, conical, diamond or reflected ramps between two or three colours, with repeat, mirror, dither and blend modes.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Linear,
    Radial,
    Conical,
    Diamond,
    Reflected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    None,
    Repeat,
    Mirror,
}

/// Gradient position `t` (before offset and repeat) of offset `d` from the start, for the
/// start-to-end vector `e` with `inv = 1/|e|²` and `e_turns` = the angle of `e` in turns.
#[inline(always)]
pub fn position(shape: Shape, d: [f32; 2], e: [f32; 2], inv: f32, e_turns: f32) -> f32 {
    match shape {
        Shape::Linear => (d[0] * e[0] + d[1] * e[1]) * inv,
        Shape::Reflected => ((d[0] * e[0] + d[1] * e[1]) * inv).abs(),
        Shape::Radial => ((d[0] * d[0] + d[1] * d[1]) * inv).sqrt(),
        Shape::Conical => {
            let t = fast::atan2_turns(d[1], d[0]) - e_turns;
            t - t.floor()
        }
        Shape::Diamond => {
            ((d[0] * e[0] + d[1] * e[1]) * inv).abs() + ((d[0] * e[1] - d[1] * e[0]) * inv).abs()
        }
    }
}

/// `t` brought into 0..1 by `mode`.
#[inline(always)]
pub fn wrap(t: f32, mode: Repeat) -> f32 {
    match mode {
        Repeat::None => fast::clamp(t, 0.0, 1.0),
        Repeat::Repeat => fast::clamp(t - t.floor(), 0.0, 1.0),
        Repeat::Mirror => {
            let m = t - 2.0 * (t * 0.5).floor();
            fast::clamp(1.0 - (m - 1.0).abs(), 0.0, 1.0)
        }
    }
}

/// The colour stops, premultiplied.
pub struct Ramp {
    stops: [[f32; 4]; 3],
    /// Middle position, or `None` for two colours.
    middle: Option<f32>,
    smooth: bool,
    /// With more than one middle colour: every stop as (position, colour), in order.
    many: Vec<(f32, [f32; 4])>,
}

fn premultiply(c: [f32; 4]) -> [f32; 4] {
    let a = fast::clamp(c[3], 0.0, 1.0);
    [c[0] * a, c[1] * a, c[2] * a, a]
}

impl Ramp {
    pub fn new(
        start: [f32; 4],
        middle: Option<([f32; 4], f32)>,
        end: [f32; 4],
        smooth: bool,
    ) -> Ramp {
        let mid = middle.map_or(start, |m| m.0);
        Ramp {
            stops: [premultiply(start), premultiply(mid), premultiply(end)],
            middle: middle.map(|m| fast::clamp(m.1, 1e-4, 1.0 - 1e-4)),
            smooth,
            many: Vec::new(),
        }
    }

    /// Further middle colours, each at its position, beside the ones given to [`Ramp::new`].
    pub fn add(&mut self, extra: &[([f32; 4], f32)]) {
        if extra.is_empty() {
            return;
        }
        let [s, m, e] = self.stops;
        let mut all = vec![(0.0, s)];
        all.extend(self.middle.map(|p| (p, m)));
        all.extend(extra.iter().map(|(c, at)| (fast::clamp(*at, 1e-4, 1.0 - 1e-4), premultiply(*c))));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.push((1.0, e));
        self.many = all;
    }

    /// [`Ramp::at`] with more stops than three: between the pair around `t`. Kept out of line so
    /// that the usual two or three colours stay cheap.
    #[inline(never)]
    fn among_many(&self, t: f32) -> [f32; 4] {
        let next = self.many.iter().position(|k| t < k.0).unwrap_or(self.many.len().saturating_sub(1)).max(1);
        let (p, a) = self.many.get(next - 1).copied().unwrap_or((0.0, [0.0; 4]));
        let (q, b) = self.many.get(next).copied().unwrap_or((1.0, [0.0; 4]));
        let mut f = fast::clamp((t - p) / fast::max(q - p, 1e-6), 0.0, 1.0);
        if self.smooth {
            f = f * f * (3.0 - 2.0 * f);
        }
        [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * f)
    }

    /// The premultiplied colour at `t` (0..1).
    #[inline(always)]
    pub fn at(&self, t: f32) -> [f32; 4] {
        if !self.many.is_empty() {
            return self.among_many(t);
        }
        let [s, m, e] = &self.stops;
        let (a, b, mut f) = match self.middle {
            None => (s, e, t),
            Some(p) if t < p => (s, m, t / p),
            Some(p) => (m, e, (t - p) / (1.0 - p)),
        };
        if self.smooth {
            f = f * f * (3.0 - 2.0 * f);
        }
        [
            a[0] + (b[0] - a[0]) * f,
            a[1] + (b[1] - a[1]) * f,
            a[2] + (b[2] - a[2]) * f,
            a[3] + (b[3] - a[3]) * f,
        ]
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let opacity = (p.f("opacity") / 100.0) as f32;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let size = [w as f64, h as f64];
    let a = p.point("start", size);
    let b = p.point("end", size);
    if !(a.iter().chain(&b).all(|v| v.is_finite())) {
        return Ok(());
    }
    let shape = match p.e("shape") {
        1 => Shape::Radial,
        2 => Shape::Conical,
        3 => Shape::Diamond,
        4 => Shape::Reflected,
        _ => Shape::Linear,
    };
    let repeat = match p.e("repeat") {
        1 => Repeat::Repeat,
        2 => Repeat::Mirror,
        _ => Repeat::None,
    };
    // Coordinates relative to the start point, in f64 until they are small.
    let e = [(b[0] - a[0]) as f32, (b[1] - a[1]) as f32];
    let len2 = e[0] * e[0] + e[1] * e[1];
    // A start and end on top of each other: a gradient of length one thousandth of a pixel.
    let (e, len2) = if len2 > 1e-6 && len2.is_finite() {
        (e, len2)
    } else {
        ([0.0, 1e-3], 1e-6)
    };
    let inv = 1.0 / len2;
    let e_turns = fast::atan2_turns(e[1], e[0]);
    let offset = (p.f("offset") / 100.0) as f32;
    let middle = if p.b("useMiddle") {
        Some((p.color("middleColor"), (p.f("middle") / 100.0) as f32))
    } else {
        None
    };
    let fin = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        if v.is_finite() { v.clamp(lo, hi) as f32 } else { fb as f32 }
    };
    let gain = fin("brightness", 100.0, 0.0, 1000.0) / 100.0;
    let lift = fin("darks", 0.0, -800.0, 200.0) / 100.0;
    let sat = fin("saturation", 100.0, 0.0, 800.0) / 100.0;
    let hue = fin("hue", 0.0, -1e6, 1e6);
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(f64::from(hue), sat));
    // Grading the stops grades the whole ramp.
    let graded = |mut c: [f32; 4]| {
        if let Some(m) = &turned {
            let v = [c[0], c[1], c[2]];
            for i in 0..3 {
                c[i] = (m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]).max(0.0);
            }
        }
        if gain != 1.0 || lift != 0.0 {
            for v in c.iter_mut().take(3) {
                *v = (*v * gain + lift * (1.0 - *v).max(0.0)).max(0.0);
            }
        }
        c
    };
    let (mut first, mut last) = (graded(p.color("startColor")), graded(p.color("endColor")));
    if p.b("swapColors") {
        std::mem::swap(&mut first, &mut last);
    }
    let middle = middle.map(|(c, at)| (graded(c), at));
    let inner = fin("inner", 0.0, 0.0, 99.0) / 100.0;
    let rel = fin("relWidth", 100.0, 1.0, 1000.0) / 100.0;
    let noise = fin("noise", 0.0, 0.0, 400.0) / 100.0;
    let under = fin("bgBrightness", 100.0, 0.0, 1000.0) / 100.0;
    let mut ramp = Ramp::new(
        first,
        middle,
        last,
        p.e("interpolation") == 1,
    );
    let extra: Vec<([f32; 4], f32)> = [("useMiddle2", "middleColor2", "middle2", 25.0), ("useMiddle3", "middleColor3", "middle3", 75.0)]
        .into_iter()
        .filter(|m| p.b(m.0))
        .map(|(_, c, at, fb)| (graded(p.color(c)), fin(at, fb, 0.0, 100.0) / 100.0))
        .collect();
    ramp.add(&extra);
    let dither = (p.f("dither") / 100.0) as f32 * LSB_8;
    let mode = p.e("composite").min(MODES.len() - 1);

    // None of inner radius, relative width, noise or the new modes: the short loop.
    if inner == 0.0 && rel == 1.0 && noise == 0.0 && mode < 5 && under == 1.0 {
        let mode = Composite::from_index(mode);
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (y, row) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + i, r)) {
                let dy = (y as f64 + 0.5 - a[1]) as f32;
                for (x, o) in row.iter_mut().enumerate() {
                    let dx = (x as f64 + 0.5 - a[0]) as f32;
                    let t = wrap(position(shape, [dx, dy], e, inv, e_turns) - offset, repeat);
                    let c = ramp.at(t);
                    // Back to straight colour for compositing, plus dither.
                    let ia = if c[3] > 0.0 { 1.0 / c[3] } else { 0.0 };
                    let n = if dither > 0.0 { tpdf(x as u32, y as u32, 0x2545_f491) * dither } else { 0.0 };
                    let g = [c[0] * ia + n, c[1] * ia + n, c[2] * ia + n, c[3]];
                    *o = composite(*o, g, mode, opacity);
                }
            }
        });
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let dy = (y as f64 + 0.5 - a[1]) as f32;
            for (x, o) in row.iter_mut().enumerate() {
                let dx = (x as f64 + 0.5 - a[0]) as f32;
                let mut d = [dx, dy];
                // Relative Width stretches Radial and Diamond across the start-to-end line.
                if rel != 1.0 && matches!(shape, Shape::Radial | Shape::Diamond) {
                    let along = (d[0] * e[0] + d[1] * e[1]) * inv;
                    d = [e[0] * along + (d[0] - e[0] * along) / rel, e[1] * along + (d[1] - e[1] * along) / rel];
                }
                let mut at = position(shape, d, e, inv, e_turns);
                if inner != 0.0 {
                    at = (at - inner) / (1.0 - inner);
                }
                let t = wrap(at - offset, repeat);
                let c = ramp.at(t);
                // Back to straight colour for compositing, plus dither.
                let ia = if c[3] > 0.0 { 1.0 / c[3] } else { 0.0 };
                let n = if dither > 0.0 {
                    tpdf(x as u32, y as u32, 0x2545_f491) * dither
                } else {
                    0.0
                };
                let mut g = [c[0] * ia + n, c[1] * ia + n, c[2] * ia + n, c[3]];
                if noise > 0.0 {
                    let grain = tpdf(x as u32, y as u32, 0x7a3c_11d9) * noise * 0.25;
                    g = [g[0] + grain, g[1] + grain, g[2] + grain, g[3]];
                }
                *o = combine(*o, g, mode, opacity, under);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
