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

use majestic_core::fast::Fraction as _;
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
    slider("tiltX", "Tilt X", 35.0, -89.0, 89.0, -80.0, 80.0, 1),
    slider("tiltY", "Tilt Y", 0.0, -89.0, 89.0, -80.0, 80.0, 1),
    slider("lens", "Lens %", 100.0, 10.0, 1000.0, 20.0, 300.0, 0),
    point("position", "Position", [0.5, 0.5]),
    slider("scale", "Scale %", 50.0, 1.0, 1000.0, 5.0, 200.0, 1),
    angle("rotation", "Rotation", 0.0),
    popup("repeat", "Repeat", &["Tile", "Mirror"], 1),
    slider("keep", "Keep %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stretch", "Stretch %", 33.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("ratio", "Zoom Ratio", 2.0, 1.2, 20.0, 1.5, 8.0, 2),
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
    point("echoCenter", "Echo Center", [0.5, 0.5]),
    slider("echoAmount", "Echo Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    angle("swivel", "Swivel (Transform)", 0.0),
    angle("tilt", "Tilt (Transform)", 0.0),
    popup("spiral", "Spiral Strands (Infinite Zoom)", &["No Spiral", "1 Clockwise", "1 Counterclockwise", "2 Clockwise", "2 Counterclockwise"], 0),
    slider("infZoom", "Zoom % (Infinite Zoom)", 100.0, 0.1, 100_000.0, 25.0, 400.0, 1),
    slider("stretchSmooth", "Stretch Smooth %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Added in 1.24.
    slider("stripCount", "Strip Count (0 = by Strip Size)", 0.0, 0.0, 1000.0, 0.0, 100.0, 0),
    slider("stripSizeVary", "Strip Size Vary %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stripFade", "Strip Slow Fade %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("stretchBorder", "Stretch Border Width %", 0.0, 0.0, 90.0, 0.0, 50.0, 1),
    slider("stretchShift", "Stretch Shift %", 0.0, -90.0, 90.0, -50.0, 50.0, 1),
    popup("wrapY", "Vertical Wrap", &["Same as Wrap", "No", "Tile", "Reflect"], 0),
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
            invert(square_to_quad(tilted_corners(wf, hf, fin(p.f("tiltX"), 35.0).clamp(-89.0, 89.0), fin(p.f("tiltY"), 0.0).clamp(-89.0, 89.0), f)))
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
    // Vertical Wrap of its own, or Wrap for both.
    let wrap_y = match p.e("wrapY") {
        1 => Some(Wrap::No),
        2 => Some(Wrap::Tile),
        3 => Some(Wrap::Reflect),
        _ => wrap_to,
    };
    let folded = [wrap_to, wrap_y].map(|wr| wr.filter(|&wr| wr != Wrap::No));
    // Each axis: transparent past the edge, or held there. With one of each, the held one is
    // clamped by hand.
    let open = [wrap_to, wrap_y].map(|wr| wr == Some(Wrap::No) || (wr.is_none() && mode < 3));
    let edge = if open[0] || open[1] { Edge::Transparent } else { Edge::Repeat };
    let held = [edge == Edge::Transparent && !open[0], edge == Edge::Transparent && !open[1]];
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
        echo_repeat(frame, p, [wrap_to, wrap_y].map(|wr| wr.unwrap_or(Wrap::No)), picture);
        return Ok(());
    }
    let src = Padded::of(w, h, frame.pixels, edge);
    let pos = p.point("position", size);
    let scale = (fin(p.f("scale"), 50.0).clamp(1.0, 1000.0) / 100.0) as f32;
    let (sn, cs) = fin(p.f("rotation"), 0.0).to_radians().sin_cos();
    let (sn, cs) = (sn as f32, cs as f32);
    let mirror = p.e("repeat") == 1;
    let keep = (fin(p.f("keep"), 40.0).clamp(0.0, 100.0) / 100.0) as f32;
    let stretch = 1.0 + (fin(p.f("stretch"), 33.0).clamp(0.0, 400.0) / 100.0) as f32;
    let ratio = fin(p.f("ratio"), 2.0).clamp(1.2, 20.0) as f32;
    // Levels zoomed through: with time, and by Zoom.
    let phase = (fin(time, 0.0) * fin(p.f("speed"), 0.25) + (fin(p.f("infZoom"), 100.0).clamp(0.1, 100_000.0) / 100.0).ln() / f64::from(ratio).ln()).fraction() as f32;
    let strands = [0.0f32, -1.0, 1.0, -2.0, 2.0][p.e("spiral").min(4)];
    let level = ratio.powf(phase);
    // The join of Stretch Edges' middle and sides, rounded over this much of the half width.
    let soft = num("stretchSmooth", 0.0, 0.0, 100.0) / 100.0 * keep.min(1.0 - keep);
    let bend = move |a: f32| {
        if soft > 0.0 && a > keep - soft && a < keep + soft {
            let d = a - (keep - soft);
            a - (1.0 - 1.0 / stretch) * d * d / (4.0 * soft)
        } else if a <= keep {
            a
        } else {
            keep + (a - keep) / stretch
        }
    };
    // Transform turned in 3D (Swivel about the upright axis, Tilt about the level one).
    let (tilt, swivel) = (fin(p.f("tilt"), 0.0).clamp(-1e7, 1e7), fin(p.f("swivel"), 0.0).clamp(-1e7, 1e7));
    let leaning = matches!(mode, 2 | 3) && (tilt != 0.0 || swivel != 0.0);
    let lean = leaning
        .then(|| {
            let (wd, hd) = (size[0], size[1]);
            let f = (wd * wd + hd * hd).sqrt() * fin(p.f("lens"), 100.0).clamp(10.0, 1000.0) / 100.0;
            invert(square_to_quad(tilted_corners(wd, hd, tilt, swivel, f)))
        })
        .flatten();
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    let cols = p.e("stripAxis") == 1;
    let count = num("stripCount", 0.0, 0.0, 1000.0).round();
    let strip = if count >= 1.0 {
        ((if cols { wf } else { hf }) / count).max(1.0)
    } else {
        (fin(p.f("stripSize"), 40.0).clamp(1.0, 5000.0) as f32 * sc).max(1.0)
    };
    let size_vary = num("stripSizeVary", 0.0, 0.0, 100.0) / 100.0;
    let slow_fade = num("stripFade", 0.0, 0.0, 200.0) / 100.0;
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
    let border = 1.0 - num("stretchBorder", 0.0, 0.0, 90.0) / 100.0;
    let slide = num("stretchShift", 0.0, -90.0, 90.0) / 100.0;
    // The strip at `across`: its number, with the strip edges moved by Size Vary.
    let strip_at = |across: f32| {
        let t = across / strip;
        let mut k = t.floor() as i32;
        if size_vary > 0.0 {
            let edge = |k: i32| k as f32 + (majestic_core::noise::unit(majestic_core::noise::hash2(k as u32, 0x1d3b, seed)) - 0.5) * size_vary * 0.98;
            if t < edge(k) {
                k -= 1;
            } else if t >= edge(k.saturating_add(1)) {
                k += 1;
            }
        }
        k as u32
    };
    // How far strip `k` is slid, and how much of it is left (the slow ones fade).
    let strip_motion = |k: u32| {
        let hh = majestic_core::noise::hash2(k, 0x5791, seed);
        let pace = majestic_core::noise::unit(majestic_core::noise::hash32(hh));
        let off = (majestic_core::noise::unit(hh) - 0.5) * 2.0 * s_off + s_move * (0.2 + 0.8 * pace);
        (hh, off, (1.0 - slow_fade * (1.0 - pace)).max(0.0))
    };
    // Corner Pin and Perspective as they are: a loop of their own.
    if mode <= 1 && !moved && !rolled && wrap_to.is_none() && wrap_y.is_none() && (mode == 1 || bulge == [0.0, 0.0]) {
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
            let mut dim = 1.0;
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
                    let inside = |a: usize, v: f64| folded[a].is_some() || (-0.001..=1.001).contains(&v);
                    (zz > 0.0 && inside(0, u) && inside(1, v)).then(|| [(u * f64::from(wf)) as f32, (v * f64::from(hf)) as f32])
                }),
                2 | 3 => 'transform: {
                    let (mut dx, mut dy) = (x - pos[0] as f32, y - pos[1] as f32);
                    if leaning {
                        // Back off the tilted plane first.
                        let Some(m) = lean else { break 'transform None };
                        let (xd, yd) = (f64::from(dx + cx), f64::from(dy + cy));
                        let zz = m[6] * xd + m[7] * yd + m[8];
                        if zz <= 1e-12 {
                            break 'transform None;
                        }
                        dx = ((m[0] * xd + m[1] * yd + m[2]) / zz * f64::from(wf)) as f32 - cx;
                        dy = ((m[3] * xd + m[4] * yd + m[5]) / zz * f64::from(hf)) as f32 - cy;
                    }
                    let (mut rx, mut ry) = ((dx * cs + dy * sn) / scale, (-dx * sn + dy * cs) / scale);
                    if skewed {
                        (rx, ry) = ((rx - shear[0] * ry) / unshear / axes[0], (ry - shear[1] * rx) / unshear / axes[1]);
                    }
                    let (sx, sy) = (cx + rx, cy + ry);
                    if mode == 3 {
                        Some([wrap(sx, wf, mirror), wrap(sy, hf, mirror)])
                    } else if (folded[0].is_some() || (0.0..=wf).contains(&sx)) && (folded[1].is_some() || (0.0..=hf).contains(&sy)) {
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
                    let mut d = (x - cx) / cx;
                    if slide != 0.0 {
                        // The middle moved to `slide`, the frame edges still reading the edges.
                        d = (d - slide) / if d >= slide { 1.0 - slide } else { 1.0 + slide };
                    }
                    let a = d.abs();
                    let s = bend(a) / bend(1.0).max(1e-3);
                    Some([cx + d.signum() * s * cx * border, y])
                }
                6 if slanted || depth > 0.0 => {
                    // The same strips in a turned frame, each a little nearer or farther.
                    let (dx, dy) = (x - cx, y - cy);
                    let (tx, ty) = (dx * sa + dy * ss + cx, -dx * ss + dy * sa + cy);
                    let across = if cols { tx } else { ty };
                    let (hh, off, left) = strip_motion(strip_at(across));
                    dim = left;
                    let near = (1.0 + (majestic_core::noise::unit(hh.rotate_left(11) ^ 0x39) - 0.5) * depth).max(0.05);
                    let (ox, oy) = if cols { (0.0, off) } else { (off, 0.0) };
                    let (dx, dy) = (dx / near - (ox * sa - oy * ss), dy / near - (ox * ss + oy * sa));
                    Some([wrap(cx + dx, wf, mirror), wrap(cy + dy, hf, mirror)])
                }
                6 => {
                    let (across, along, len) = if cols { (x, y, hf) } else { (y, x, wf) };
                    let (_, off, left) = strip_motion(strip_at(across));
                    dim = left;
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
                    // A spiral moves a level (or two) once round: the strands join up.
                    let z = if strands == 0.0 { level } else { ratio.powf((phase + strands * majestic_core::fast::atan2_turns(y - zc[1], x - zc[0])).fraction()) };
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
                    for (a, len) in [(0, wf), (1, hf)] {
                        if let Some(wr) = folded[a] {
                            q[a] = wr.fold(q[a], len);
                        }
                        if held[a] {
                            q[a] = q[a].clamp(0.5, (len - 0.5).max(0.5));
                        }
                    }
                    let v = src.at(q[0], q[1]);
                    if dim < 1.0 { v.map(|v| v * dim) } else { v }
                }
                None => [0.0; 4],
            };
        }
    });
    Ok(())
}

/// Echo Repeat beyond this many steps is drawn at every other pixel: the host stops a plug-in
/// that works too long on one frame.
const FULL_STEPS: usize = 20;
/// Copies drawn at most: more lie under a pixel apart and can't be told apart.
const MOST_COPIES: usize = 56;

/// One copy of the picture: zoom, sine, cosine, shift and weight.
type Pose = (f32, f32, f32, [f32; 2], f32);

/// Echo Repeat: *Echo Steps* copies of the picture from the *From* transform to the picture
/// transform, averaged; *Exposure Bias* leans the weight to the first (0 %) or last (100 %).
fn echo_repeat(frame: &mut Frame, p: &Params, wraps: [Wrap; 2], picture: impl Fn([f32; 2]) -> [f32; 2] + Sync) {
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
    let amount = fin("echoAmount", 100.0, 0.0, 400.0) / 100.0;
    // `n` copies, their weights adding up to 1.
    let build = |n: usize| -> Vec<Pose> {
        let mut poses: Vec<Pose> = (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                let part = (1.0 - t) * amount;
                let (s, c) = (turn * part).sin_cos();
                (zoom.powf(part), s, c, [shift[0] * part, shift[1] * part], (1.0 + lean * (2.0 * t - 1.0)).max(0.0))
            })
            .collect();
        let total: f32 = poses.iter().map(|q| q.4).sum();
        for q in &mut poses {
            q.4 /= total.max(1e-6);
        }
        poses
    };
    let edge = if wraps.contains(&Wrap::No) { Edge::Transparent } else { Edge::Repeat };
    let src = Padded::of(w, h, frame.pixels, edge);
    let (wf, hf) = (w as f32, h as f32);
    let at = p.point("echoCenter", [w as f64, h as f64]);
    let (cx, cy) = (at[0] as f32, at[1] as f32);
    let read = |&(z, s, c, d, _): &Pose, x: f32, y: f32| {
        let (dx, dy) = (x - cx - d[0], y - cy - d[1]);
        [cx + (dx * c + dy * s) / z, cy + (-dx * s + dy * c) / z]
    };
    let mix = |poses: &[Pose], x: f32, y: f32| {
        let mut acc = [0.0f32; 4];
        for pose in poses {
            let mut q = picture(read(pose, x, y));
            for (a, len) in [(0, wf), (1, hf)] {
                if wraps[a] != Wrap::No {
                    q[a] = wraps[a].fold(q[a], len);
                    if edge == Edge::Transparent {
                        q[a] = q[a].clamp(0.5, (len - 0.5).max(0.5));
                    }
                }
            }
            let v = src.at(q[0], q[1]);
            for ch in 0..4 {
                acc[ch] += v[ch] * pose.4;
            }
        }
        acc
    };
    let full = build(steps.min(MOST_COPIES));
    if steps <= FULL_STEPS {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                *o = mix(&full, (i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            }
        });
        return;
    }
    // Copies only a few pixels apart (around the centre of a zoom) stay sharp: a few are enough
    // there, at full resolution.
    let short = build(9);
    // A large turn can bring the first and last copy together with a long way between them.
    let can_be_short = turn.abs() * amount < 1.5;
    let span = |x: f32, y: f32| match (full.first(), full.last()) {
        (Some(a), Some(b)) if can_be_short => {
            let (p, q) = (read(a, x, y), read(b, x, y));
            (p[0] - q[0]).abs() + (p[1] - q[1]).abs()
        }
        _ => f32::MAX,
    };
    // Grid points well inside the sharp area are never read.
    let half = majestic_core::fill::coarse_field(w, h, 2, |x, y| if span(x, y) < 4.0 { [0.0; 4] } else { mix(&full, x, y) });
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            *o = if span(x, y) < 8.0 { mix(&short, x, y) } else { half.get(y0 * w + i).copied().unwrap_or([0.0; 4]) };
        }
    });
}

#[cfg(test)]
mod tests;
