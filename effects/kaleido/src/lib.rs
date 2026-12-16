//! # M_Kaleido
//!
//! A mirror kaleidoscope: the plane is folded into one small cell by reflections, and every
//! point shows the picture at its folded position.
//!
//! * **Radial**: *Segments* wedges around *Center*; each odd wedge is the mirror image of its
//!   neighbour, so the seams match.
//! * **Triangles**: the reflection group of an equilateral triangle (three mirrors at 60°, the
//!   classic three-mirror kaleidoscope). A point is first moved into one cell of the
//!   group's translation lattice (`(0, √3)` and `(1.5, √3/2)` triangle sides), then reflected
//!   across whichever triangle side it lies outside of until it is inside.
//! * **Squares**: two pairs of mirrors: each coordinate folded with a triangle wave of period
//!   2 × *Size*.
//! * **Diamonds**: Squares turned 45°.
//! * **Octagons**: Squares also folded across their diagonals: eight mirrors per cell.
//! * **Polar Wrap**: the picture wrapped into a disc around *Center*: its width runs around
//!   each of the *Segments* wedges (odd wedges mirrored, so the seams match) and its height
//!   outward from the centre (top row at the centre, bottom row at *Cell Size* px), the look of
//!   a picture seen in a cylindrical mirror. *Source* shifts what is wrapped, *Rotation* spins it.
//!
//! The folded point `f` (in cell units) reads the picture at `Source + R(Rotation)·f·Size`:
//! move *Source* to choose what is reflected, animate *Rotation* to spin it.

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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Radial", "Triangles", "Squares", "Diamonds", "Octagons", "Polar Wrap"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Kaleidoscope", MODES, 0),
    point("center", "Center", [0.5, 0.5]),
    point("source", "Source", [0.5, 0.5]),
    slider("segments", "Segments (Radial)", 6.0, 2.0, 64.0, 2.0, 24.0, 0),
    slider("size", "Cell Size", 200.0, 2.0, 20_000.0, 10.0, 1000.0, 1),
    angle("rotation", "Rotation", 0.0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.kaleido",
    name: "M_Kaleido",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Mirror kaleidoscopes: radial wedges, equilateral triangles, squares, diamonds, octagons or a polar wrap, with a movable, spinnable source.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

const H: f32 = 0.866_025_4; // √3 / 2

/// A triangle wave of period 2: 0 at even integers, 1 at odd ones.
pub fn fold(v: f32) -> f32 {
    (v - 2.0 * (v / 2.0).round()).abs()
}

/// `p` (in triangle-side units) folded into the triangle (0,0), (1,0), (½, √3/2).
pub fn fold_triangle(p: [f32; 2]) -> [f32; 2] {
    // Into one cell of the translation lattice T1 = (0, √3), T2 = (1.5, √3/2).
    let b = p[0] / 1.5;
    let a = (p[1] - b * H) / (2.0 * H);
    let (a, b) = (a - a.floor(), b - b.floor());
    let mut q = [b * 1.5, a * 2.0 * H + b * H];
    for _ in 0..16 {
        let mut moved = false;
        if q[1] < 0.0 {
            q[1] = -q[1];
            moved = true;
        }
        // Side A–C (through the origin), inward normal (√3/2, −½).
        let d = q[0] * H - q[1] * 0.5;
        if d < 0.0 {
            q = [q[0] - 2.0 * d * H, q[1] + d];
            moved = true;
        }
        // Side B–C (through (1, 0)), inward normal (−√3/2, −½).
        let d = -(q[0] - 1.0) * H - q[1] * 0.5;
        if d < 0.0 {
            q = [q[0] + 2.0 * d * H, q[1] + d];
            moved = true;
        }
        if !moved {
            break;
        }
    }
    q
}

/// The folded position, in cell units, of offset `d` (buffer pixels from Center).
pub fn folded(mode: usize, d: [f32; 2], size: f32, segments: f32) -> [f32; 2] {
    let u = [d[0] / size, d[1] / size];
    match mode {
        1 => {
            // Centre the triangle on the cell's centroid so the Source sits in its middle.
            let q = fold_triangle([u[0] + 0.5, u[1] + H / 3.0]);
            [q[0] - 0.5, q[1] - H / 3.0]
        }
        2 => [fold(u[0]) - 0.5, fold(u[1]) - 0.5],
        4 => {
            // Squares folded across their diagonal as well: eight mirrors per cell.
            let (a, b) = (fold(u[0]) - 0.5, fold(u[1]) - 0.5);
            if a.abs() < b.abs() { [b, a] } else { [a, b] }
        }
        3 => {
            let s = std::f32::consts::FRAC_1_SQRT_2;
            let r = [(u[0] + u[1]) * s, (u[1] - u[0]) * s];
            [fold(r[0]) - 0.5, fold(r[1]) - 0.5]
        }
        _ => {
            let r = (u[0] * u[0] + u[1] * u[1]).sqrt();
            let seg = 1.0 / segments.max(2.0);
            let ang = atan2_turns(u[1], u[0]).rem_euclid(1.0);
            let i = (ang / seg).floor();
            let mut a = ang - i * seg;
            if (i as i64) % 2 == 1 {
                a = seg - a;
            }
            [r * sin_turns(a + 0.25), r * sin_turns(a)]
        }
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let size = (fin(p.f("size"), 200.0).max(2.0) * s) as f32;
    let segments = fin(p.f("segments"), 6.0).clamp(2.0, 64.0).round() as f32;
    let mode = p.e("mode");
    let c = p.point("center", [w as f64, h as f64]);
    let src_pt = p.point("source", [w as f64, h as f64]);
    let rot = (fin(p.f("rotation"), 0.0) / 360.0) as f32;
    let (sn, cs) = (sin_turns(rot), sin_turns(rot + 0.25));
    let (cx, cy, sx, sy) = (c[0] as f32, c[1] as f32, src_pt[0] as f32, src_pt[1] as f32);
    // Radial works in pixels (cell = 1 px), the tilings in cells.
    let unit = if mode == 0 { 1.0 } else { size };
    let edge = if p.e("edges") == 1 { Edge::Repeat } else { Edge::Transparent };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
    if mode == 5 {
        let (wf, hf) = (w as f32, h as f32);
        let seg = 1.0 / segments;
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
                let ang = (atan2_turns(dy, dx) - rot).rem_euclid(1.0);
                let k = (ang / seg).floor();
                let mut a = (ang - k * seg) / seg;
                if (k as i64) % 2 == 1 {
                    a = 1.0 - a;
                }
                let r = (dx * dx + dy * dy).sqrt();
                *px = src.at(sx - wf / 2.0 + a * wf, sy - hf / 2.0 + r / size * hf);
            }
        });
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let f = folded(mode, [x - cx, y - cy], unit, segments);
            let (fx, fy) = (f[0] * unit, f[1] * unit);
            *px = src.at(sx + fx * cs - fy * sn, sy + fx * sn + fy * cs);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
