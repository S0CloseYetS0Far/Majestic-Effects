//! # M_Grid
//!
//! A grid drawn over the layer or on its own: **Lines** (*Spacing X* × *Spacing Y* apart,
//! *Line Width* thick), **Dots** (at the crossings, *Dot Size* across), **Lines + Dots**, or a
//! **Checkerboard** of the cells. The grid is turned by *Angle* about *Origin*, which also
//! fixes where a line falls. Edges are anti-aliased over *Softness* px.
//!
//! *H / V Line Width* weigh the two directions, *Major Line Every* thickens every n-th line,
//! and *Tilt* / *Swing* lean the grid back in perspective.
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
    popup("output", "Output", &["Over the Layer", "Grid Only", "Exclusion"], 0),
    slider("hWidth", "Horizontal Line Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("vWidth", "Vertical Line Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("majorEvery", "Major Line Every", 0.0, 0.0, 1000.0, 0.0, 16.0, 0),
    slider("majorWidth", "Major Line Width %", 250.0, 100.0, 1000.0, 100.0, 500.0, 0),
    angle("tilt", "Tilt", 0.0),
    angle("swing", "Swing", 0.0),
    slider("distance", "Perspective Distance %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    // 0: the spacing in pixels is used.
    slider("boxesX", "Boxes Across", 0.0, 0.0, 1000.0, 0.0, 64.0, 0),
    slider("boxesY", "Boxes Down", 0.0, 0.0, 1000.0, 0.0, 64.0, 0),
    // Added in 1.24.
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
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

/// Coverage of the lines `every` apart along `x`, `width` thick, every `n`-th one `major`
/// times that.
fn line(x: f32, every: f32, width: f32, n: i64, major: f32, soft: f32) -> f32 {
    let k = (x / every).round();
    let w = if n > 0 && (k as i64).rem_euclid(n) == 0 { width * major } else { width };
    if w <= 0.0 { 0.0 } else { aa(w / 2.0 - (x - k * every).abs(), soft) }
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
    let spacing = |boxes: &str, side: usize, id: &str| {
        let n = fin(p.f(boxes), 0.0).clamp(0.0, 1000.0).round() as f32;
        if n >= 1.0 { side as f32 / n } else { px_(id, 80.0, 2.0) }.max(1.0)
    };
    let (sx, sy) = (spacing("boxesX", w, "spacingX"), spacing("boxesY", h, "spacingY"));
    // The layer under the drawing, brightened or dimmed first.
    let under = (fin(p.f("bgBrightness"), 100.0)).clamp(0.0, 1000.0) as f32 / 100.0;
    if under != 1.0 {
        majestic_core::par::each(frame.pixels, |_, px| {
            for v in px.iter_mut().take(3) {
                *v *= under;
            }
        });
    }
    let (width, dot, soft) = (px_("width", 2.0, 0.1), px_("dot", 8.0, 0.5), px_("softness", 1.0, 0.0));
    let style = p.e("style").min(3);
    let turn = (fin(p.f("angle"), 0.0) / 360.0) as f32;
    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
    let o = p.point("origin", [w as f64, h as f64]);
    let (ox, oy) = (o[0] as f32, o[1] as f32);
    let c = p.color("color");
    let op = (fin(p.f("opacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32 * c[3];
    let output = p.e("output").min(2);
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi);
    let h_width = width * (num("hWidth", 100.0, 0.0, 1000.0) / 100.0) as f32;
    let v_width = width * (num("vWidth", 100.0, 0.0, 1000.0) / 100.0) as f32;
    let every = num("majorEvery", 0.0, 0.0, 1000.0).round() as i64;
    let major = (num("majorWidth", 250.0, 100.0, 1000.0) / 100.0) as f32;
    let special = (h_width != width || v_width != width || every > 0) && matches!(style, 0 | 2);
    // Perspective: the grid's plane tilted about the horizontal and swung about the vertical
    // axis through Origin, seen from a camera one frame width (times Distance) away.
    let (tilt, swing) = (num("tilt", 0.0, -1e9, 1e9) % 360.0, num("swing", 0.0, -1e9, 1e9) % 360.0);
    let persp = (tilt != 0.0 || swing != 0.0).then(|| {
        let (st, ct) = (tilt.clamp(-89.0, 89.0).to_radians() as f32).sin_cos();
        let (ss, cw) = (swing.clamp(-89.0, 89.0).to_radians() as f32).sin_cos();
        let z = w as f32 * (num("distance", 100.0, 10.0, 1000.0) / 100.0) as f32;
        // The plane's axes in space, and its normal.
        let a = [cw, 0.0, -ss];
        let b = [ss * st, ct, cw * st];
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        (a, b, n, z)
    });
    // The plain flat grid: the short loop.
    if persp.is_none() && !special && output < 2 {
        let only = output == 1;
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
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5 - ox, (y0 + i / w) as f32 + 0.5 - oy);
            // Where the pixel's ray meets the leaning plane, and how much farther that is.
            let (x, y, far) = match &persp {
                None => (x, y, 1.0),
                Some((a, b, n, z)) => {
                    let ray = [x, y, *z];
                    let denom = n[0] * ray[0] + n[1] * ray[1] + n[2] * ray[2];
                    let t = n[2] * z / denom;
                    if !(t > 0.0 && t < 1e4) {
                        if output == 1 {
                            *px = [0.0; 4];
                        }
                        continue;
                    }
                    let q = [ray[0] * t, ray[1] * t, ray[2] * t - z];
                    (q[0] * a[0] + q[1] * a[1] + q[2] * a[2], q[0] * b[0] + q[1] * b[1] + q[2] * b[2], t)
                }
            };
            let (u, v) = (x * cs + y * sn, -x * sn + y * cs);
            let soft = soft * far;
            let k = if special {
                let lines = line(u, sx, v_width, every, major, soft).max(line(v, sy, h_width, every, major, soft));
                let dots = if style == 2 { coverage(1, u, v, sx, sy, width, dot, soft) } else { 0.0 };
                lines.max(dots)
            } else {
                coverage(style, u, v, sx, sy, width, dot, soft)
            } * op;
            if output == 2 {
                for j in 0..3 {
                    let s = if px[3] > 0.0 { px[j] / px[3] } else { 0.0 };
                    let mixed = s + c[j] - 2.0 * s * c[j];
                    px[j] = (s + (mixed - s) * k) * px[3];
                }
            } else if output == 1 {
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
