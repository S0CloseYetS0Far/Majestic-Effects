//! # M_PrismLens
//!
//! Prismatic reflections, as if the shot were filmed through a cut-glass prism held in front of
//! the lens: the bright parts of the picture (above *Threshold*, soft knee) show again,
//! mirrored, inside facets.
//!
//! * *Mode*: one facet (**Single**), a line of *Copies* each *Distance* further along
//!   *Direction* (**Linear**), or *Copies* facets around a ring of radius *Distance* (**Radial**).
//! * *Shape*: a regular polygon of *Sides*, or an ellipse; *Size* (radius, % of the frame
//!   height), *Rotate*, *Softness* (edge feather, % of the size). Each copy is *Size Fade* %
//!   smaller and *Opacity Fade* % fainter than the one before.
//! * Inside a facet the picture is mirrored through the facet's centre around *Reflection
//!   Center* and scaled by *Reflection Zoom*; red and blue are sampled *Chromatic Shift* px
//!   apart at the facet's edge, giving rainbow fringes.
//! * *Combine*: Screen or Add the reflections over the layer, or show them alone.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Brightness, soft_threshold};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, fast, par};

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Mode", &["Single", "Linear", "Radial"], 1),
    popup("shape", "Shape", &["Polygon", "Ellipse"], 0),
    slider("sides", "Sides", 6.0, 3.0, 16.0, 3.0, 12.0, 0),
    slider("size", "Size %", 22.0, 1.0, 300.0, 2.0, 100.0, 1),
    point("position", "Position", [0.62, 0.45]),
    angle("rotate", "Rotate", -33.0),
    slider("copies", "Copies", 5.0, 1.0, 24.0, 1.0, 12.0, 0),
    slider("distance", "Distance %", 20.0, 0.0, 300.0, 0.0, 100.0, 1),
    angle("direction", "Direction", 30.0),
    slider("softness", "Softness %", 8.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("sizeFade", "Size Fade %", 12.0, 0.0, 90.0, 0.0, 50.0, 0),
    slider("opacityFade", "Opacity Fade %", 20.0, 0.0, 100.0, 0.0, 80.0, 0),
    slider("threshold", "Threshold %", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("chroma", "Chromatic Shift", 6.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("brightness", "Brightness %", 150.0, 0.0, 2000.0, 0.0, 400.0, 0),
    point("source", "Reflection Center", [0.5, 0.5]),
    slider("zoom", "Reflection Zoom %", 100.0, 5.0, 2000.0, 20.0, 400.0, 0),
    popup("combine", "Combine", &["Screen", "Add", "Reflections Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.prismlens",
    name: "M_PrismLens",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Prismatic lens reflections of the bright parts: one facet, a line or a ring of polygon or ellipse facets with chromatic fringes.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// One facet: centre, radius, rotation (cos, sin), opacity.
#[derive(Clone, Copy, Debug)]
pub struct Facet {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub rot: (f32, f32),
    pub opacity: f32,
}

/// How far inside a regular `sides`-gon (radius 1, a corner on +x) the local point is, as the
/// polygon's own radius in that direction: 1 at a corner, `cos(π/n)` mid-edge.
pub fn polygon_radius(lx: f32, ly: f32, sides: f32) -> f32 {
    let t = fast::atan2_turns(ly, lx) * sides;
    let a = (t - t.floor() - 0.5) * std::f32::consts::TAU / sides;
    (std::f32::consts::PI / sides).cos() / a.cos().max(1e-4)
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pct = |id: &str, fb: f64, lo: f64, hi: f64| (fin(p.f(id), fb).clamp(lo, hi) / 100.0) as f32;
    let bright = pct("brightness", 150.0, 0.0, 2000.0);
    let combine = p.e("combine").min(2);
    if w == 0 || h == 0 || (bright <= 0.0 && combine != 2) {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let (wf, hf) = (w as f32, h as f32);
    let size = [wf as f64, hf as f64];
    let pos = p.point("position", size);
    let src_c = p.point("source", size);
    let (px0, py0) = (fin(pos[0], 0.62 * size[0]) as f32, fin(pos[1], 0.45 * size[1]) as f32);
    let (sx, sy) = (fin(src_c[0], size[0] / 2.0) as f32, fin(src_c[1], size[1] / 2.0) as f32);
    let r0 = pct("size", 22.0, 1.0, 300.0) * hf;
    let dist = pct("distance", 20.0, 0.0, 300.0) * hf;
    let rot0 = fin(p.f("rotate"), -33.0).to_radians() as f32;
    let dir = fin(p.f("direction"), 30.0).to_radians() as f32;
    let mode = p.e("mode").min(2);
    let n = if mode == 0 { 1 } else { fin(p.f("copies"), 5.0).clamp(1.0, 24.0) as usize };
    let size_fade = 1.0 - pct("sizeFade", 12.0, 0.0, 90.0);
    let op_fade = 1.0 - pct("opacityFade", 20.0, 0.0, 100.0);
    let mut facets = Vec::with_capacity(n);
    let (mut r, mut op) = (r0, 1.0f32);
    for k in 0..n {
        let (cx, cy, rot) = match mode {
            // Clockwise from up, like every Majestic VFX direction.
            1 => (px0 + dir.sin() * dist * k as f32, py0 - dir.cos() * dist * k as f32, rot0),
            2 => {
                let a = std::f32::consts::TAU * k as f32 / n as f32;
                (px0 + a.sin() * dist, py0 - a.cos() * dist, rot0 + a)
            }
            _ => (px0, py0, rot0),
        };
        facets.push(Facet { cx, cy, r: r.max(0.5), rot: (rot.cos(), rot.sin()), opacity: op });
        if mode != 2 {
            r *= size_fade;
            op *= op_fade;
        }
    }
    let polygon = p.e("shape") == 0;
    let sides = fin(p.f("sides"), 6.0).clamp(3.0, 16.0).round() as f32;
    let soft = pct("softness", 8.0, 0.0, 100.0);
    let thr = pct("threshold", 50.0, 0.0, 100.0);
    let chroma = (fin(p.f("chroma"), 6.0).clamp(0.0, 500.0) as f32) * s;
    let zoom = pct("zoom", 100.0, 5.0, 2000.0);

    // The light to reflect.
    let mut light = Image::new(w, h);
    let px = &*frame.pixels;
    par::each(&mut light.data, |i, o| {
        let q = px[i];
        let a = q[3];
        if a <= 1e-6 {
            return;
        }
        let b = Brightness::MaxChannel.of([q[0] / a, q[1] / a, q[2] / a]);
        let k = soft_threshold(b, thr, 0.1) * bright;
        *o = [q[0] * k, q[1] * k, q[2] * k, 0.0];
    });
    let light = Padded::new(&light, Edge::Transparent);
    let mut acc = vec![[0.0f32; 3]; w * h];
    par::rows(&mut acc, w, |by, band| for f in &facets {
        let end = by + band.len() / w;
        let x0 = (f.cx - f.r - 1.0).floor().clamp(0.0, wf) as usize;
        let x1 = (f.cx + f.r + 1.0).ceil().clamp(0.0, wf) as usize;
        let y0 = (f.cy - f.r - 1.0).floor().clamp(0.0, hf) as usize;
        let y1 = (f.cy + f.r + 1.0).ceil().clamp(0.0, hf) as usize;
        let feather = (soft * f.r).max(1.0);
        let shift = chroma / f.r;
        for y in y0.max(by)..y1.min(end) {
            let row = band.get_mut((y - by) * w..(y - by) * w + w).unwrap_or_default();
            for (x, o) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let (dx, dy) = (x as f32 + 0.5 - f.cx, y as f32 + 0.5 - f.cy);
                // Into the facet's own frame.
                let (lx, ly) = (dx * f.rot.0 + dy * f.rot.1, -dx * f.rot.1 + dy * f.rot.0);
                let d = (lx * lx + ly * ly).sqrt();
                let edge = if polygon { f.r * polygon_radius(lx, ly, sides) } else { f.r };
                let m = fast::clamp((edge - d) / feather, 0.0, 1.0) * f.opacity;
                if m <= 0.0 {
                    continue;
                }
                // Mirrored through the facet's centre, about the reflection centre.
                let (mx, my) = (-dx / zoom, -dy / zoom);
                let rr = light.at(sx + mx * (1.0 + shift), sy + my * (1.0 + shift));
                let gg = light.at(sx + mx, sy + my);
                let bb = light.at(sx + mx * (1.0 - shift), sy + my * (1.0 - shift));
                o[0] += rr[0] * m;
                o[1] += gg[1] * m;
                o[2] += bb[2] * m;
            }
        }
    });
    par::each(frame.pixels, |i, px| {
        let g = acc[i];
        let ga = fast::clamp(fast::max(fast::max(g[0], g[1]), g[2]), 0.0, 1.0);
        match combine {
            2 => *px = [g[0], g[1], g[2], ga],
            1 => {
                for ch in 0..3 {
                    px[ch] += g[ch];
                }
                px[3] = fast::max(px[3], ga);
            }
            _ => {
                for ch in 0..3 {
                    px[ch] += fast::clamp(g[ch], 0.0, 1.0) * fast::max(1.0 - px[ch], 0.0);
                }
                px[3] = fast::max(px[3], ga);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
