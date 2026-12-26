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
use majestic_core::noise::{hash2, unit};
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
    // Added in 1.24.
    slider("bias", "Spacing Bias %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("chromaSteps", "Chromatic Steps", 3.0, 3.0, 16.0, 3.0, 16.0, 0),
    slider("lights", "Floating Lights", 0.0, 0.0, 64.0, 0.0, 32.0, 0),
    slider("lightsBright", "Lights Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    // Percent of the frame height.
    slider("lightsSize", "Lights Size %", 6.0, 0.1, 100.0, 1.0, 30.0, 1),
    // Percent of the frame height per second.
    slider("lightsDriftX", "Lights Drift X %", 8.0, -500.0, 500.0, -50.0, 50.0, 1),
    slider("lightsDriftY", "Lights Drift Y %", -9.0, -500.0, 500.0, -50.0, 50.0, 1),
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
    let a = (t - t.floor() - 0.5) / sides;
    apothem(sides) / fast::max(fast::sin_cos_turns(a).1, 1e-4)
}

/// How far the middle of a side is from the centre, the corners being at 1.
#[inline(always)]
fn apothem(sides: f32) -> f32 {
    fast::sin_cos_turns(0.5 / sides).1
}

/// The source light at (`x`, `y`), wrapped, on its copy `shrink` times the size.
#[inline(always)]
fn take(light: &Light, wrap: Wrap, [w, h]: [f32; 2], shrink: f32, x: f32, y: f32) -> majestic_core::Px {
    let (x, y) = (wrap.fold(x, w) * shrink, wrap.fold(y, h) * shrink);
    let block = |v: f32, n: usize| ((v * (1.0 / BLOCK as f32)) as usize).min(n - 1);
    if !light.lit.is_empty() && light.lit.get(block(y, light.rows) * light.cols + block(x, light.cols)) == Some(&false) {
        return [0.0; 4];
    }
    light.img.at(x, y)
}

/// The light to reflect, and which blocks of it hold any: most of a picture lies under the
/// threshold, and those reads need no picture memory.
struct Light {
    img: Padded,
    lit: Vec<bool>,
    cols: usize,
    rows: usize,
}

const BLOCK: usize = 8;

impl Light {
    fn new(light: &Image, edge: Edge) -> Light {
        let (w, h) = (light.width, light.height);
        let (cols, rows) = (w.div_ceil(BLOCK).max(1), h.div_ceil(BLOCK).max(1));
        // A read between pixels also takes the next one, so a block looks one pixel past itself.
        let span = |b: usize, n: usize| (b * BLOCK).saturating_sub(1)..((b + 1) * BLOCK + 1).min(n);
        let mut lit = par::map(cols * rows, |b| {
            let xs = span(b % cols, w);
            span(b / cols, h).any(|y| light.data.get(y * w + xs.start..y * w + xs.end).is_some_and(|r| r.iter().any(|p| *p != [0.0; 4])))
        });
        // Mostly bright: looking first would only add to the reads.
        if lit.iter().filter(|l| !**l).count() * 3 < lit.len() {
            lit = Vec::new();
        }
        Light { img: Padded::new(light, edge), lit, cols, rows }
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("combine") != 6 {
        return majestic_core::finish::light(frame, p, time, PARAMS, |f, p, t| draw(f, p, false, t).map(drop));
    }
    // Composite: the facets cover the picture. The reflections are drawn alone, then laid over.
    let source = par::to_vec(frame.pixels);
    let cover = std::cell::RefCell::new(vec![]);
    let flat = p.flat_with("combine", 2.0);
    majestic_core::finish::light(frame, &p.with_flat(&flat), time, PARAMS, |f, p, t| {
        *cover.borrow_mut() = draw(f, p, true, t)?;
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
fn draw(frame: &mut Frame, p: &Params, covers: bool, time: f64) -> Result<Vec<f32>, Error> {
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
    // Bunches a line's copies towards its start (positive) or end (negative); the ends stay put.
    let bias = pct("bias", 0.0, -100.0, 100.0);
    let spaced = |k: usize| {
        let k = k as f32;
        if bias == 0.0 || n < 2 { k } else { k + bias * k * (k / (n - 1) as f32 - 1.0) }
    };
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
                        let (along, across) = (way * (start + row_start + dist * spaced(k)), row_gap * row as f32);
                        (px0 + dir.sin() * along + dir.cos() * across, py0 - dir.cos() * along + dir.sin() * across, rot0)
                    }
                    2 => {
                        let a = first + std::f32::consts::TAU * total * spaced(k) / n as f32;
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
    // More than three chromatic steps: shift factor and colour share of each, adding up to one.
    let steps = fin(p.f("chromaSteps"), 3.0).clamp(3.0, 16.0).round() as usize;
    let taps: Vec<(f32, [f32; 3])> = if steps > 3 {
        let share = |i: usize| {
            let t = i as f32 / (steps - 1) as f32;
            [(1.0 - 2.0 * t).max(0.0), 1.0 - (2.0 * t - 1.0).abs(), (2.0 * t - 1.0).max(0.0)]
        };
        let mut sum = [0.0f32; 3];
        for i in 0..steps {
            let c = share(i);
            sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
        }
        (0..steps)
            .map(|i| {
                let c = share(i);
                (1.0 - 2.0 * i as f32 / (steps - 1) as f32, [c[0] / sum[0], c[1] / sum[1], c[2] / sum[2]])
            })
            .collect()
    } else {
        Vec::new()
    };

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
    let light = Light::new(&light, if wrap == Wrap::No { Edge::Transparent } else { Edge::Repeat });
    // Many big facets on top of each other are worked out at every 2nd, 3rd … pixel, so that the
    // frame stays within the host's time limit.
    // (More chromatic steps read the picture that many times more.)
    let covered = facets.iter().map(|f| fast::min(4.0 * f.r * f.r * fast::max(wide, 1.0), wf * hf)).sum::<f32>() * steps as f32 / 3.0;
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
        // Nearer the centre than this, no side of the polygon is felt.
        let whole = f.r * apothem(sides) - feather;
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
                let edge = if polygon && d > whole { f.r * polygon_radius(lx, ly, sides) } else { f.r };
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
                if taps.is_empty() {
                    let rr = take(&light, wrap, [wf, hf], shrink, sx + mx * (1.0 + shift), sy + my * (1.0 + shift));
                    let gg = take(&light, wrap, [wf, hf], shrink, sx + mx, sy + my);
                    let bb = take(&light, wrap, [wf, hf], shrink, sx + mx * (1.0 - shift), sy + my * (1.0 - shift));
                    o[0] += rr[0] * m;
                    o[1] += gg[1] * m;
                    o[2] += bb[2] * m;
                } else {
                    for (at, share) in &taps {
                        let k = 1.0 + shift * at;
                        let q = take(&light, wrap, [wf, hf], shrink, sx + mx * k, sy + my * k);
                        for c in 0..3 {
                            o[c] += q[c] * share[c] * m;
                        }
                    }
                }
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
    let count = fin(p.f("lights"), 0.0).clamp(0.0, 64.0).round() as u32;
    if count > 0 {
        float_lights(&mut acc, w, h, p, count, fin(time, 0.0));
    }
    let tone = pct("gradient", 0.0, 0.0, 100.0);
    if tone > 0.0 {
        let stops = [1, 2, 3].map(|i| {
            let at = p.point(["gradPoint1", "gradPoint2", "gradPoint3"][i - 1], size);
            let c = p.color(["gradColor1", "gradColor2", "gradColor3"][i - 1]);
            (fin(at[0], 0.0) as f32, fin(at[1], 0.0) as f32, c)
        });
        par::rows(&mut acc, w, |y0, band| {
            for (r, row) in band.chunks_exact_mut(w).enumerate() {
                let down = stops.map(|s| ((y0 + r) as f32 - s.1).powi(2));
                for (x, g) in row.iter_mut().enumerate() {
                    // No light, nothing to colour.
                    if g[0] == 0.0 && g[1] == 0.0 && g[2] == 0.0 {
                        continue;
                    }
                    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
                    for ((sx, _, c), dy2) in stops.iter().zip(&down) {
                        // Nearer points weigh more.
                        let dx = x as f32 - sx;
                        let k = 1.0 / fast::max(dx * dx + dy2, 1.0);
                        total += k;
                        for j in 0..3 {
                            sum[j] += c[j] * k;
                        }
                    }
                    let inv = 1.0 / total;
                    for j in 0..3 {
                        g[j] *= 1.0 + (sum[j] * inv - 1.0) * tone;
                    }
                }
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
            for (r, row) in band.chunks_exact_mut(sw).enumerate() {
                for line in acc[(y0 + r) * 4 * w..].chunks_exact(w).take(4) {
                    for (o, four) in row.iter_mut().zip(line.chunks(4)) {
                        for g in four {
                            if g[0] > over || g[1] > over || g[2] > over {
                                for j in 0..3 {
                                    o[j] += fast::max(g[j] - over, 0.0) / 16.0;
                                }
                            }
                        }
                    }
                }
            }
        });
        majestic_core::blur::gaussian(&mut halo, glow_sigma, glow_sigma);
        let halo = Padded::new(&halo, Edge::Transparent);
        par::rows(&mut acc, w, |y0, band| {
            let mut line = Vec::new();
            for (r, row) in band.chunks_exact_mut(w).enumerate() {
                // Four pixels between every two of the small picture's, the same way each time.
                halo.level_line(((y0 + r) as f32 + 0.5) / 4.0, glow).mixed(&mut line);
                for (i, two) in line.windows(2).enumerate() {
                    let first = (4 * i).saturating_sub(2);
                    for (k, g) in row.iter_mut().enumerate().take(4 * i + 2).skip(first) {
                        let t = (k + 2 - 4 * i) as f32 * 0.25 + 0.125;
                        for j in 0..3 {
                            g[j] += two[0][j] + (two[1][j] - two[0][j]) * t;
                        }
                    }
                }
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

/// Soft round lights drifting across the frame, leaving one side and coming back on the other.
fn float_lights(acc: &mut [[f32; 4]], w: usize, h: usize, p: &Params, count: u32, time: f64) {
    let fin = |id: &str| if p.f(id).is_finite() { p.f(id) } else { 0.0 };
    let gain = (fin("lightsBright").clamp(0.0, 1000.0) / 100.0) as f32;
    let size = fin("lightsSize").clamp(0.1, 100.0) / 100.0 * h as f64;
    let drift = ["lightsDriftX", "lightsDriftY"].map(|id| fin(id).clamp(-500.0, 500.0) / 100.0 * h as f64 * time);
    let spots: Vec<([f32; 2], f32, f32)> = (0..count)
        .map(|i| {
            let r = |k: u32| f64::from(unit(hash2(i, k, 0x11f7)));
            let radius = size * (0.4 + r(0));
            let speed = 0.6 + 0.8 * r(1);
            let spot = |v: f64, n: usize, d: f64| {
                let span = n as f64 + 2.0 * radius;
                ((v * span + d * speed).rem_euclid(span) - radius) as f32
            };
            ([spot(r(2), w, drift[0]), spot(r(3), h, drift[1])], radius.max(0.5) as f32, gain * (0.3 + 0.7 * r(4) as f32))
        })
        .collect();
    par::rows(acc, w, |y0, band| {
        for (j, row) in band.chunks_exact_mut(w).enumerate() {
            let y = (y0 + j) as f32 + 0.5;
            for &([cx, cy], r, k) in &spots {
                let dy = y - cy;
                if dy.abs() >= r {
                    continue;
                }
                let half = (r * r - dy * dy).sqrt();
                let (x0, x1) = (fast::clamp(cx - half, 0.0, w as f32) as usize, fast::clamp(cx + half + 1.0, 0.0, w as f32) as usize);
                for (i, o) in row.get_mut(x0..x1).unwrap_or_default().iter_mut().enumerate() {
                    let dx = (x0 + i) as f32 + 0.5 - cx;
                    let q = fast::max(1.0 - (dx * dx + dy * dy) / (r * r), 0.0);
                    let v = k * q * q;
                    *o = [o[0] + v, o[1] + v, o[2] + v, o[3]];
                }
            }
        }
    });
}

#[cfg(test)]
mod tests;
