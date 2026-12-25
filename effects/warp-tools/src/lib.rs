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
//!   layered sliding of a parallax scroll. *Strip Angle* slants them, *Strip Depth* brings some
//!   nearer.
//! * **Echo Repeat**: copies of the picture stepped from the *Echo From* zoom, turn and shift to
//!   its place, averaged.
//!
//! *Picture Zoom / Rotate / Shift* move what any warp reads; *Wrap* tiles or reflects it past
//! its edges (or shows nothing there). Transform and Repeat also take *Scale X/Y* and *Shear*,
//! Corner Pin *Bulge*, Perspective *Roll*, Infinite Zoom *Zoom Center* and *Twist*.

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
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const MODES: &[&str] = &["Corner Pin", "Perspective", "Transform", "Repeat", "Stretch Edges", "Infinite Zoom", "Parallax Strips", "Echo Repeat"];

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
    // Added after 1.20.0.
    popup("wrapMode", "Wrap", &["Warp Default", "No", "Tile", "Reflect"], 0),
    slider("picZoom", "Picture Zoom %", 100.0, 1.0, 10_000.0, 25.0, 400.0, 1),
    angle("picRotate", "Picture Rotate", 0.0),
    slider("picShiftX", "Picture Shift X", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("picShiftY", "Picture Shift Y", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("scaleX", "Scale X %", 100.0, 1.0, 1000.0, 5.0, 300.0, 1),
    slider("scaleY", "Scale Y %", 100.0, 1.0, 1000.0, 5.0, 300.0, 1),
    slider("shearX", "Shear X %", 0.0, -500.0, 500.0, -100.0, 100.0, 1),
    slider("shearY", "Shear Y %", 0.0, -500.0, 500.0, -100.0, 100.0, 1),
    slider("bulgeX", "Bulge X % (Corner Pin)", 0.0, -100.0, 100.0, -100.0, 100.0, 1),
    slider("bulgeY", "Bulge Y % (Corner Pin)", 0.0, -100.0, 100.0, -100.0, 100.0, 1),
    angle("roll", "Roll (Perspective)", 0.0),
    point("zoomCenter", "Zoom Center", [0.5, 0.5]),
    angle("twist", "Twist (per level)", 0.0),
    angle("stripAngle", "Strip Angle", 0.0),
    slider("stripDepth", "Strip Depth %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    // Echo Repeat: copies of the picture between the From transform and the picture transform.
    slider("steps", "Echo Steps", 3.0, 2.0, 100.0, 2.0, 30.0, 0),
    slider("fromZoom", "Echo From Zoom %", 67.0, 1.0, 10_000.0, 25.0, 200.0, 1),
    angle("fromRotate", "Echo From Rotate", 0.0),
    slider("fromShiftX", "Echo From Shift X", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("fromShiftY", "Echo From Shift Y", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("echoBias", "Echo Exposure Bias %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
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
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let wrap_to = match p.e("wrapMode") {
        1 => Some(Wrap::No),
        2 => Some(Wrap::Tile),
        3 => Some(Wrap::Reflect),
        _ => None,
    };
    let folds = matches!(wrap_to, Some(Wrap::Tile | Wrap::Reflect));
    // The picture transform, applied to the point read.
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let pic_zoom = num("picZoom", 100.0, 1.0, 10_000.0) / 100.0;
    let (ps, pc) = fin(p.f("picRotate"), 0.0).to_radians().sin_cos();
    let (ps, pc) = (ps as f32, pc as f32);
    let pic_shift = [num("picShiftX", 0.0, -1e5, 1e5) * sc, num("picShiftY", 0.0, -1e5, 1e5) * sc];
    let moved = pic_zoom != 1.0 || ps != 0.0 || pc != 1.0 || pic_shift != [0.0, 0.0];
    let (mx, my) = (w as f32 / 2.0, h as f32 / 2.0);
    let picture = |q: [f32; 2]| {
        if !moved {
            return q;
        }
        let (x, y) = (q[0] - mx - pic_shift[0], q[1] - my - pic_shift[1]);
        [mx + (x * pc + y * ps) / pic_zoom, my + (-x * ps + y * pc) / pic_zoom]
    };
    if mode == 7 {
        echo_repeat(frame, p, wrap_to.unwrap_or(Wrap::No), picture);
        return Ok(());
    }
    let edge = match wrap_to {
        Some(Wrap::No) => Edge::Transparent,
        Some(_) => Edge::Repeat,
        None if mode >= 3 => Edge::Repeat,
        None => Edge::Transparent,
    };
    let src = Padded::of(w, h, frame.pixels, edge);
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
    let strip = (fin(p.f("stripSize"), 40.0).clamp(1.0, 5000.0) as f32 * sc).max(1.0);
    let cols = p.e("stripAxis") == 1;
    let s_off = fin(p.f("stripOffset"), 60.0).clamp(0.0, 10_000.0) as f32 * sc;
    let s_move = (fin(p.f("stripSpeed"), 120.0) * fin(time, 0.0)) as f32 * sc;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let axes = [num("scaleX", 100.0, 1.0, 1000.0) / 100.0, num("scaleY", 100.0, 1.0, 1000.0) / 100.0];
    let shear = [num("shearX", 0.0, -500.0, 500.0) / 100.0, num("shearY", 0.0, -500.0, 500.0) / 100.0];
    let skewed = axes != [1.0, 1.0] || shear != [0.0, 0.0];
    let unshear = 1.0 - shear[0] * shear[1];
    let unshear = if unshear.abs() < 1e-3 { 1e-3 } else { unshear };
    let bulge = [num("bulgeX", 0.0, -100.0, 100.0) / 100.0, num("bulgeY", 0.0, -100.0, 100.0) / 100.0];
    let (rs, rc) = fin(p.f("roll"), 0.0).to_radians().sin_cos();
    let (rs, rc) = (rs as f32, rc as f32);
    let rolled = mode == 1 && (rs != 0.0 || rc != 1.0);
    let zc = p.point("zoomCenter", size);
    let zc = [(fin(zc[0], size[0] / 2.0) as f32).clamp(0.0, wf), (fin(zc[1], size[1] / 2.0) as f32).clamp(0.0, hf)];
    let twist = num("twist", 0.0, -36_000.0, 36_000.0).to_radians();
    let (ss, sa) = fin(p.f("stripAngle"), 0.0).to_radians().sin_cos();
    let (ss, sa) = (ss as f32, sa as f32);
    let slanted = ss != 0.0 || sa != 1.0;
    let depth = num("stripDepth", 0.0, 0.0, 200.0) / 100.0;
    // Corner Pin and Perspective as they are: a loop of their own.
    if mode <= 1 && !moved && !rolled && wrap_to.is_none() && (mode == 1 || bulge == [0.0, 0.0]) {
        let Some(m) = inv else {
            frame.pixels.fill([0.0; 4]);
            return Ok(());
        };
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (xd, yd) = ((i % w) as f64 + 0.5, (y0 + i / w) as f64 + 0.5);
                let zz = m[6] * xd + m[7] * yd + m[8];
                let u = (m[0] * xd + m[1] * yd + m[2]) / zz;
                let v = (m[3] * xd + m[4] * yd + m[5]) / zz;
                let inside = zz.abs() >= 1e-12 && zz > 0.0 && (-0.001..=1.001).contains(&u) && (-0.001..=1.001).contains(&v);
                *px = if inside { src.at((u * f64::from(wf)) as f32, (v * f64::from(hf)) as f32) } else { [0.0; 4] };
            }
        });
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            let q: Option<[f32; 2]> = match mode {
                0 | 1 => inv.and_then(|m| {
                    let (mut xd, mut yd) = (f64::from(x), f64::from(y));
                    if rolled {
                        let (dx, dy) = (x - cx, y - cy);
                        (xd, yd) = (f64::from(cx + dx * rc + dy * rs), f64::from(cy - dx * rs + dy * rc));
                    }
                    let zz = m[6] * xd + m[7] * yd + m[8];
                    if zz.abs() < 1e-12 {
                        return None;
                    }
                    let mut u = (m[0] * xd + m[1] * yd + m[2]) / zz;
                    let mut v = (m[3] * xd + m[4] * yd + m[5]) / zz;
                    if mode == 0 && bulge != [0.0, 0.0] {
                        // The sides bow out (or in) the most half way along them.
                        let (bu, bv) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                        u = (u - 0.5) / (1.0 + f64::from(bulge[0]) * 2.0 * bv * (1.0 - bv)).max(0.05) + 0.5;
                        v = (v - 0.5) / (1.0 + f64::from(bulge[1]) * 2.0 * bu * (1.0 - bu)).max(0.05) + 0.5;
                    }
                    (zz > 0.0 && (folds || ((-0.001..=1.001).contains(&u) && (-0.001..=1.001).contains(&v)))).then(|| [(u * f64::from(wf)) as f32, (v * f64::from(hf)) as f32])
                }),
                2 | 3 => {
                    let (dx, dy) = (x - pos[0] as f32, y - pos[1] as f32);
                    let (mut rx, mut ry) = ((dx * cs + dy * sn) / scale, (-dx * sn + dy * cs) / scale);
                    if skewed {
                        (rx, ry) = ((rx - shear[0] * ry) / unshear / axes[0], (ry - shear[1] * rx) / unshear / axes[1]);
                    }
                    let (sx, sy) = (cx + rx, cy + ry);
                    if mode == 3 {
                        Some([wrap(sx, wf, mirror), wrap(sy, hf, mirror)])
                    } else if folds || ((0.0..=wf).contains(&sx) && (0.0..=hf).contains(&sy)) {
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
                6 if slanted || depth > 0.0 => {
                    // The same strips in a turned frame, each a little nearer or farther.
                    let (dx, dy) = (x - cx, y - cy);
                    let (tx, ty) = (dx * sa + dy * ss + cx, -dx * ss + dy * sa + cy);
                    let across = if cols { tx } else { ty };
                    let k = (across / strip).floor() as i32 as u32;
                    let hh = majestic_core::noise::hash2(k, 0x5791, seed);
                    let off = (majestic_core::noise::unit(hh) - 0.5) * 2.0 * s_off
                        + s_move * (0.2 + 0.8 * majestic_core::noise::unit(majestic_core::noise::hash32(hh)));
                    let near = (1.0 + (majestic_core::noise::unit(hh.rotate_left(11) ^ 0x39) - 0.5) * depth).max(0.05);
                    let (ox, oy) = if cols { (0.0, off) } else { (off, 0.0) };
                    let (dx, dy) = (dx / near - (ox * sa - oy * ss), dy / near - (ox * ss + oy * sa));
                    Some([wrap(cx + dx, wf, mirror), wrap(cy + dy, hf, mirror)])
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
                    // Distances from the Zoom Center, 1 at the frame edge on each side.
                    let ex = if x < zc[0] { zc[0] } else { wf - zc[0] }.max(1.0);
                    let ey = if y < zc[1] { zc[1] } else { hf - zc[1] }.max(1.0);
                    let (mut vx, mut vy) = ((x - zc[0]) / ex, (y - zc[1]) / ey);
                    if twist != 0.0 {
                        let r = (vx * vx + vy * vy).sqrt().max(1e-3);
                        let (s, c) = (twist * r.ln() / ratio.ln()).sin_cos();
                        (vx, vy) = (vx * c - vy * s, vx * s + vy * c);
                    }
                    let m = vx.abs().max(vy.abs()).max(1e-6);
                    // Bring the point into the ring (1/ratio, 1] of the frame at this zoom.
                    let z = ratio.powf(phase);
                    let mut k = m / z;
                    let mut sc = 1.0 / z;
                    while k <= 1.0 / ratio {
                        k *= ratio;
                        sc *= ratio;
                    }
                    Some([zc[0] + vx * sc * ex, zc[1] + vy * sc * ey])
                }
            };
            *px = match q {
                Some(q) => {
                    let mut q = picture(q);
                    if let Some(wr) = wrap_to
                        && folds
                    {
                        q = [wr.fold(q[0], wf), wr.fold(q[1], hf)];
                    }
                    src.at(q[0], q[1])
                }
                None => [0.0; 4],
            };
        }
    });
    Ok(())
}

/// Echo Repeat: *Echo Steps* copies of the picture from the *From* transform to the picture
/// transform, averaged; *Exposure Bias* leans the weight to the first (0 %) or last (100 %).
fn echo_repeat(frame: &mut Frame, p: &Params, wrap_to: Wrap, picture: impl Fn([f32; 2]) -> [f32; 2] + Sync) {
    let (w, h) = (frame.width, frame.height);
    let fin = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        (if v.is_finite() { v.clamp(lo, hi) } else { fb }) as f32
    };
    let steps = fin("steps", 3.0, 2.0, 100.0).round() as usize;
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let zoom = fin("fromZoom", 67.0, 1.0, 10_000.0) / 100.0;
    let turn = fin("fromRotate", 0.0, -1e7, 1e7).to_radians();
    let shift = [fin("fromShiftX", 0.0, -1e5, 1e5) * sc, fin("fromShiftY", 0.0, -1e5, 1e5) * sc];
    let lean = fin("echoBias", 50.0, 0.0, 100.0) / 50.0 - 1.0;
    let mut poses: Vec<(f32, f32, f32, [f32; 2], f32)> = (0..steps)
        .map(|i| {
            let t = i as f32 / (steps - 1) as f32;
            let part = 1.0 - t;
            let (s, c) = (turn * part).sin_cos();
            (zoom.powf(part), s, c, [shift[0] * part, shift[1] * part], (1.0 + lean * (2.0 * t - 1.0)).max(0.0))
        })
        .collect();
    let total: f32 = poses.iter().map(|q| q.4).sum();
    for q in &mut poses {
        q.4 /= total.max(1e-6);
    }
    let src = Padded::of(w, h, frame.pixels, if wrap_to == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5 - cx, (y0 + i / w) as f32 + 0.5 - cy);
            let mut acc = [0.0f32; 4];
            for &(z, s, c, d, weight) in &poses {
                let (dx, dy) = (x - d[0], y - d[1]);
                let mut q = picture([cx + (dx * c + dy * s) / z, cy + (-dx * s + dy * c) / z]);
                if wrap_to != Wrap::No {
                    q = [wrap_to.fold(q[0], wf), wrap_to.fold(q[1], hf)];
                }
                let v = src.at(q[0], q[1]);
                for ch in 0..4 {
                    acc[ch] += v[ch] * weight;
                }
            }
            *o = acc;
        }
    });
}

#[cfg(test)]
mod tests;
