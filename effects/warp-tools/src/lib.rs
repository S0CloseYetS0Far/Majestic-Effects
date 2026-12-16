//! # M_WarpTools
//!
//! Geometric warps. Each output point reads the picture at a point worked out in reverse:
//!
//! * **Corner Pin**: the layer's rectangle mapped onto the four corner points (a projective
//!   transform, the homography from the unit square to the quad by Heckbert's closed form,
//!   inverted per pixel).
//! * **Perspective**: the layer turned in 3D by *Tilt X* (top towards or away) and *Tilt Y*,
//!   seen through a lens of focal length *Lens* % of the diagonal: its four corners are
//!   projected and pinned as above.
//! * **Transform**: moved to *Position*, scaled by *Scale* %, turned by *Rotation* about the
//!   layer's centre.
//! * **Repeat**: Transform, with the picture repeated (tiled or mirrored) past its edges, so a
//!   scaled-down layer fills the frame.
//! * **Stretch Edges**: the middle *Keep* % of the width evenly scaled and the sides stretched
//!   by *Stretch* % more (more of the frame from less of the picture), so a picture fills a
//!   wider frame with its centre undistorted.
//! * **Infinite Zoom**: the picture holds a copy of itself *Zoom Ratio* times smaller in its
//!   middle, and that copy another, forever; *Zoom Speed* zooms through them (cycles per
//!   second), an endless zoom.
//! * **Parallax Strips** (1.20.0): the picture cut into strips *Strip Size* px wide (rows, or
//!   columns with *Strip Axis*), each slid along by a random *Strip Offset* and drifting at its
//!   own random fraction (20–100 %) of *Strip Speed* px/s, wrapped round by *Repeat*: the
//!   layered sliding of a parallax scroll.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const MODES: &[&str] = &["Corner Pin", "Perspective", "Transform", "Repeat", "Stretch Edges", "Infinite Zoom", "Parallax Strips"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Warp", MODES, 0),
    point("tl", "Top Left", [0.1, 0.1]),
    point("tr", "Top Right", [0.9, 0.05]),
    point("bl", "Bottom Left", [0.05, 0.95]),
    point("br", "Bottom Right", [0.95, 0.9]),
    slider("tiltX", "Tilt X", 25.0, -89.0, 89.0, -80.0, 80.0, 1),
    slider("tiltY", "Tilt Y", 0.0, -89.0, 89.0, -80.0, 80.0, 1),
    slider("lens", "Lens %", 100.0, 10.0, 1000.0, 20.0, 300.0, 0),
    point("position", "Position", [0.5, 0.5]),
    slider("scale", "Scale %", 50.0, 1.0, 1000.0, 5.0, 200.0, 1),
    angle("rotation", "Rotation", 0.0),
    popup("repeat", "Repeat", &["Tile", "Mirror"], 1),
    slider("keep", "Keep %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stretch", "Stretch %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("ratio", "Zoom Ratio", 3.0, 1.2, 20.0, 1.5, 8.0, 2),
    slider("speed", "Zoom Speed", 0.25, -10.0, 10.0, -2.0, 2.0, 3),
    // Parallax Strips (1.20.0)
    slider("stripSize", "Strip Size", 40.0, 1.0, 5000.0, 4.0, 300.0, 1),
    popup("stripAxis", "Strip Axis", &["Rows", "Columns"], 0),
    slider("stripOffset", "Strip Offset", 60.0, 0.0, 10_000.0, 0.0, 500.0, 1),
    slider("stripSpeed", "Strip Speed", 120.0, -10_000.0, 10_000.0, -1000.0, 1000.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.warptools",
    name: "M_WarpTools",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Corner pin, 3D perspective tilt, transform, repeat (tile or mirror), stretch edges and an endless zoom.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The homography (row-major 3 × 3) taking the unit square onto the quad `q`
/// (top-left, top-right, bottom-right, bottom-left), Heckbert's square-to-quad formula.
pub fn square_to_quad(q: [[f64; 2]; 4]) -> [f64; 9] {
    let [p0, p1, p2, p3] = q;
    let (dx1, dx2, dx3) = (p1[0] - p2[0], p3[0] - p2[0], p0[0] - p1[0] + p2[0] - p3[0]);
    let (dy1, dy2, dy3) = (p1[1] - p2[1], p3[1] - p2[1], p0[1] - p1[1] + p2[1] - p3[1]);
    if dx3.abs() < 1e-12 && dy3.abs() < 1e-12 {
        return [p1[0] - p0[0], p2[0] - p1[0], p0[0], p1[1] - p0[1], p2[1] - p1[1], p0[1], 0.0, 0.0, 1.0];
    }
    let det = dx1 * dy2 - dx2 * dy1;
    let det = if det.abs() < 1e-12 { 1e-12 } else { det };
    let g = (dx3 * dy2 - dx2 * dy3) / det;
    let h = (dx1 * dy3 - dx3 * dy1) / det;
    [p1[0] - p0[0] + g * p1[0], p3[0] - p0[0] + h * p3[0], p0[0], p1[1] - p0[1] + g * p1[1], p3[1] - p0[1] + h * p3[1], p0[1], g, h, 1.0]
}

/// The inverse of a 3 × 3 matrix (None when singular).
#[allow(non_snake_case)]
pub fn invert(m: [f64; 9]) -> Option<[f64; 9]> {
    let [a, b, c, d, e, f, g, h, i] = m;
    let (A, B, C) = (e * i - f * h, -(d * i - f * g), d * h - e * g);
    let det = a * A + b * B + c * C;
    if det.abs() < 1e-15 {
        return None;
    }
    let k = 1.0 / det;
    Some([
        A * k,
        -(b * i - c * h) * k,
        (b * f - c * e) * k,
        B * k,
        (a * i - c * g) * k,
        -(a * f - c * d) * k,
        C * k,
        -(a * h - b * g) * k,
        (a * e - b * d) * k,
    ])
}

/// The four corners (TL, TR, BR, BL) of a `w × h` layer turned by `tx`, `ty` degrees about its
/// centre and seen with focal length `f` px.
pub fn tilted_corners(w: f64, h: f64, tx: f64, ty: f64, f: f64) -> [[f64; 2]; 4] {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (sx, cxr) = tx.to_radians().sin_cos();
    let (sy, cyr) = ty.to_radians().sin_cos();
    [[-cx, -cy], [cx, -cy], [cx, cy], [-cx, cy]].map(|[x, y]| {
        // Around the horizontal axis (Tilt X), then the vertical one (Tilt Y).
        let (y1, z1) = (y * cxr, y * sx);
        let (x2, z2) = (x * cyr + z1 * sy, -x * sy + z1 * cyr);
        let k = f / (f + z2).max(f * 0.05);
        [cx + x2 * k, cy + y1 * k]
    })
}

fn wrap(v: f32, len: f32, mirror: bool) -> f32 {
    if mirror {
        let t = v.rem_euclid(2.0 * len);
        if t > len { 2.0 * len - t } else { t }
    } else {
        v.rem_euclid(len)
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
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let (wf, hf) = (w as f64, h as f64);
    let mode = p.e("mode").min(MODES.len() - 1);
    let size = [wf, hf];
    // Output point → source point (None: transparent).
    let inv: Option<[f64; 9]> = match mode {
        0 => invert(square_to_quad([p.point("tl", size), p.point("tr", size), p.point("br", size), p.point("bl", size)])),
        1 => {
            let f = (wf * wf + hf * hf).sqrt() * fin(p.f("lens"), 100.0).clamp(10.0, 1000.0) / 100.0;
            invert(square_to_quad(tilted_corners(wf, hf, fin(p.f("tiltX"), 25.0).clamp(-89.0, 89.0), fin(p.f("tiltY"), 0.0).clamp(-89.0, 89.0), f)))
        }
        _ => None,
    };
    let edge = if mode >= 3 { Edge::Repeat } else { Edge::Transparent };
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
    let pos = p.point("position", size);
    let scale = (fin(p.f("scale"), 50.0).clamp(1.0, 1000.0) / 100.0) as f32;
    let (sn, cs) = fin(p.f("rotation"), 0.0).to_radians().sin_cos();
    let (sn, cs) = (sn as f32, cs as f32);
    let mirror = p.e("repeat") == 1;
    let keep = (fin(p.f("keep"), 60.0).clamp(0.0, 100.0) / 100.0) as f32;
    let stretch = 1.0 + (fin(p.f("stretch"), 50.0).clamp(0.0, 400.0) / 100.0) as f32;
    let ratio = fin(p.f("ratio"), 3.0).clamp(1.2, 20.0) as f32;
    let phase = (fin(time, 0.0) * fin(p.f("speed"), 0.25)).rem_euclid(1.0) as f32;
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let strip = (fin(p.f("stripSize"), 40.0).clamp(1.0, 5000.0) as f32 * sc).max(1.0);
    let cols = p.e("stripAxis") == 1;
    let s_off = fin(p.f("stripOffset"), 60.0).clamp(0.0, 10_000.0) as f32 * sc;
    let s_move = (fin(p.f("stripSpeed"), 120.0) * fin(time, 0.0)) as f32 * sc;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let q: Option<[f32; 2]> = match mode {
                0 | 1 => inv.and_then(|m| {
                    let (xd, yd) = (f64::from(x), f64::from(y));
                    let zz = m[6] * xd + m[7] * yd + m[8];
                    if zz.abs() < 1e-12 {
                        return None;
                    }
                    let u = (m[0] * xd + m[1] * yd + m[2]) / zz;
                    let v = (m[3] * xd + m[4] * yd + m[5]) / zz;
                    (zz > 0.0 && (-0.001..=1.001).contains(&u) && (-0.001..=1.001).contains(&v)).then(|| [(u * f64::from(wf)) as f32, (v * f64::from(hf)) as f32])
                }),
                2 | 3 => {
                    let (dx, dy) = (x - pos[0] as f32, y - pos[1] as f32);
                    let (rx, ry) = ((dx * cs + dy * sn) / scale, (-dx * sn + dy * cs) / scale);
                    let (sx, sy) = (cx + rx, cy + ry);
                    if mode == 3 {
                        Some([wrap(sx, wf, mirror), wrap(sy, hf, mirror)])
                    } else if (0.0..=wf).contains(&sx) && (0.0..=hf).contains(&sy) {
                        Some([sx, sy])
                    } else {
                        None
                    }
                }
                4 => {
                    // Output position d (−1…1 across the width) reads source g·d in the middle
                    // and g·(keep + (|d| − keep)/stretch) outside it, with g chosen so the frame
                    // edge reads the picture's edge: the middle is evenly scaled, the sides
                    // stretched.
                    let d = (x - cx) / cx;
                    let a = d.abs();
                    let g = 1.0 / (keep + (1.0 - keep) / stretch).max(1e-3);
                    let s = if a <= keep { a } else { keep + (a - keep) / stretch } * g;
                    Some([cx + d.signum() * s * cx, y])
                }
                6 => {
                    let (across, along, len) = if cols { (x, y, hf) } else { (y, x, wf) };
                    let k = (across / strip).floor() as i32 as u32;
                    let hh = majestic_core::noise::hash2(k, 0x5791, seed);
                    let off = (majestic_core::noise::unit(hh) - 0.5) * 2.0 * s_off
                        + s_move * (0.2 + 0.8 * majestic_core::noise::unit(majestic_core::noise::hash32(hh)));
                    let a = wrap(along - off, len, mirror);
                    Some(if cols { [x, a] } else { [a, y] })
                }
                _ => {
                    let (vx, vy) = ((x - cx) / cx, (y - cy) / cy);
                    let m = vx.abs().max(vy.abs()).max(1e-6);
                    // Bring the point into the ring (1/ratio, 1] of the frame at this zoom.
                    let z = ratio.powf(phase);
                    let mut k = m / z;
                    let mut sc = 1.0 / z;
                    while k <= 1.0 / ratio {
                        k *= ratio;
                        sc *= ratio;
                    }
                    Some([cx + vx * sc * cx, cy + vy * sc * cy])
                }
            };
            *px = match q {
                Some([sx, sy]) => src.at(sx, sy),
                None => [0.0; 4],
            };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
