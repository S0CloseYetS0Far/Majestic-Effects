//! # M_ChromaSplit
//!
//! Splits the red, green and blue channels apart, two ways at once:
//!
//! * **Channel offset**: every channel moves by the same vector, red one way and blue the
//!   other (*Offset Distance*, *Offset Angle*). The classic "glitch" / 3D-glasses look.
//! * **Lens aberration**: a real lens bends each wavelength by a slightly different amount
//!   (dispersion), so colours separate more and more towards the edge of the frame: *lateral
//!   chromatic aberration*. Here each channel is scaled about *Aberration Center* by a different
//!   amount. A pixel at distance `r` from the centre has its red copy pushed outward by
//!
//!   ```text
//!   d(r) = Fringe Size · (r / r_max)^Edge Falloff
//!   ```
//!
//!   and its blue copy pulled inward by the same amount (`r_max` is the distance from the
//!   centre to the farthest corner). Falloff 1 grows linearly; the default 2 keeps the middle
//!   clean and puts the fringes near the edges, as in most real lenses. A negative Fringe Size
//!   swaps the colours.
//!
//! *Spectrum* picks which channels move: red and blue in opposite directions (red/cyan and
//! blue/yellow fringes), or green against red + blue (green/magenta fringes).
//!
//! ## How a channel is moved
//!
//! To move a channel by a vector `s`, each output pixel `p` *reads* that channel at `p − s`
//! (bilinear sampling, so sub-pixel moves are smooth and can be animated). The output alpha is
//! the largest of the three samples' alphas: where only the red copy has slid past the layer's
//! edge, that pixel shows red at red's coverage. Because pixels are premultiplied, each colour
//! value is ≤ its own sample's alpha ≤ the output alpha, so the result stays a valid pixel.
//!
//! *Edges* chooses what lies outside the frame: transparent (text, shapes, logos), the
//! nearest border pixel (footage that fills the frame, so the borders don't get coloured gaps),
//! or the picture again, tiled or mirrored.
//!
//! *Red / Green / Blue Shift Extra* add to each colour's share of the shift, *Rotate Shift*
//! turns every shift vector (a lens fringe becomes a swirl), *Amount X / Y* scale it each way,
//! *Brightness Warp* pushes the colours along the slopes of the picture's own brightness
//! (glassy edges), and *Spectrum Steps* smears a whole rainbow between red and blue.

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

use majestic_core::color::mix;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider,
};
use majestic_core::color::luma;
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider(
        "offsetDistance",
        "Offset Distance",
        0.0,
        0.0,
        1000.0,
        0.0,
        50.0,
        1,
    ),
    angle("offsetAngle", "Offset Angle", 90.0),
    point("center", "Aberration Center", [0.5, 0.5]),
    slider("fringe", "Fringe Size", 8.0, -500.0, 500.0, -40.0, 40.0, 1),
    slider("falloff", "Edge Falloff", 2.0, 0.25, 6.0, 0.5, 4.0, 2),
    popup(
        "spectrum",
        "Spectrum",
        &["Red / Blue", "Green / Magenta"],
        0,
    ),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("redExtra", "Red Shift Extra %", 0.0, -1000.0, 1000.0, -200.0, 200.0, 0),
    slider("greenExtra", "Green Shift Extra %", 0.0, -1000.0, 1000.0, -200.0, 200.0, 0),
    slider("blueExtra", "Blue Shift Extra %", 0.0, -1000.0, 1000.0, -200.0, 200.0, 0),
    angle("shiftRotate", "Rotate Shift", 0.0),
    slider("amountX", "Amount X %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("amountY", "Amount Y %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("lumaWarp", "Brightness Warp", 0.0, -1000.0, 1000.0, -60.0, 60.0, 1),
    slider("warpSmooth", "Brightness Warp Smoothness", 12.0, 0.5, 500.0, 1.0, 60.0, 1),
    slider("steps", "Spectrum Steps", 1.0, 1.0, 32.0, 1.0, 16.0, 0),
    // The colours of the two ends and the middle of the Spectrum Steps.
    color("spectrumA", "Spectrum Color 1", [1.0, 0.0, 0.0, 1.0]),
    color("spectrumB", "Spectrum Color 2", [0.0, 1.0, 0.0, 1.0]),
    color("spectrumC", "Spectrum Color 3", [0.0, 0.0, 1.0, 1.0]),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.chromasplit",
    name: "M_ChromaSplit",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "RGB channel offset plus radial lens-style chromatic aberration, with sub-pixel, animatable shifts.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// How strongly each of R, G, B moves (+1 = the full shift, −1 = the opposite way).
pub fn channel_weights(spectrum: usize) -> [f64; 3] {
    match spectrum {
        // Green against red and blue together: green / magenta fringes.
        1 => [0.5, -1.0, 0.5],
        // Red one way, blue the other, green stays: red / cyan and blue / yellow fringes.
        _ => [1.0, 0.0, -1.0],
    }
}

/// The unit vector of an angle in EffectCraft's convention: 0° points up, angles turn
/// clockwise (90° = right), with y growing downward on screen.
pub fn direction(deg: f64) -> [f64; 2] {
    let a = deg.to_radians();
    [a.sin(), -a.cos()]
}

/// The lens-aberration shift (buffer pixels) of the pixel centred at `p`: outward from `c`, of
/// length `fringe · (r / r_max)^falloff`.
pub fn radial_shift(p: [f64; 2], c: [f64; 2], r_max: f64, fringe: f64, falloff: f64) -> [f64; 2] {
    let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
    let r = (dx * dx + dy * dy).sqrt();
    if r < 1e-9 || r_max <= 0.0 || fringe == 0.0 {
        return [0.0, 0.0];
    }
    let d = fringe * (r / r_max).powf(falloff);
    [dx / r * d, dy / r * d]
}

/// `t^falloff` for `t` in 0–1 from a table with linear interpolation.
///
/// `powf` is a long software routine in WebAssembly (there is no instruction for it), and the
/// curve is smooth, so 1024 table entries with linear interpolation between them give the
/// shift to within a thousandth of a pixel for a fraction of the cost.
pub struct FalloffCurve {
    table: Vec<f32>,
}

impl FalloffCurve {
    pub const SIZE: usize = 1024;

    pub fn new(falloff: f64) -> FalloffCurve {
        let k = if falloff.is_finite() {
            falloff.clamp(0.25, 6.0)
        } else {
            2.0
        };
        FalloffCurve {
            table: (0..=Self::SIZE)
                .map(|i| (i as f64 / Self::SIZE as f64).powf(k) as f32)
                .collect(),
        }
    }

    pub fn at(&self, t: f32) -> f32 {
        // `fast::clamp` turns not-a-number into 0.
        let x = majestic_core::fast::clamp(t, 0.0, 1.0) * Self::SIZE as f32;
        let i = (x as usize).min(Self::SIZE - 1);
        let f = x - i as f32;
        let (a, b) = (
            self.table.get(i).copied().unwrap_or(0.0),
            self.table.get(i + 1).copied().unwrap_or(1.0),
        );
        a + (b - a) * f
    }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let amount = (p.f("mix") / 100.0) as f32;
    let offset = p.f("offsetDistance") * frame.scale;
    let fringe = p.f("fringe") * frame.scale;
    let num = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        if v.is_finite() { v.clamp(lo, hi) } else { fb }
    };
    let luma_warp = (num("lumaWarp", 0.0, -1000.0, 1000.0) * frame.scale) as f32;
    if amount <= 0.0 || (offset == 0.0 && fringe == 0.0 && luma_warp == 0.0) {
        return Ok(());
    }
    let dir = direction(p.f("offsetAngle"));
    let v = [dir[0] * offset, dir[1] * offset];
    let c = p.point("center", [w as f64, h as f64]);
    let falloff = p.f("falloff");
    let mut weights = channel_weights(p.e("spectrum"));
    for (wt, id) in weights.iter_mut().zip(["redExtra", "greenExtra", "blueExtra"]) {
        *wt += num(id, 0.0, -1000.0, 1000.0) / 100.0;
    }
    let edges = p.e("edges");
    let edge = if edges == 0 { Edge::Transparent } else { Edge::Repeat };
    let wrap = match edges {
        2 => Wrap::Tile,
        3 => Wrap::Reflect,
        _ => Wrap::No,
    };
    let turn = (num("shiftRotate", 0.0, -1e9, 1e9) % 360.0).to_radians();
    let (tsn, tcs) = (turn.sin() as f32, turn.cos() as f32);
    let (ax, ay) = ((num("amountX", 100.0, 0.0, 1000.0) / 100.0) as f32, (num("amountY", 100.0, 0.0, 1000.0) / 100.0) as f32);
    let reshaped = tsn != 0.0 || tcs != 1.0 || ax != 1.0 || ay != 1.0;
    let steps = num("steps", 1.0, 1.0, 32.0).round() as usize;
    // The farthest corner from the centre: the lens shift reaches Fringe Size there.
    let r_max = [
        [0.0, 0.0],
        [w as f64, 0.0],
        [0.0, h as f64],
        [w as f64, h as f64],
    ]
    .iter()
    .map(|q: &[f64; 2]| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt())
    .fold(0.0, f64::max);

    let curve = FalloffCurve::new(falloff);

    // The effect reads neighbours while writing, so it reads from a (padded) copy.
    let src = Padded::of(w, h, frame.pixels, edge);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let (vx, vy) = (v[0] as f32, v[1] as f32);
    let (fr, inv_r_max) = (
        fringe as f32,
        if r_max > 0.0 {
            (1.0 / r_max) as f32
        } else {
            0.0
        },
    );
    let wt = weights.map(|x| x as f32);
    if w == 0 {
        return Ok(());
    }
    // Brightness Warp: the slope of the picture's blurred brightness.
    let lens = (luma_warp != 0.0).then(|| {
        let sigma = num("warpSmooth", 12.0, 0.5, 500.0) * frame.scale;
        let px = &*frame.pixels;
        let mut l: Vec<f32> = majestic_core::par::map(px.len(), |i| luma([px[i][0], px[i][1], px[i][2]]));
        majestic_core::blur::gaussian1(&mut l, w, h, sigma, sigma);
        (l, (sigma * 2.5) as f32)
    });
    // The spectrum: where each step sits between the red, green and blue shifts, and how much
    // it counts in each colour.
    let tints = ["spectrumA", "spectrumB", "spectrumC"].map(|id| p.color(id));
    let spectrum: Vec<(f32, [f32; 3])> = if steps < 3 {
        Vec::new()
    } else {
        let at = |i: usize| {
            let t = i as f32 / (steps - 1) as f32;
            let shift = if t < 0.5 { wt[0] + (wt[1] - wt[0]) * 2.0 * t } else { wt[1] + (wt[2] - wt[1]) * (2.0 * t - 1.0) };
            let share = [(1.0 - 2.0 * t).max(0.0), 1.0 - (2.0 * t - 1.0).abs(), (2.0 * t - 1.0).max(0.0)];
            (shift, [0, 1, 2].map(|c| (0..3).map(|k| share[k] * tints[k][c].clamp(0.0, 100.0)).sum()))
        };
        let mut all: Vec<(f32, [f32; 3])> = (0..steps).map(at).collect();
        for c in 0..3 {
            let sum: f32 = all.iter().map(|s| s.1[c]).sum();
            all.iter_mut().for_each(|s| s.1[c] /= sum.max(1e-6));
        }
        all
    };
    // Nothing but the two shifts: the short loop.
    if lens.is_none() && !reshaped && wrap == Wrap::No && spectrum.is_empty() {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (y, row) in band
                .chunks_exact_mut(w)
                .enumerate()
                .map(|(i, r)| (y0 + i, r))
            {
                let py = y as f32 + 0.5;
                let dy = py - cy;
                for (x, o) in row.iter_mut().enumerate() {
                    let px = x as f32 + 0.5;
                    let dx = px - cx;
                    // The lens shift (see `radial_shift`): along (dx, dy) / r, of length
                    // fringe · (r / r_max)^falloff, with the curve from the table.
                    let r = (dx * dx + dy * dy).sqrt();
                    let u = if r > 1e-6 {
                        fr * curve.at(r * inv_r_max) / r
                    } else {
                        0.0
                    };
                    let (sx, sy) = (vx + dx * u, vy + dy * u);
                    let mut out = [0.0f32; 4];
                    for ch in 0..3 {
                        // Moving channel `ch` by `wt · shift` means reading it at p − wt · shift.
                        let s = src.at(px - wt[ch] * sx, py - wt[ch] * sy);
                        out[ch] = s[ch];
                        out[3] = out[3].max(s[3]);
                    }
                    *o = if amount >= 1.0 {
                        out
                    } else {
                        mix(*o, out, amount)
                    };
                }
            }
        });
        return Ok(());
    }
    let (wf, hf) = (w as f32, h as f32);
    let sample = |x: f32, y: f32| match wrap {
        Wrap::No => src.at(x, y),
        _ => src.at(wrap.fold(x, wf), wrap.fold(y, hf)),
    };
    // More than 16 steps read the nearest pixel: they overlap so much that it does not show, and
    // four reads a step would pass the host's render budget.
    let near = if spectrum.len() > 16 { majestic_core::par::to_vec(frame.pixels) } else { Vec::new() };
    // The pixel at (x, y) under the edge mode (a coordinate left of or above the frame truncates
    // to the first pixel only after the range test).
    let nearest = |x: f32, y: f32| -> [f32; 4] {
        let (x, y) = match wrap {
            Wrap::No if edges == 0 && !(0.0..wf).contains(&x) => return [0.0; 4],
            Wrap::No if edges == 0 && !(0.0..hf).contains(&y) => return [0.0; 4],
            Wrap::No => (x, y),
            _ => (wrap.fold(x, wf), wrap.fold(y, hf)),
        };
        near.get((y as usize).min(h.saturating_sub(1)) * w + (x as usize).min(w - 1)).copied().unwrap_or([0.0; 4])
    };
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let py = y as f32 + 0.5;
            let dy = py - cy;
            for (x, o) in row.iter_mut().enumerate() {
                let px = x as f32 + 0.5;
                let dx = px - cx;
                // The lens shift (see `radial_shift`): along (dx, dy) / r, of length
                // fringe · (r / r_max)^falloff, with the curve from the table.
                let r = (dx * dx + dy * dy).sqrt();
                let u = if r > 1e-6 {
                    fr * curve.at(r * inv_r_max) / r
                } else {
                    0.0
                };
                let (mut sx, mut sy) = (vx + dx * u, vy + dy * u);
                if let Some((l, gain)) = &lens {
                    let at = |x: usize, y: usize| l.get(y.min(h - 1) * w + x.min(w - 1)).copied().unwrap_or(0.0);
                    let gx = (at(x + 1, y) - at(x.saturating_sub(1), y)) * 0.5 * gain;
                    let gy = (at(x, y + 1) - at(x, y.saturating_sub(1))) * 0.5 * gain;
                    sx += gx.clamp(-1.0, 1.0) * luma_warp;
                    sy += gy.clamp(-1.0, 1.0) * luma_warp;
                }
                if reshaped {
                    (sx, sy) = ((sx * tcs - sy * tsn) * ax, (sx * tsn + sy * tcs) * ay);
                }
                let mut out = [0.0f32; 4];
                if spectrum.is_empty() {
                    for ch in 0..3 {
                        // Moving channel `ch` by `wt · shift` means reading it at p − wt · shift.
                        let s = sample(px - wt[ch] * sx, py - wt[ch] * sy);
                        out[ch] = s[ch];
                        out[3] = out[3].max(s[3]);
                    }
                } else if !near.is_empty() {
                    for (k, share) in &spectrum {
                        let s = nearest(px - k * sx, py - k * sy);
                        out[0] += s[0] * share[0];
                        out[1] += s[1] * share[1];
                        out[2] += s[2] * share[2];
                        out[3] = majestic_core::fast::max(out[3], s[3]);
                    }
                } else {
                    for (k, share) in &spectrum {
                        let s = sample(px - k * sx, py - k * sy);
                        for ch in 0..3 {
                            out[ch] += s[ch] * share[ch];
                        }
                        out[3] = out[3].max(s[3]);
                    }
                }
                *o = if amount >= 1.0 {
                    out
                } else {
                    mix(*o, out, amount)
                };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
