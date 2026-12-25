//! # M_LightRays
//!
//! Light rays ("god rays") streaming away from a point, as when light shines through and
//! around an object in haze: bright parts of the picture are smeared along lines that run away
//! from *Source Point*.
//!
//! ## How it works
//!
//! 1. **Ray source.** What casts rays: the bright parts of the picture (a soft-knee threshold,
//!    as in M_BloomGlow), the layer's shape (its alpha, so a logo radiates its outline), or the
//!    whole image.
//! 2. **Radial smear.** For each pixel `p`, average the ray source along the segment from `p`
//!    back towards the source point `c`:
//!
//!    ```text
//!    rays(p) = Σ_n w_n · S(c + (p − c) · f_n) / Σ_n w_n,   f_n from 1 down to 1 − Length
//!    ```
//!
//!    A sample at factor `f` sits on the line from `c` to `p`, a fraction `f` of the way. So a
//!    bright pixel at `q` lights every pixel `p` farther out on the same line, up to
//!    `|q − c| / (1 − Length)` from `c`: a streak pointing away from the source.
//!
//!    Done directly, a long streak needs one sample per pixel of its length (hundreds per
//!    pixel). Instead it is done in **passes of 4 samples** whose scale factors multiply: pass
//!    `j` samples at `f = q^(4^j · k)`, `k = 0..3`. Sampling the previous pass's result at
//!    `f_b` after it sampled at `f_a` reads the source at `f_a · f_b`, so after `m` passes every
//!    `q^n`, `n = 0 … 4^m − 1`, has been read exactly once: `4^m` samples for `4m` reads per
//!    pixel. Six passes give 4096 samples, smooth rays across a 4K frame, for 24 reads.
//! 3. **Decay.** Each sample is weighted `w = f^γ`. Weights of this form multiply across
//!    passes like the factors do (`f_a^γ · f_b^γ = (f_a f_b)^γ`), so each pass can normalise
//!    its own 4 weights and the total is still normalised. `γ` is chosen so the weight at the
//!    far end of a ray is `1 − 0.99 · Decay`: 0 % gives even, long rays, 100 % rays that fade
//!    out quickly.
//! 4. **Colour and composite.** The rays are multiplied by *Ray Color* and *Intensity* and laid
//!    over the picture with Add or Screen, or output alone (*Rays Only*).
//!
//! ## Bounds
//!
//! As with every WebAssembly plug-in in EffectCraft 0.24, rays are drawn inside the layer's
//! buffer. Text and shape layers have a composition-sized buffer, so rays fill the frame. For
//! footage and solids, put M_LightRays on an **adjustment layer** above them.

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

use majestic_core::color::{Blend, Brightness, blend, light_alpha, soft_threshold, unpremultiply};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider,
};
use majestic_core::pyramid::{down2_map, up2_row};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    point("source", "Source Point", [0.5, 0.5]),
    slider("length", "Ray Length", 50.0, 0.0, 99.0, 0.0, 95.0, 1),
    slider("intensity", "Intensity", 2.0, 0.0, 50.0, 0.0, 8.0, 2),
    color("color", "Ray Color", [1.0, 0.86, 0.62, 1.0]),
    popup(
        "from",
        "Rays From",
        &["Bright Areas", "Layer Shape (Alpha)", "Whole Image", "Edges"],
        0,
    ),
    slider("threshold", "Threshold", 50.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("decay", "Decay", 40.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("blend", "Blend Mode", &["Add", "Screen"], 0),
    popup("output", "Output", &["Composite", "Rays Only"], 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lightrays",
    name: "M_LightRays",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Light rays streaming away from a point, cast by the bright areas, the shape or the whole layer, with decay, colour and Add/Screen.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Frames at least this many pixels on their shorter side work out the rays at half
/// resolution. WebAssembly plug-ins run in an interpreter; this keeps a 1080p frame to about
/// half a second while the rays (smooth along their length, and blurred across it by the
/// bilinear sampling anyway) look the same.
pub const WORK_MIN_SIZE: usize = 32;

/// Samples per pass.
pub const TAPS: usize = 4;
/// Most passes (4^6 = 4096 samples along a ray).
pub const MAX_PASSES: usize = 6;

/// How many passes give rays of `reach` pixels about one sample per pixel: the smallest `m`
/// with `4^m ≥ reach`, between 1 and [`MAX_PASSES`].
pub fn passes_for(reach: f64) -> usize {
    let mut m = 1;
    let mut n = TAPS as f64;
    while n < reach && m < MAX_PASSES {
        m += 1;
        n *= TAPS as f64;
    }
    m
}

/// The decay exponent `γ`: the weight `f^γ` at the ray's far end (`f = 1 − length`) is
/// `1 − 0.99 · decay` (both 0–1).
pub fn decay_gamma(length: f64, decay: f64) -> f64 {
    let end = 1.0 - length.clamp(0.0, 0.99);
    let target = 1.0 - 0.99 * decay.clamp(0.0, 1.0);
    if end >= 1.0 - 1e-9 || target >= 1.0 {
        0.0
    } else {
        target.ln() / end.ln()
    }
}

/// What of pixel `p` casts rays, as premultiplied light (`from` = the Rays From index).
#[inline(always)]
pub fn source_px(p: [f32; 4], from: usize, thr: f32) -> [f32; 4] {
    let a = p[3];
    if a <= 0.0 {
        return [0.0; 4];
    }
    match from {
        // The layer's coverage, as white light.
        1 => [a, a, a, a],
        // Everything, in its own colours.
        2 => p,
        // The bright parts, with a soft knee of 20 % of the threshold.
        _ => {
            let c = unpremultiply(p);
            let k = soft_threshold(Brightness::MaxChannel.of(c), thr, thr.max(0.05) * 0.2);
            [c[0] * k * a, c[1] * k * a, c[2] * k * a, a * k.min(1.0)]
        }
    }
}

/// The edges of a frame as ray sources: each pixel's colour times its brightness (and alpha)
/// gradient, central differences, scaled so a hard 0 → 1 edge gives 1; *Threshold* is the
/// gradient below which nothing is cast (Edges, 1.20.0).
pub fn edge_source(src: &[[f32; 4]], w: usize, h: usize, thr: f32) -> Vec<[f32; 4]> {
    let lum = |p: [f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] + 0.5 * p[3];
    let at = |x: usize, y: usize| src.get(y * w + x).copied().map_or(0.0, lum);
    let mut out = vec![[0.0f32; 4]; w * h];
    majestic_core::par::each(&mut out, |i, o| {
        let (x, y) = (i % w, i / w);
        let (xl, xr, yu, yd) = (x.saturating_sub(1), (x + 1).min(w - 1), y.saturating_sub(1), (y + 1).min(h - 1));
        let (gx, gy) = (at(xr, y) - at(xl, y), at(x, yd) - at(x, yu));
        let g = ((gx * gx + gy * gy).sqrt() - thr * 0.5).max(0.0) * 1.5;
        let p = src[i];
        let c = if p[3] > 1e-6 { unpremultiply(p) } else { [1.0; 3] };
        *o = [c[0] * g, c[1] * g, c[2] * g, g.min(1.0)];
    });
    out
}

/// The ray source of a whole frame (see [`source_px`]).
pub fn ray_source(src: &[[f32; 4]], width: usize, height: usize, from: usize, thr: f32) -> Image {
    let mut out = Image::new(width, height);
    majestic_core::par::rows(&mut out.data, width.max(1), |y0, band| {
        for (o, p) in band.iter_mut().zip(&src[y0 * width..]) {
            *o = source_px(*p, from, thr);
        }
    });
    out
}

/// One gather pass: every pixel becomes the weighted average of `img` at the `TAPS` points
/// `c + (p − c) · ratio^k`, `k = 0 … TAPS − 1`, with weights `(ratio^k)^gamma`.
pub fn gather_pass(img: &Image, c: [f64; 2], ratio: f64, gamma: f64) -> Image {
    let mut f = [1.0f64; TAPS];
    let mut w = [1.0f64; TAPS];
    for k in 1..TAPS {
        f[k] = f[k - 1] * ratio;
        w[k] = f[k].powf(gamma);
    }
    let total: f64 = w.iter().sum();
    let w = w.map(|x| (x / total) as f32);
    let f = f.map(|x| x as f32);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let src = Padded::new(img, Edge::Transparent);
    let mut out = Image::new(img.width, img.height);
    if img.width == 0 {
        return out;
    }
    // Every sample lies between its pixel and the source point. With the source point inside
    // the frame they all do, and the sampler can skip its range checks.
    let inside = src.inside(cx, cy);
    majestic_core::par::rows(&mut out.data, img.width, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(img.width)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let dy = y as f32 + 0.5 - cy;
            for (x, o) in row.iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - cx;
                // Only the colour is gathered: the rays' coverage is worked out from it at the end.
                let mut acc = [0.0f32; 4];
                for k in 0..TAPS {
                    let (sx, sy) = (cx + dx * f[k], cy + dy * f[k]);
                    let s = if inside {
                        src.at_inside(sx, sy)
                    } else {
                        src.at(sx, sy)
                    };
                    for ch in 0..3 {
                        acc[ch] += s[ch] * w[k];
                    }
                }
                *o = acc;
            }
        }
    });
    out
}

/// The rays of `source` from point `c` (buffer pixels), `length` and `decay` 0–1.
pub fn rays(source: Image, c: [f64; 2], length: f64, decay: f64) -> Image {
    let (w, h) = (source.width as f64, source.height as f64);
    if !(c[0].is_finite() && c[1].is_finite()) {
        return Image::new(source.width, source.height);
    }
    let length = length.clamp(0.0, 0.99);
    // The longest ray: from the source to the farthest corner, times Length.
    let r_max = [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]]
        .iter()
        .map(|q: &[f64; 2]| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt())
        .fold(0.0, f64::max);
    let m = passes_for(r_max * length);
    let n = (TAPS as f64).powi(m as i32);
    // q^(n − 1) = 1 − length: the last of the n samples sits at the ray's far end.
    let q = (1.0 - length).powf(1.0 / (n - 1.0));
    let gamma = decay_gamma(length, decay);
    let mut img = source;
    let mut ratio = q;
    for _ in 0..m {
        img = gather_pass(&img, c, ratio, gamma);
        ratio = ratio.powi(TAPS as i32);
    }
    img
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let intensity = p.f("intensity") as f32;
    let length = p.f("length") / 100.0;
    let only = p.e("output") == 1;
    if !only && (intensity <= 0.0 || length <= 0.0) {
        return Ok(());
    }
    let c = p.point("source", [w as f64, h as f64]);
    let thr = (p.f("threshold") / 100.0) as f32;
    let from = p.e("from");
    let decay = p.f("decay") / 100.0;
    // Rays are soft along their length and a few pixels wide at least, so they are worked out
    // at half resolution (a quarter of the pixels) and scaled back up; see `WORK_MIN_SIZE`. The
    // ray source is computed inside the 2 × 2 averaging and the upsampling is done row by row
    // inside the compositing loop, so no extra full-resolution image is ever made.
    let half = w.min(h) >= WORK_MIN_SIZE;
    let r = if from == 3 {
        let e = edge_source(frame.pixels, w, h, thr);
        if half {
            rays(down2_map(&e, w, h, |px| px), [c[0] / 2.0, c[1] / 2.0], length, decay)
        } else {
            rays(Image { width: w, height: h, data: e }, c, length, decay)
        }
    } else if half {
        let small = down2_map(frame.pixels, w, h, |px| source_px(px, from, thr));
        // Half-resolution coordinates are full-resolution ones halved.
        rays(small, [c[0] / 2.0, c[1] / 2.0], length, decay)
    } else {
        rays(ray_source(frame.pixels, w, h, from, thr), c, length, decay)
    };
    let tint = p.color("color");
    let k = [
        tint[0] * intensity,
        tint[1] * intensity,
        tint[2] * intensity,
    ];
    let mode = if p.e("blend") == 1 {
        Blend::Screen
    } else {
        Blend::Add
    };
    majestic_core::par::rows(frame.pixels, w.max(1), |y0, band| {
        let mut line = vec![[0.0f32; 4]; w];
        let mut scratch = Vec::with_capacity(r.width);
        for (y, row) in band
            .chunks_exact_mut(w.max(1))
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            if half {
                up2_row(&r, y, &mut line, &mut scratch);
            } else if let Some(src) = r.data.get(y * w..y * w + w) {
                line.copy_from_slice(src);
            }
            for (o, g) in row.iter_mut().zip(&line) {
                let rgb = [g[0] * k[0], g[1] * k[1], g[2] * k[2]];
                let light = [rgb[0], rgb[1], rgb[2], light_alpha(rgb)];
                *o = if only { light } else { blend(*o, light, mode) };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
