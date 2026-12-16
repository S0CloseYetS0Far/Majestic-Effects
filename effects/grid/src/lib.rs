//! # M_Grid
//!
//! A grid drawn over the layer or on its own: **Lines** (*Spacing X* × *Spacing Y* apart,
//! *Line Width* thick), **Dots** (at the crossings, *Dot Size* across), **Lines + Dots**, or a
//! **Checkerboard** of the cells. The grid is turned by *Angle* about *Origin*, which also
//! fixes where a line falls. Edges are anti-aliased over *Softness* px.
//!
//! Each point is turned into grid coordinates `(u, v)`; its distance to the nearest vertical
//! line is `|u − round(u / sx) · sx|` (likewise for horizontal lines), so the cost is the same
//! however fine the grid.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const STYLES: &[&str] = &["Lines", "Dots", "Lines + Dots", "Checkerboard"];

pub const PARAMS: &[ParamDef] = &[
    popup("style", "Style", STYLES, 0),
    slider("spacingX", "Spacing X", 80.0, 2.0, 10_000.0, 4.0, 500.0, 1),
    slider("spacingY", "Spacing Y", 80.0, 2.0, 10_000.0, 4.0, 500.0, 1),
    slider("width", "Line Width", 2.0, 0.1, 500.0, 0.5, 20.0, 1),
    slider("dot", "Dot Size", 8.0, 0.5, 1000.0, 1.0, 60.0, 1),
    angle("angle", "Angle", 0.0),
    point("origin", "Origin", [0.5, 0.5]),
    color("color", "Color", [1.0, 1.0, 1.0, 1.0]),
    slider("opacity", "Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("softness", "Softness", 1.0, 0.0, 100.0, 0.0, 10.0, 1),
    popup("output", "Output", &["Over the Layer", "Grid Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.grid",
    name: "M_Grid",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Grids of lines, dots or a checkerboard, turned and placed freely, anti-aliased, over the layer or alone.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Coverage 0–1 of a shape whose edge is `d` px inside (positive) or outside, over `soft` px.
fn aa(d: f32, soft: f32) -> f32 {
    ((d / soft.max(0.5)) + 0.5).clamp(0.0, 1.0)
}

/// Grid coverage at grid coordinates (`u`, `v`).
#[allow(clippy::too_many_arguments)]
pub fn coverage(style: usize, u: f32, v: f32, sx: f32, sy: f32, width: f32, dot: f32, soft: f32) -> f32 {
    let du = (u - (u / sx).round() * sx).abs();
    let dv = (v - (v / sy).round() * sy).abs();
    let lines = aa(width / 2.0 - du, soft).max(aa(width / 2.0 - dv, soft));
    let dots = aa(dot / 2.0 - (du * du + dv * dv).sqrt(), soft);
    match style {
        1 => dots,
        2 => lines.max(dots),
        3 => {
            let parity = ((u / sx).floor() as i64 + (v / sy).floor() as i64).rem_euclid(2) == 0;
            let edge = aa(du.min(dv), soft).min(1.0);
            if parity { edge } else { 1.0 - edge }
        }
        _ => lines,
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
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let px_ = |id: &str, fb: f64, lo: f64| (fin(p.f(id), fb).max(lo) as f32) * s;
    let (sx, sy) = (px_("spacingX", 80.0, 2.0).max(1.0), px_("spacingY", 80.0, 2.0).max(1.0));
    let (width, dot, soft) = (px_("width", 2.0, 0.1), px_("dot", 8.0, 0.5), px_("softness", 1.0, 0.0));
    let style = p.e("style").min(3);
    let turn = (fin(p.f("angle"), 0.0) / 360.0) as f32;
    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
    let o = p.point("origin", [w as f64, h as f64]);
    let (ox, oy) = (o[0] as f32, o[1] as f32);
    let c = p.color("color");
    let op = (fin(p.f("opacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32 * c[3];
    let only = p.e("output") == 1;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5 - ox, (y0 + i / w) as f32 + 0.5 - oy);
            let (u, v) = (x * cs + y * sn, -x * sn + y * cs);
            let k = coverage(style, u, v, sx, sy, width, dot, soft) * op;
            if only {
                *px = [c[0] * k, c[1] * k, c[2] * k, k];
            } else {
                for j in 0..3 {
                    px[j] = px[j] * (1.0 - k) + c[j] * k;
                }
                px[3] = px[3] * (1.0 - k) + k;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
