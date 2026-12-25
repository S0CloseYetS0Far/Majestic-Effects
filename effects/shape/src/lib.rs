//! # M_Shape
//!
//! Draws a shape: **Rectangle** (with *Roundness*), **Ellipse**, **Polygon** (*Sides*),
//! **Star** (*Sides* points, *Inner Radius* %) or **Ring** (*Inner Radius* % thick), *Width* ×
//! *Height* at *Center*, turned by *Rotation*.
//!
//! Every shape is a signed distance `d` (negative inside, in px) from the standard closed forms
//! (rounded box; scaled circle for the ellipse; the distance to the edge of the sector for
//! polygons, folded by symmetry; the distance to the edge from outer to inner point for the
//! star). Fill coverage is `clamp(½ − d / Feather)`, the stroke the same for `|d| − Stroke/2`,
//! so edges are anti-aliased at any size. **Composite**: over the layer, the shape alone, or
//! the layer cut to the shape (a matte).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const SHAPES: &[&str] = &["Rectangle", "Ellipse", "Polygon", "Star", "Ring"];

pub const PARAMS: &[ParamDef] = &[
    popup("shape", "Shape", SHAPES, 0),
    point("center", "Center", [0.5, 0.5]),
    slider("width", "Width", 400.0, 0.0, 20_000.0, 0.0, 2000.0, 1),
    slider("height", "Height", 300.0, 0.0, 20_000.0, 0.0, 2000.0, 1),
    angle("rotation", "Rotation", 0.0),
    slider("sides", "Sides / Points", 5.0, 3.0, 500.0, 3.0, 16.0, 0),
    slider("inner", "Inner Radius %", 45.0, 1.0, 99.0, 5.0, 95.0, 0),
    slider("roundness", "Roundness", 0.0, 0.0, 5000.0, 0.0, 200.0, 1),
    slider("feather", "Feather", 1.0, 0.0, 1000.0, 0.0, 100.0, 1),
    color("fill", "Fill Color", [1.0, 1.0, 1.0, 1.0]),
    slider("fillOpacity", "Fill Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stroke", "Stroke Width", 0.0, 0.0, 1000.0, 0.0, 50.0, 1),
    color("strokeColor", "Stroke Color", [1.0, 1.0, 1.0, 1.0]),
    popup("composite", "Composite", &["Over the Layer", "Shape Only", "Cut Out the Layer", "Multiply", "Add", "Screen", "Difference", "Overlay"], 0),
    slider("swirl", "Swirl", 0.0, -20.0, 20.0, -5.0, 5.0, 2),
    slider("circle", "Round Toward Circle %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("background", "Background Color", [0.0, 0.0, 0.0, 1.0]),
    slider("backgroundOpacity", "Background Opacity %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("innerRotation", "Rotate Before Stretch", 0.0),
    // Added in 1.24.
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.shape",
    name: "M_Shape",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Rectangles, ellipses, polygons, stars and rings with fill, stroke, feather and roundness, over the layer, alone or as a matte.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Signed distance (px, negative inside) from `p` (shape space: centred, unrotated) to the
/// shape `kind` of half size `hw × hh`.
#[allow(clippy::too_many_arguments)]
pub fn sdf(kind: usize, p: [f32; 2], hw: f32, hh: f32, sides: u32, inner: f32, round: f32) -> f32 {
    let (x, y) = (p[0], p[1]);
    match kind {
        1 => {
            let (a, b) = (hw.max(1e-3), hh.max(1e-3));
            ((x / a).hypot(y / b) - 1.0) * a.min(b)
        }
        2 | 3 => {
            // Fold into one sector, measured from straight up.
            let r = hw.min(hh).max(1e-3);
            let n = sides.max(3) as f32;
            let seg = std::f32::consts::TAU / n;
            // Polygon: a corner straight up (sector edges through the corners). Star: an outer
            // point straight up (sector centred on it).
            let off = if kind == 3 { seg / 2.0 } else { 0.0 };
            let ang = (x.atan2(-y) + off).rem_euclid(seg) - seg / 2.0;
            let len = x.hypot(y);
            let (qx, qy) = (len * ang.sin().abs(), len * ang.cos());
            if kind == 2 {
                qy - r * (seg / 2.0).cos()
            } else {
                // Edge from the outer point (0, r) to the inner one at half a sector.
                let (ax, ay) = (0.0, r);
                let ri = r * inner;
                let (bx, by) = (ri * (seg / 2.0).sin(), ri * (seg / 2.0).cos());
                let (ex, ey) = (bx - ax, by - ay);
                let t = (((qx - ax) * ex + (qy - ay) * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
                let d = (qx - ax - ex * t).hypot(qy - ay - ey * t);
                // Inside when on the centre's side of the edge.
                let side = (qx - ax) * ey - (qy - ay) * ex;
                if side > 0.0 { -d } else { d }
            }
        }
        4 => {
            let r = hw.min(hh);
            let thick = r * (1.0 - inner);
            (x.hypot(y) - (r - thick / 2.0)).abs() - thick / 2.0
        }
        _ => {
            let rr = round.min(hw).min(hh).max(0.0);
            let (qx, qy) = (x.abs() - hw + rr, y.abs() - hh + rr);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr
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
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let px_ = |id: &str, fb: f64| fin(p.f(id), fb).max(0.0) as f32 * s;
    // The layer under the drawing, brightened or dimmed first.
    let under = (fin(p.f("bgBrightness"), 100.0)).clamp(0.0, 1000.0) as f32 / 100.0;
    if under != 1.0 {
        majestic_core::par::each(frame.pixels, |_, px| {
            for v in px.iter_mut().take(3) {
                *v *= under;
            }
        });
    }
    let (hw, hh) = (px_("width", 400.0) / 2.0, px_("height", 300.0) / 2.0);
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let (sn, cs) = (fin(p.f("rotation"), 0.0) as f32).to_radians().sin_cos();
    let kind = p.e("shape").min(SHAPES.len() - 1);
    let sides = fin(p.f("sides"), 5.0).clamp(3.0, 500.0) as u32;
    let inner = (fin(p.f("inner"), 45.0).clamp(1.0, 99.0) / 100.0) as f32;
    let round = px_("roundness", 0.0);
    let feather = px_("feather", 1.0).max(0.5);
    let stroke = px_("stroke", 0.0);
    let fill = p.color("fill");
    let fill_op = (fin(p.f("fillOpacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32 * fill[3];
    let sc = p.color("strokeColor");
    let mode = p.e("composite").min(7);
    // Swirl: turns added by the time the radius reaches the shape's half size.
    let swirl = fin(p.f("swirl"), 0.0).clamp(-20.0, 20.0) as f32 * std::f32::consts::TAU;
    let round_to = (fin(p.f("circle"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let bc = p.color("background");
    let ba = (fin(p.f("backgroundOpacity"), 0.0).clamp(0.0, 100.0) / 100.0) as f32 * bc[3];
    // Turns the shape inside its stretched box (in units of the half sizes).
    let turn = (fin(p.f("innerRotation"), 0.0) % 360.0) as f32;
    let (tsn, tcs) = turn.to_radians().sin_cos();
    let (bw, bh) = (hw.max(1e-3), hh.max(1e-3));
    // None of swirl, rounding, turning, background or blend modes: the short loop.
    if swirl == 0.0 && turn == 0.0 && round_to == 0.0 && ba == 0.0 && mode < 3 {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
                let q = [dx * cs + dy * sn, -dx * sn + dy * cs];
                let d = sdf(kind, q, hw, hh, sides, inner, round);
                let inside = (0.5 - d / feather).clamp(0.0, 1.0);
                let st = if stroke > 0.0 { (0.5 - (d.abs() - stroke / 2.0) / 0.75).clamp(0.0, 1.0) * sc[3] } else { 0.0 };
                if mode == 2 {
                    let k = inside.max(st);
                    *px = px.map(|v| v * k);
                    continue;
                }
                // Fill, then the stroke over it (premultiplied "over").
                let fa = inside * fill_op;
                let mut g = [fill[0] * fa, fill[1] * fa, fill[2] * fa, fa];
                for j in 0..3 {
                    g[j] = sc[j] * st + g[j] * (1.0 - st);
                }
                g[3] = st + g[3] * (1.0 - st);
                if mode == 1 {
                    *px = g;
                } else {
                    let k = 1.0 - g[3];
                    *px = [0, 1, 2, 3].map(|j| g[j] + px[j] * k);
                }
            }
        });
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (dx, dy) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
            let mut q = [dx * cs + dy * sn, -dx * sn + dy * cs];
            if swirl != 0.0 {
                let (s, c) = (swirl * q[0].hypot(q[1]) / hw.max(hh).max(1e-3)).sin_cos();
                q = [q[0] * c + q[1] * s, q[1] * c - q[0] * s];
            }
            if turn != 0.0 {
                let (u, v) = (q[0] / bw, q[1] / bh);
                q = [(u * tcs + v * tsn) * bw, (v * tcs - u * tsn) * bh];
            }
            let mut d = sdf(kind, q, hw, hh, sides, inner, round);
            if round_to > 0.0 {
                let circle = q[0].hypot(q[1]) - hw.min(hh);
                d += (circle - d) * round_to;
            }
            let inside = (0.5 - d / feather).clamp(0.0, 1.0);
            let st = if stroke > 0.0 { (0.5 - (d.abs() - stroke / 2.0) / 0.75).clamp(0.0, 1.0) * sc[3] } else { 0.0 };
            if mode == 2 {
                let k = inside.max(st);
                *px = px.map(|v| v * k);
                continue;
            }
            // Fill, then the stroke over it (premultiplied "over").
            let fa = inside * fill_op;
            let mut g = [fill[0] * fa, fill[1] * fa, fill[2] * fa, fa];
            for j in 0..3 {
                g[j] = sc[j] * st + g[j] * (1.0 - st);
            }
            g[3] = st + g[3] * (1.0 - st);
            if ba > 0.0 {
                // The background shows behind the shape.
                let k = ba * (1.0 - g[3]);
                g = [g[0] + bc[0] * k, g[1] + bc[1] * k, g[2] + bc[2] * k, g[3] + k];
            }
            if mode == 1 {
                *px = g;
            } else if mode >= 3 {
                let a = px[3];
                if a > 0.0 && g[3] > 0.0 {
                    for j in 0..3 {
                        let (s, c) = (px[j] / a, g[j] / g[3]);
                        let r = match mode {
                            3 => s * c,
                            4 => s + c,
                            5 => s + c - s * c,
                            6 => (s - c).abs(),
                            _ if s < 0.5 => 2.0 * s * c,
                            _ => 1.0 - 2.0 * (1.0 - s) * (1.0 - c),
                        };
                        px[j] = (s + (r - s) * g[3]) * a;
                    }
                }
            } else {
                let k = 1.0 - g[3];
                *px = [0, 1, 2, 3].map(|j| g[j] + px[j] * k);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
