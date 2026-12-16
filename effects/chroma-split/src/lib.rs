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
//! *Edges* chooses what lies outside the frame: transparent (text, shapes, logos) or the
//! nearest border pixel (footage that fills the frame, so the borders don't get coloured gaps).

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
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, point, popup, slider,
};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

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
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels"], 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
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
    if amount <= 0.0 || (offset == 0.0 && fringe == 0.0) {
        return Ok(());
    }
    let dir = direction(p.f("offsetAngle"));
    let v = [dir[0] * offset, dir[1] * offset];
    let c = p.point("center", [w as f64, h as f64]);
    let falloff = p.f("falloff");
    let weights = channel_weights(p.e("spectrum"));
    let edge = if p.e("edges") == 1 {
        Edge::Repeat
    } else {
        Edge::Transparent
    };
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
    let src = Padded::new(&Image::from_pixels(w, h, frame.pixels), edge);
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
    Ok(())
}

#[cfg(test)]
mod tests;
