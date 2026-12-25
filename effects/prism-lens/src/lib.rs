//! # M_PrismLens
//!
//! Prismatic reflections, as if the shot were filmed through a cut-glass prism held in front of
//! the lens: the picture (or, with *Threshold*, only its bright parts) shows again, mirrored,
//! inside facets.
//!
//! * *Mode*: one facet (**Single**), a line of *Copies* each *Distance* further along
//!   *Direction* (**Linear**), or *Copies* facets around a ring of radius *Distance* (**Radial**).
//! * *Shape*: a regular polygon of *Sides*, or an ellipse; *Size* (radius, % of the frame
//!   height), *Rotate*, *Softness* (edge feather, % of the size). Each copy is *Size Fade* %
//!   smaller and *Opacity Fade* % fainter than the one before.
//! * Inside a facet the picture is mirrored through the facet's centre around *Reflection
//!   Center* and scaled by *Reflection Zoom*; red and blue are sampled *Chromatic Shift* px
//!   apart at the facet's edge, giving rainbow fringes.
//! * *Start Offset*, *Reflect Both Directions*, *Ring Start / Total Angle*, *Rows* and
//!   *Relative Width* lay the facets out; the source can be blurred, turned, flipped and
//!   wrapped; the reflections can be tinted by a three-point gradient and given a glow.
//! * *Combine*: **Composite** lays the facets over the picture like pieces of glass; the other
//!   modes add their light to it, or show it alone.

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
use majestic_core::finish::{LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider, join};
use majestic_core::sample::{Edge, Padded, WRAPS, Wrap, bilinear};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, fast, par};

const OWN: &[ParamDef] = &[
    popup("mode", "Mode", &["Single", "Linear", "Radial"], 0),
    popup("shape", "Shape", &["Polygon", "Ellipse"], 0),
    slider("sides", "Sides", 4.0, 3.0, 16.0, 3.0, 12.0, 0),
    slider("size", "Size %", 45.0, 1.0, 300.0, 2.0, 100.0, 1),
    point("position", "Position", [0.62, 0.45]),
    angle("rotate", "Rotate", -33.0),
    slider("copies", "Copies", 5.0, 1.0, 24.0, 1.0, 12.0, 0),
    slider("distance", "Distance %", 20.0, 0.0, 300.0, 0.0, 100.0, 1),
    angle("direction", "Direction", 30.0),
    slider("softness", "Softness %", 20.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("sizeFade", "Size Fade %", 0.0, 0.0, 90.0, 0.0, 50.0, 0),
    slider("opacityFade", "Opacity Fade %", 0.0, 0.0, 100.0, 0.0, 80.0, 0),
    slider("threshold", "Threshold %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("chroma", "Chromatic Shift", 6.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("brightness", "Brightness %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    point("source", "Reflection Center", [0.436, 0.48]),
    slider("zoom", "Reflection Zoom %", 95.0, 5.0, 2000.0, 20.0, 400.0, 0),
    popup("combine", "Combine", &["Screen", "Add", "Reflections Only", "Difference", "Overlay", "Multiply", "Composite"], 6),
    slider("relWidth", "Relative Width %", 42.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("startOffset", "Start Offset %", 0.0, -300.0, 300.0, -100.0, 100.0, 1),
    checkbox("bothWays", "Reflect Both Directions", true),
    angle("startAngle", "Ring Start Angle", 0.0),
    slider("totalAngle", "Ring Total Angle", 360.0, 0.0, 360.0, 0.0, 360.0, 1),
    slider("rows", "Rows", 1.0, 1.0, 3.0, 1.0, 3.0, 0),
    slider("rowDistance", "Row Distance %", 20.0, 0.0, 300.0, 0.0, 100.0, 1),
    slider("reflectionOpacity", "Reflection Opacity %", 90.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("sourceRotate", "Source Rotate", -2.0),
    checkbox("flipX", "Flip Horizontal", false),
    checkbox("flipY", "Flip Vertical", false),
    // Percent of the frame width.
    slider("blurSource", "Blur Source %", 0.84, 0.0, 50.0, 0.0, 5.0, 2),
    slider("thresholdSoft", "Threshold Softness %", 5.0, 0.0, 100.0, 0.0, 50.0, 1),
    popup("wrap", "Source Wrap", WRAPS, 2),
    slider("glow", "Glow %", 156.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowWidth", "Glow Width %", 20.0, 0.0, 100.0, 0.0, 30.0, 1),
    slider("glowThreshold", "Glow Threshold %", 60.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("gradient", "Gradient Opacity %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("gradColor1", "Gradient Color 1", [1.0, 0.0, 0.0, 1.0]),
    point("gradPoint1", "Gradient Point 1", [0.8, 0.24]),
    color("gradColor2", "Gradient Color 2", [0.0, 1.0, 0.0, 1.0]),
    point("gradPoint2", "Gradient Point 2", [0.02, 0.76]),
    color("gradColor3", "Gradient Color 3", [0.0, 0.0, 1.0, 1.0]),
    point("gradPoint3", "Gradient Point 3", [0.98, 0.76]),
    slider("rowStart", "Row Start Offset %", 0.0, -300.0, 300.0, -100.0, 100.0, 1),
    slider("rowOpacityFade", "Row Opacity Fade %", 0.0, 0.0, 100.0, 0.0, 80.0, 0),
    slider("rowSizeFade", "Row Size Fade %", 0.0, -100.0, 90.0, -50.0, 50.0, 0),
    slider("ringOpacityFade", "Ring Opacity Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("ringSizeFade", "Ring Size Fade %", 0.0, -100.0, 90.0, -50.0, 50.0, 0),
    angle("sourceTilt", "Source Tilt", 0.0),
    angle("sourceSwivel", "Source Swivel", 0.0),
    slider("saturation", "Reflection Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("hue", "Reflection Hue Shift", 0.0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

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

/// The source light at (`x`, `y`), wrapped, on its copy `shrink` times the size.
#[inline(always)]
fn take(light: &Padded, wrap: Wrap, [w, h]: [f32; 2], shrink: f32, x: f32, y: f32) -> majestic_core::Px {
    light.at(wrap.fold(x, w) * shrink, wrap.fold(y, h) * shrink)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("combine") != 6 {
        return majestic_core::finish::light(frame, p, time, PARAMS, |f, p, _| draw(f, p, false).map(drop));
    }
    // Composite: the facets cover the picture. The reflections are drawn alone, then laid over.
    let source = par::to_vec(frame.pixels);
    let cover = std::cell::RefCell::new(vec![]);
    let flat = p.flat_with("combine", 2.0);
    majestic_core::finish::light(frame, &p.with_flat(&flat), time, PARAMS, |f, p, _| {
        *cover.borrow_mut() = draw(f, p, true)?;
        Ok(())
    })?;
    let cover = cover.into_inner();
    let bright = (p.f("sourceBright") / 100.0) as f32;
    par::each(frame.pixels, |i, px| {
        let (o, k) = (source[i], 1.0 - cover.get(i).copied().unwrap_or(0.0));
        *px = [px[0] + o[0] * bright * k, px[1] + o[1] * bright * k, px[2] + o[2] * bright * k, fast::max(o[3], px[3])];
    });
    Ok(())
}

/// Draws the reflections; returns how much of each pixel the facets cover. With `covers`,
/// overlapping facets share a pixel instead of adding up.
fn draw(frame: &mut Frame, p: &Params, covers: bool) -> Result<Vec<f32>, Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pct = |id: &str, fb: f64, lo: f64, hi: f64| (fin(p.f(id), fb).clamp(lo, hi) / 100.0) as f32;
    let bright = pct("brightness", 150.0, 0.0, 2000.0);
    let combine = p.e("combine").min(2);
    if w == 0 || h == 0 || (bright <= 0.0 && combine != 2) {
        return Ok(vec![]);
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
    let rows = if mode == 0 { 1 } else { p.f("rows").round() as usize };
    let row_gap = pct("rowDistance", 20.0, 0.0, 300.0) * hf;
    let start = pct("startOffset", 0.0, -300.0, 300.0) * hf;
    let (first, total) = (p.f("startAngle").to_radians() as f32, (p.f("totalAngle") / 360.0) as f32);
    let opacity = pct("reflectionOpacity", 100.0, 0.0, 100.0);
    let size_fade = 1.0 - pct("sizeFade", 12.0, 0.0, 90.0);
    let op_fade = 1.0 - pct("opacityFade", 20.0, 0.0, 100.0);
    let ways: &[f32] = if mode == 1 && p.b("bothWays") { &[1.0, -1.0] } else { &[1.0] };
    let mut facets = Vec::with_capacity(n * rows * ways.len());
    for row in 0..rows {
        for way in ways {
            let across_rows = row as f32;
            let (mut r, mut op) = (r0 * (1.0 - pct("rowSizeFade", 0.0, -100.0, 90.0)).powf(across_rows), opacity * (1.0 - pct("rowOpacityFade", 0.0, 0.0, 100.0)).powf(across_rows));
            let row_start = pct("rowStart", 0.0, -300.0, 300.0) * hf * across_rows;
            for k in 0..n {
                let (cx, cy, rot) = match mode {
                    // Clockwise from up, like every Majestic VFX direction. Rows run side by side.
                    1 => {
                        let (along, across) = (way * (start + row_start + dist * k as f32), row_gap * row as f32);
                        (px0 + dir.sin() * along + dir.cos() * across, py0 - dir.cos() * along + dir.sin() * across, rot0)
                    }
                    2 => {
                        let a = first + std::f32::consts::TAU * total * k as f32 / n as f32;
                        let d = dist + row_gap * row as f32;
                        (px0 + a.sin() * d, py0 - a.cos() * d, rot0 + a)
                    }
                    _ => (px0 + dir.sin() * start, py0 - dir.cos() * start, rot0),
                };
                // The middle facet of a two-way line is drawn once.
                if !(*way < 0.0 && k == 0 && start == 0.0) {
                    // Round a ring, each copy can be smaller and fainter than the last.
                    let gone = if mode == 2 { k as f32 / n as f32 } else { 0.0 };
                    let r = r * (1.0 - gone * pct("ringSizeFade", 0.0, -100.0, 90.0));
                    let op = op * (1.0 - gone * pct("ringOpacityFade", 0.0, 0.0, 100.0));
                    facets.push(Facet { cx, cy, r: r.max(0.5), rot: (rot.cos(), rot.sin()), opacity: op });
                }
                if mode != 2 {
                    r *= size_fade;
                    op *= op_fade;
                }
            }
        }
    }
    let wide = pct("relWidth", 100.0, 1.0, 1000.0);
    let turn = p.f("sourceRotate").to_radians() as f32;
    let (turn_cos, turn_sin) = (turn.cos(), turn.sin());
    let flip = [if p.b("flipX") { -1.0f32 } else { 1.0 }, if p.b("flipY") { -1.0 } else { 1.0 }];
    let inv_wide = 1.0 / wide;
    let wrap = Wrap::from_index(p.e("wrap"));
    let soft_knee = pct("thresholdSoft", 10.0, 0.0, 100.0);
    let polygon = p.e("shape") == 0;
    let sides = fin(p.f("sides"), 6.0).clamp(3.0, 16.0).round() as f32;
    let soft = pct("softness", 8.0, 0.0, 100.0);
    let thr = pct("threshold", 50.0, 0.0, 100.0);
    let chroma = (fin(p.f("chroma"), 6.0).clamp(0.0, 500.0) as f32) * s;
    let zoom = pct("zoom", 100.0, 5.0, 2000.0);
    // Offset from a facet's centre to the offset in the source: mirrored, flipped, turned.
    let (fx, fy) = (-flip[0] / zoom, -flip[1] / zoom);
    let bend = [turn_cos * fx, -turn_sin * fy, turn_sin * fx, turn_cos * fy];

    // Source Tilt and Swivel: the reflected picture leans away from the lens.
    let lean = [p.f("sourceSwivel").to_radians().sin() as f32 / wf, p.f("sourceTilt").to_radians().sin() as f32 / wf];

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
        let k = soft_threshold(b, thr, soft_knee) * bright;
        *o = [q[0] * k, q[1] * k, q[2] * k, 0.0];
    });
    // A wide blur of the source is done on a quarter-size copy.
    let sigma = p.f("blurSource") / 100.0 * w as f64;
    let mut shrink = 1.0f32;
    if sigma >= 4.0 {
        light = majestic_core::pyramid::down_to(&majestic_core::pyramid::down_to(&light, 1), 2);
        shrink = 0.25;
    }
    if sigma > 0.0 {
        let sg = sigma * f64::from(shrink);
        majestic_core::blur::gaussian(&mut light, sg, sg);
    }
    // Tiled or mirrored, there is nothing dark past the edge to blend with.
    let light = Padded::new(&light, if wrap == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    // Many big facets on top of each other are worked out at every 2nd, 3rd … pixel, so that the
    // frame stays within the host's time limit.
    let covered: f32 = facets.iter().map(|f| fast::min(4.0 * f.r * f.r * fast::max(wide, 1.0), wf * hf)).sum();
    let mut every = 1usize;
    while every < 6 && covered / (every * every) as f32 > 6.0 * wf * hf {
        every += 1;
    }
    let grid = every as f32;
    let (aw, ah) = (w.div_ceil(every), h.div_ceil(every));
    let mut acc = vec![[0.0f32; 4]; aw * ah];
    par::rows(&mut acc, aw, |by, band| for f in &facets {
        let end = by + band.len() / aw;
        let reach = f.r * wide.max(1.0) + 1.0;
        let at = |v: f32, n: usize| (v / grid).clamp(0.0, n as f32) as usize;
        let (x0, x1) = (at((f.cx - reach).floor(), aw), at((f.cx + reach).ceil() + grid - 1.0, aw));
        let (y0, y1) = (at((f.cy - reach).floor(), ah), at((f.cy + reach).ceil() + grid - 1.0, ah));
        let feather = (soft * f.r).max(1.0);
        let shift = chroma / f.r;
        for y in y0.max(by)..y1.min(end) {
            let row = band.get_mut((y - by) * aw..(y - by) * aw + aw).unwrap_or_default();
            for (x, o) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let (dx, dy) = ((x as f32 + 0.5) * grid - f.cx, (y as f32 + 0.5) * grid - f.cy);
                // Into the facet's own frame.
                let (lx, ly) = (dx * f.rot.0 + dy * f.rot.1, -dx * f.rot.1 + dy * f.rot.0);
                let lx = lx * inv_wide;
                let d = (lx * lx + ly * ly).sqrt();
                if d >= f.r {
                    continue;
                }
                let edge = if polygon { f.r * polygon_radius(lx, ly, sides) } else { f.r };
                let m = fast::clamp((edge - d) / feather, 0.0, 1.0) * f.opacity;
                if m <= 0.0 {
                    continue;
                }
                // Mirrored through the facet's centre, about the reflection centre.
                let (mut mx, mut my) = (dx * bend[0] + dy * bend[1], dx * bend[2] + dy * bend[3]);
                if lean != [0.0; 2] {
                    let depth = fast::max(1.0 - mx * lean[0] - my * lean[1], 0.1);
                    (mx, my) = (mx / depth, my / depth);
                }
                let rr = take(&light, wrap, [wf, hf], shrink, sx + mx * (1.0 + shift), sy + my * (1.0 + shift));
                let gg = take(&light, wrap, [wf, hf], shrink, sx + mx, sy + my);
                let bb = take(&light, wrap, [wf, hf], shrink, sx + mx * (1.0 - shift), sy + my * (1.0 - shift));
                o[0] += rr[0] * m;
                o[1] += gg[1] * m;
                o[2] += bb[2] * m;
                o[3] += m;
            }
        }
    });
    if every > 1 {
        let small = Image { width: aw, height: ah, data: acc };
        acc = vec![[0.0f32; 4]; w * h];
        let step = f64::from(grid);
        par::each(&mut acc, |i, g| *g = bilinear(&small, ((i % w) as f64 + 0.5) / step, ((i / w) as f64 + 0.5) / step));
    }
    let cover = if covers { acc.iter().map(|g| fast::min(g[3], 1.0)).collect() } else { vec![] };
    if covers {
        par::each(&mut acc, |_, g| {
            let k = 1.0 / fast::max(g[3], 1.0);
            *g = [g[0] * k, g[1] * k, g[2] * k, 0.0];
        });
    }
    let (sat, hue) = (pct("saturation", 100.0, 0.0, 800.0), fin(p.f("hue"), 0.0));
    if sat != 1.0 || hue != 0.0 {
        let m = majestic_core::finish::hue_sat(hue, sat);
        par::each(&mut acc, |_, g| {
            let c = m.map(|r| fast::max(r[0] * g[0] + r[1] * g[1] + r[2] * g[2], 0.0));
            g[..3].copy_from_slice(&c);
        });
    }
    let tone = pct("gradient", 0.0, 0.0, 100.0);
    if tone > 0.0 {
        let stops = [1, 2, 3].map(|i| {
            let at = p.point(["gradPoint1", "gradPoint2", "gradPoint3"][i - 1], size);
            let c = p.color(["gradColor1", "gradColor2", "gradColor3"][i - 1]);
            (fin(at[0], 0.0) as f32, fin(at[1], 0.0) as f32, c)
        });
        par::each(&mut acc, |i, g| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
            for (sx, sy, c) in &stops {
                // Nearer points weigh more.
                let k = 1.0 / ((x - sx).powi(2) + (y - sy).powi(2)).max(1.0);
                total += k;
                for j in 0..3 {
                    sum[j] += c[j] * k;
                }
            }
            for j in 0..3 {
                g[j] *= 1.0 + (sum[j] / total - 1.0) * tone;
            }
        });
    }
    let glow = pct("glow", 0.0, 0.0, 1000.0);
    let glow_sigma = p.f("glowWidth") / 100.0 * w as f64 / 4.0;
    if glow > 0.0 && glow_sigma > 0.0 {
        let over = pct("glowThreshold", 60.0, 0.0, 400.0);
        let (sw, sh) = (w.div_ceil(4), h.div_ceil(4));
        let mut halo = Image::new(sw, sh);
        par::rows(&mut halo.data, sw, |y0, band| {
            for (i, g) in acc.iter().enumerate().skip(y0 * 4 * w).take(band.len() / sw * 4 * w) {
                if let Some(o) = band.get_mut((i / w / 4 - y0) * sw + i % w / 4) {
                    for j in 0..3 {
                        o[j] += fast::max(g[j] - over, 0.0) / 16.0;
                    }
                }
            }
        });
        majestic_core::blur::gaussian(&mut halo, glow_sigma, glow_sigma);
        par::each(&mut acc, |i, g| {
            let l = bilinear(&halo, ((i % w) as f64 + 0.5) / 4.0, ((i / w) as f64 + 0.5) / 4.0);
            for j in 0..3 {
                g[j] += l[j] * glow;
            }
        });
    }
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
    Ok(cover)
}

#[cfg(test)]
mod tests;
