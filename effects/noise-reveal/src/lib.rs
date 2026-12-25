//! # M_NoiseReveal
//!
//! An organic transition: the layer dissolves in cloudy, noise-shaped patches, optionally
//! sweeping across the frame or out from a point, with a glowing or burning edge (paper burning
//! away, embers, a magic dissolve).
//!
//! ## How it works
//!
//! 1. **Noise.** Fractal gradient noise `n` (Perlin's improved noise summed over *Detail*
//!    octaves, [`majestic_core::noise`]), with feature size *Size*, evaluated a row at a time.
//!    It has a bell-shaped distribution, so a threshold sweeping through it at a constant rate
//!    would dissolve slowly at first, quickly in the middle and slowly again. Mapping it through
//!    the normal cumulative distribution, `u = Φ(n/σ)` (tabulated from the error function),
//!    makes `u` uniform on 0–1: the dissolve removes the same share of the layer per percent of
//!    progress all the way through.
//! 2. **Direction.** The reveal value blends the noise with a ramp `r`:
//!    `s = (1 − b)·u + b·r`, `b` the *Direction Strength*. `r` is the position along *Direction
//!    Angle* across the frame (Linear) or the distance from *Center* over the farthest corner's
//!    (Radial), so the dissolve travels across the frame while keeping its ragged edge.
//! 3. **Threshold.** The shared threshold reveal ([`majestic_core::transition`]): pixels with
//!    `d = s − th < 0` are gone, with a smoothstep *Softness*; `th` sweeps so that 0 % and
//!    100 % are exact.
//! 4. **Edge.** Measured by `d`, in the same units as Softness:
//!    * **Glow**: light of *Edge Color* along the cut, `bump(d / width)·intensity` with
//!      `bump(t) = (1 − t²)²`, added over both sides of the edge.
//!    * **Burn**: the layer chars before it goes: in the band `0 < d < width` its colour is
//!      darkened by `1 − 0.9·(1 − d/width)²`, and a thin ember line of Edge Color glows right at
//!      the cut, `bump(d / (0.3·width))`.
//!
//!    The edge light is multiplied by the layer's alpha, so it follows the layer's shape (a
//!    title burns away; the empty space around it doesn't light up).
//!
//! *Transition* = Reveal On brings the layer in instead. *Width %* stretches the patches
//! sideways, *Drift X* / *Drift Y* move the clouds that many patch sizes over the transition,
//! *Edge Shift* moves the edge light off the cut, and Edge Style *Line* draws a solid border.
//!
//! *Evolution* and *Evolution Speed* move through the noise (the third noise dimension), so the
//! patches can churn while the transition runs.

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

use majestic_core::color::{Blend, blend, light_alpha};
use majestic_core::fast;
use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider,
};
use majestic_core::transition::{PROGRESS, bump, keep, progress, threshold};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("edgeStyle", "Edge Style", &["None", "Glow", "Burn", "Line"], 0),
    // Layer pixels.
    slider("size", "Size", 150.0, 2.0, 5000.0, 10.0, 800.0, 1),
    slider("detail", "Detail", 4.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("roughness", "Roughness", 55.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Percent of the reveal range.
    slider("softness", "Softness", 4.0, 0.0, 50.0, 0.0, 30.0, 1),
    popup("bias", "Direction", &["None", "Linear", "Radial"], 1),
    slider(
        "biasAmount",
        "Direction Strength",
        0.0,
        0.0,
        100.0,
        0.0,
        100.0,
        1,
    ),
    angle("angle", "Direction Angle", 90.0),
    point("center", "Center", [0.5, 0.5]),
    // Percent of the reveal range.
    slider("edgeWidth", "Edge Width", 6.0, 0.0, 50.0, 0.0, 30.0, 1),
    color("edgeColor", "Edge Color", [1.0, 0.55, 0.15, 1.0]),
    slider(
        "edgeIntensity",
        "Edge Intensity",
        2.0,
        0.0,
        50.0,
        0.0,
        10.0,
        2,
    ),
    angle("evolution", "Evolution", 0.0),
    // Turns per second.
    slider("speed", "Evolution Speed", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    slider("seed", "Seed", 1.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    popup("transition", "Transition", &["Reveal Off", "Reveal On"], 0),
    slider("stretch", "Width %", 250.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("driftX", "Drift X", 0.0, -100.0, 100.0, -10.0, 10.0, 2),
    slider("driftY", "Drift Y", 0.0, -100.0, 100.0, -10.0, 10.0, 2),
    // Percent of the reveal range.
    slider("edgeShift", "Edge Shift", 0.0, -50.0, 50.0, -20.0, 20.0, 1),
    // 1.23.0: where the clouds start, in patch sizes.
    slider("shiftX", "Shift X", 0.0, -1000.0, 1000.0, -10.0, 10.0, 2),
    slider("shiftY", "Shift Y", 0.0, -1000.0, 1000.0, -10.0, 10.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.noisereveal",
    name: "M_NoiseReveal",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Organic transition: the layer dissolves in noise-shaped patches, optionally sweeping across or out from a point, with a glowing or burning edge.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The error function, to about 1.5·10⁻⁷ (Abramowitz & Stegun 7.1.26).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let y = 1.0 - poly * (-x * x).exp();
    if x < 0.0 { -y } else { y }
}

/// Table of the normal cumulative distribution Φ over −`CDF_RANGE`…`CDF_RANGE` spreads.
const CDF_N: usize = 512;
const CDF_RANGE: f32 = 4.0;

/// Φ(z) = ½·(1 + erf(z/√2)), tabulated.
pub fn cdf_table() -> Vec<f32> {
    (0..=CDF_N)
        .map(|i| {
            let z = (i as f64 / CDF_N as f64 * 2.0 - 1.0) * CDF_RANGE as f64;
            (0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2))) as f32
        })
        .collect()
}

/// Φ(z) from the table.
#[inline(always)]
pub fn cdf(table: &[f32], z: f32) -> f32 {
    let f = fast::clamp(
        (z / CDF_RANGE + 1.0) * 0.5 * CDF_N as f32,
        0.0,
        CDF_N as f32 - 1e-3,
    );
    let i = f as usize;
    match (table.get(i), table.get(i + 1)) {
        (Some(a), Some(b)) => a + (b - a) * (f - i as f32),
        _ => 0.5,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeStyle {
    None,
    Glow,
    Burn,
    Line,
}

/// A solid border of `colour`, `width` wide, where `d` (the distance from the cut) is near 0,
/// over a layer of alpha `a0`.
#[inline(never)]
fn border(mut out: [f32; 4], a0: f32, d: f32, width: f32, colour: [f32; 4]) -> [f32; 4] {
    let f = keep(0.5 * width - d.abs(), 0.25 * width) * fast::clamp(colour[3], 0.0, 1.0);
    if f > 0.0 {
        let line = [colour[0] * a0, colour[1] * a0, colour[2] * a0, a0];
        for c in 0..4 {
            out[c] += (line[c] - out[c]) * f;
        }
    }
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut prog = progress(p.f("progress"));
    if p.e("transition") == 1 {
        prog = 1.0 - prog;
    }
    if w == 0 || h == 0 || prog <= 0.0 {
        return Ok(());
    }
    if prog >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let style = match p.e("edgeStyle") {
        1 => EdgeStyle::Glow,
        2 => EdgeStyle::Burn,
        3 => EdgeStyle::Line,
        _ => EdgeStyle::None,
    };
    let soft = (p.f("softness") / 100.0) as f32;
    let ew = if style == EdgeStyle::None {
        0.0
    } else {
        fast::max((p.f("edgeWidth") / 100.0) as f32, 1e-3)
    };
    let fin = |id: &str, d: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        if v.is_finite() { v.clamp(lo, hi) } else { d }
    };
    let shift = if style == EdgeStyle::None { 0.0 } else { (fin("edgeShift", 0.0, -50.0, 50.0) / 100.0) as f32 };
    let stretch = fin("stretch", 250.0, 10.0, 1000.0) / 100.0;
    // Patches drift as the transition runs.
    let drift = [
        fin("shiftX", 0.0, -1000.0, 1000.0) + fin("driftX", 0.0, -100.0, 100.0) * f64::from(prog),
        fin("shiftY", 0.0, -1000.0, 1000.0) + fin("driftY", 0.0, -100.0, 100.0) * f64::from(prog),
    ];
    let th = threshold(prog, 0.5 * soft + ew + shift.abs());
    let ec = p.color("edgeColor");
    let gain = p.f("edgeIntensity") as f32;
    let edge_rgb = [ec[0] * gain, ec[1] * gain, ec[2] * gain];

    // Noise.
    let cell = (p.f("size") * frame.scale).max(1e-3);
    let z = p.f("evolution") / 360.0 + p.f("speed") * time;
    let z = if z.is_finite() { z } else { 0.0 };
    let noise = Gradient::new(p.f("seed") as u32);
    let (octaves, rough) = (p.f("detail") as f32, (p.f("roughness") / 100.0) as f32);
    let table = cdf_table();
    let inv_std = 1.0 / Gradient::STD;

    // Direction ramp.
    let b = match p.e("bias") {
        0 => 0.0,
        _ => (p.f("biasAmount") / 100.0) as f32,
    };
    let radial = p.e("bias") == 2;
    let (wf, hf) = (w as f64, h as f64);
    let c = p.point("center", [wf, hf]);
    let c = if c[0].is_finite() && c[1].is_finite() {
        [c[0].clamp(-1e7, 1e7), c[1].clamp(-1e7, 1e7)]
    } else {
        [wf / 2.0, hf / 2.0]
    };
    let a = p.f("angle").to_radians();
    let a = if a.is_finite() { a } else { 0.0 };
    let along = [a.sin() as f32, -a.cos() as f32];
    let corners = [[0.0, 0.0], [wf, 0.0], [0.0, hf], [wf, hf]]
        .map(|q| [(q[0] - c[0]) as f32, (q[1] - c[1]) as f32]);
    let us = corners.map(|d| d[0] * along[0] + d[1] * along[1]);
    let u_min = us.iter().cloned().fold(f32::MAX, f32::min);
    let u_max = us.iter().cloned().fold(f32::MIN, f32::max);
    let inv_extent = 1.0 / fast::max(u_max - u_min, 1e-3);
    let r_max = corners
        .iter()
        .map(|d| (d[0] * d[0] + d[1] * d[1]).sqrt())
        .fold(1e-3, f32::max);

    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let mut n_row = vec![0.0f32; w];
        let mut buf = Vec::new();
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let yc = y as f64 + 0.5;
            noise.fbm_row(
                0.5 / (cell * stretch) - drift[0],
                1.0 / (cell * stretch),
                yc / cell - drift[1],
                z,
                octaves,
                rough,
                &mut buf,
                &mut n_row,
            );
            let dy = (yc - c[1]) as f32;
            for (x, (o, n)) in row.iter_mut().zip(&n_row).enumerate() {
                // Transparent pixels stay transparent (the edge light follows the layer's alpha).
                if o[3] <= 0.0 {
                    continue;
                }
                let u = cdf(&table, n * inv_std);
                let s = if b > 0.0 {
                    let dx = (x as f64 + 0.5 - c[0]) as f32;
                    let r = if radial {
                        (dx * dx + dy * dy).sqrt() / r_max
                    } else {
                        (dx * along[0] + dy * along[1] - u_min) * inv_extent
                    };
                    u + (fast::clamp(r, 0.0, 1.0) - u) * b
                } else {
                    u
                };
                let d = s - th;
                let k = keep(d, soft);
                let a0 = o[3];
                let mut out = [o[0] * k, o[1] * k, o[2] * k, a0 * k];
                match style {
                    EdgeStyle::None => {}
                    EdgeStyle::Glow => {
                        let g = bump((d - shift) / ew) * a0;
                        if g > 0.0 {
                            let l = [edge_rgb[0] * g, edge_rgb[1] * g, edge_rgb[2] * g];
                            out = blend(out, [l[0], l[1], l[2], light_alpha(l)], Blend::Add);
                        }
                    }
                    EdgeStyle::Line => {
                        // A solid border of Edge Color, Edge Width wide, along the cut.
                        out = border(out, a0, d - shift, ew, ec);
                    }
                    EdgeStyle::Burn => {
                        let d = d - shift;
                        if d > 0.0 && d < ew {
                            let t = 1.0 - d / ew;
                            let char = 1.0 - 0.9 * t * t;
                            out = [out[0] * char, out[1] * char, out[2] * char, out[3]];
                        }
                        let g = bump(d / (0.3 * ew)) * a0;
                        if g > 0.0 {
                            let l = [edge_rgb[0] * g, edge_rgb[1] * g, edge_rgb[2] * g];
                            out = blend(out, [l[0], l[1], l[2], light_alpha(l)], Blend::Add);
                        }
                    }
                }
                *o = out;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
