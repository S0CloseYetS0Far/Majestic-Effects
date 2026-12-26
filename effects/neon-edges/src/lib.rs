//! # M_NeonEdges
//!
//! Glowing neon outlines: the picture's edges are found, drawn as bright lines in a neon
//! colour (or the picture's own colours) and given a soft glow, optionally over a darkened
//! picture.
//!
//! ## How it works
//!
//! 1. **Edge strength.** Edges are where brightness changes quickly. The brightness `L` is the
//!    premultiplied luminance (so a shape's outline against transparency counts too) or just
//!    the alpha (*Edges From: Alpha*, the layer's outline only). Its gradient is measured by
//!    central differences `d` pixels either way, `g = (L(x + d) − L(x − d), L(y + d) − L(y − d))`
//!    with `d` = half the *Edge Width*, read with bilinear filtering so the width can be
//!    animated smoothly. The edge strength `|g|` is 1 across a sharp step from black to white,
//!    over a band *Edge Width* pixels wide.
//! 2. **Threshold.** `m = (|g| − T) / (1 − T)`, clamped to 0–1: gentle gradients (below the
//!    *Edge Threshold* `T`) are ignored and full steps become full-strength lines.
//! 3. **Colour.** The line takes *Neon Color*, or (*Color From: Picture*) the colour of the
//!    brighter side of the edge, so a red shape gets a red outline.
//! 4. **Glow.** The lines are blurred at three sizes up to *Glow Radius* and summed (the same
//!    multi-size pyramid glow as M_BloomGlow, [`majestic_core::glow`]): a bright core with a
//!    wide haze.
//! 5. **Composite.** The picture is dimmed to *Background*, and the lines (× *Core Intensity*)
//!    plus the glow (× *Glow Intensity*) are laid over it with Add or Screen. Background 0
//!    gives neon lines on black.
//!
//! ## Bounds
//!
//! The glow is drawn inside the layer's buffer: on text and shape layers that is the whole
//! composition. On footage and solids, use an adjustment layer.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::{ADD_FIRST, LIGHT};
use majestic_core::color::{Blend, LUMA_709, blend, light_alpha, unpremultiply};
use majestic_core::fast;
use majestic_core::glow::{Plan, WIDTHS, layer_sigmas, layer_weights};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, join, popup, slider};
use majestic_core::pyramid::{down2, up2_row};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    popup("from", "Edges From", &["Luminance", "Alpha (Shape)"], 0),
    slider(
        "threshold",
        "Edge Threshold",
        10.0,
        0.0,
        100.0,
        0.0,
        100.0,
        1,
    ),
    // Layer pixels.
    slider("width", "Edge Width", 2.0, 0.5, 100.0, 0.5, 20.0, 1),
    popup("colorFrom", "Color From", &["Neon Color", "Picture"], 1),
    color("color", "Neon Color", [0.15, 0.75, 1.0, 1.0]),
    slider("core", "Core Intensity", 1.0, 0.0, 10.0, 0.0, 4.0, 2),
    // Layer pixels; the widest glow layer reaches this far.
    slider("radius", "Glow Radius", 150.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider("glow", "Glow Intensity", 2.0, 0.0, 20.0, 0.0, 5.0, 2),
    slider("background", "Background", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("blend", "Blend Mode", ADD_FIRST, 1),
    popup("output", "Output", &["Composite", "Edges and Glow Only", "Edges Only"], 0),
    slider("smooth", "Edges Smooth", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + WIDTHS.len() + LIGHT.len() }>(&[OWN, WIDTHS, LIGHT]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.neonedges",
    name: "M_NeonEdges",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Glowing neon outlines from the picture's edges (luminance or shape), in a neon colour or the picture's own, over a dimmed or black background.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Glow layers (σ doubling up to Glow Radius / 3).
pub const GLOW_LAYERS: usize = 3;

/// The edge lines: per pixel, premultiplied light of the line's colour times its strength
/// (before Core Intensity). `step` is `d` in buffer pixels, `thr` the threshold 0–1.
pub fn edge_light(
    px: &[[f32; 4]],
    w: usize,
    h: usize,
    alpha: bool,
    step: f32,
    thr: f32,
    neon: Option<[f32; 3]>,
) -> Image {
    let mut out = Image::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }
    let light: Vec<f32> = majestic_core::par::map(px.len(), |i| {
        let p = &px[i];
        if alpha { p[3] } else { LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2] }
    });
    let inv = 1.0 / fast::max(1.0 - thr, 0.05);
    let d = fast::max(step, 0.25);
    // `d` lies between two pixels, the same two for every pixel of a row: `far` whole pixels
    // away and one more, `t` of the way. Past the frame its outermost pixels repeat, so that its
    // own edge is never mistaken for one.
    let far = d as usize;
    let t = d - far as f32;
    let m = far + 1;
    let line = |y: isize| &light[y.clamp(0, h as isize - 1) as usize * w..][..w];
    majestic_core::par::rows(&mut out.data, w, |y0, band| {
        let mut wide = vec![0.0f32; w + 2 * m];
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let yc = y as f32 + 0.5;
            let own = line(y as isize);
            wide[..m].fill(own[0]);
            wide[m..m + w].copy_from_slice(own);
            wide[m + w..].fill(own[w - 1]);
            let (left, right) = (wide[..w + 1].windows(2), wide[m + far..].windows(2));
            let (y, near, next) = (y as isize, far as isize, m as isize);
            let above = line(y - near).iter().zip(line(y - next));
            let below = line(y + near).iter().zip(line(y + next));
            for (x, ((((o, l), r), a), b)) in row.iter_mut().zip(left).zip(right).zip(above).zip(below).enumerate() {
                let xc = x as f32 + 0.5;
                let gx = r[0] + (r[1] - r[0]) * t - (l[1] + (l[0] - l[1]) * t);
                let gy = b.0 + (b.1 - b.0) * t - (a.0 + (a.1 - a.0) * t);
                let m = fast::clamp(((gx * gx + gy * gy).sqrt() - thr) * inv, 0.0, 1.0);
                if m <= 0.0 {
                    continue;
                }
                let rgb = match neon {
                    Some(c) => c,
                    None => {
                        // The picture's colour on the brighter side of the edge (nearest pixel).
                        let (sx, sy) = if gx.abs() >= gy.abs() {
                            (if gx >= 0.0 { xc + d } else { xc - d }, yc)
                        } else {
                            (xc, if gy >= 0.0 { yc + d } else { yc - d })
                        };
                        let (ix, iy) = (
                            (sx.max(0.0) as usize).min(w - 1),
                            (sy.max(0.0) as usize).min(h - 1),
                        );
                        unpremultiply(px.get(iy * w + ix).copied().unwrap_or([0.0; 4]))
                    }
                };
                *o = [rgb[0] * m, rgb[1] * m, rgb[2] * m, m];
            }
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    // The Background control is the shared Source Brightness by its older name.
    let mut flat = p.flat_with("sourceBright", p.f("sourceBright") * p.f("background") / 100.0);
    // "Edges Only" is "Edges and Glow Only" without the glow (the shared controls know the
    // latter as the light alone, and would otherwise bring the glow back).
    if p.e("output") == 2 {
        flat = p.with_flat(&flat).flat_with("glow", 0.0);
        flat = p.with_flat(&flat).flat_with("output", 1.0);
    }
    majestic_core::finish::light(frame, &p.with_flat(&flat), time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let core = p.f("core") as f32;
    let only = p.e("output") > 0;
    let glow_k = p.f("glow") as f32;
    let neon = if p.e("colorFrom") == 1 {
        None
    } else {
        let c = p.color("color");
        Some([c[0], c[1], c[2]])
    };
    let step = (p.f("width") * 0.5 * frame.scale) as f32;
    let soft = p.f("smooth") * frame.scale / 3.0;
    let smooth = (soft > 0.1).then(|| {
        let mut img = Image::from_pixels(w, h, frame.pixels);
        majestic_core::blur::gaussian(&mut img, soft, soft);
        img
    });
    let lines = edge_light(
        smooth.as_ref().map_or(&*frame.pixels, |s| &s.data),
        w,
        h,
        p.e("from") == 1,
        step,
        (p.f("threshold") / 100.0) as f32,
        neon,
    );

    // The glow of the lines, on the pyramid (see M_BloomGlow).
    let sigmas = layer_sigmas(p.f("radius") * frame.scale, GLOW_LAYERS);
    let weights = layer_weights(GLOW_LAYERS, 1.0);
    let plan = Plan::with_widths(&sigmas, &weights, p, w, h);
    let with_glow = glow_k > 0.0 && sigmas.iter().any(|s| *s > 0.0);
    let base_level = plan.base_level();
    let halo = if with_glow {
        let base = if base_level == 1 {
            down2(&lines)
        } else {
            Image { width: w, height: h, data: majestic_core::par::to_vec(&lines.data) }
        };
        Some(plan.glow(base, base_level))
    } else {
        None
    };

    let mode = if p.e("blend") == 1 {
        Blend::Screen
    } else {
        Blend::Add
    };
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let mut line = vec![[0.0f32; 4]; w];
        let mut scratch = Vec::new();
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let Some(edges) = lines.data.get(y * w..y * w + w) else {
                continue;
            };
            match &halo {
                Some(g) if base_level == 1 => up2_row(g, y, &mut line, &mut scratch),
                Some(g) => {
                    if let Some(src) = g.data.get(y * w..y * w + w) {
                        line.copy_from_slice(src);
                    }
                }
                None => line.fill([0.0; 4]),
            }
            for ((o, e), g) in row.iter_mut().zip(edges).zip(&line) {
                let rgb = [
                    e[0] * core + g[0] * glow_k,
                    e[1] * core + g[1] * glow_k,
                    e[2] * core + g[2] * glow_k,
                ];
                let light = [rgb[0], rgb[1], rgb[2], light_alpha(rgb)];
                *o = if only { light } else { blend(*o, light, mode) };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
