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
//! *Ray Twist* turns the rays as they run out (a turn per sample composes across passes like
//! the scale does), *Dark Rays Color* colours the shadows, *Edge Thickness* sets how wide the
//! outlines that cast are, and *Ray Source Only* shows what casts.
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

use majestic_core::fast::Fraction as _;
use majestic_core::color::{Blend, Brightness, blend, light_alpha, luma, soft_threshold, unpremultiply};
use majestic_core::fast::atan2_turns;
use majestic_core::finish::{ADD_FIRST, LIGHT};
use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, join, point, popup, slider,
};
use majestic_core::pyramid::{down2_map, up2_row};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

const OWN: &[ParamDef] = &[
    point("source", "Source Point", [0.5, 0.5]),
    slider("length", "Ray Length", 50.0, 0.0, 99.0, 0.0, 95.0, 1),
    slider("intensity", "Intensity", 3.0, 0.0, 50.0, 0.0, 8.0, 2),
    color("color", "Ray Color", [1.0, 1.0, 1.0, 1.0]),
    popup(
        "from",
        "Rays From",
        &["Bright Areas", "Layer Shape (Alpha)", "Whole Image", "Edges"],
        0,
    ),
    slider("threshold", "Threshold", 50.0, 0.0, 400.0, 0.0, 100.0, 1),
    slider("decay", "Decay", 40.0, 0.0, 100.0, 0.0, 100.0, 1),
    popup("blend", "Blend Mode", ADD_FIRST, 0),
    popup("output", "Output", &["Composite", "Rays Only", "Ray Source Only"], 0),
    popup("mode", "Rays", &["Light", "Dark"], 0),
    slider("shimmer", "Shimmer %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("shimmerFreq", "Shimmer Frequency", 40.0, 0.1, 1000.0, 1.0, 200.0, 1),
    slider("shimmerSpeed", "Shimmer Speed", 0.0, -100.0, 100.0, 0.0, 5.0, 2),
    slider("shimmerSeed", "Shimmer Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("lengthRed", "Length Red %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("lengthGreen", "Length Green %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("lengthBlue", "Length Blue %", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
    slider("reverse", "Reverse Rays %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("outerBright", "Bias Outer Bright %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("blurRays", "Blur Rays", 0.0, 0.0, 1000.0, 0.0, 100.0, 1),
    slider("chroma", "Use Source Color %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("shadowColor", "Dark Rays Color", [0.0, 0.0, 0.0, 1.0]),
    slider("blurX", "Blur Rays Across %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("blurY", "Blur Rays Down %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("shimmerShift", "Shimmer Turn", 0.0),
    angle("twist", "Ray Twist", 0.0),
    slider("edgeThick", "Edge Thickness", 2.0, 0.5, 200.0, 1.0, 40.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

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
/// `gain` (1 or less) makes up for a preview's pixels being further apart than half the thickness.
pub fn edge_source(src: &[[f32; 4]], w: usize, h: usize, thr: f32, d: usize, gain: f32) -> Vec<[f32; 4]> {
    let lum = |p: [f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] + 0.5 * p[3];
    let at = |x: usize, y: usize| src.get(y * w + x).copied().map_or(0.0, lum);
    let mut out = vec![[0.0f32; 4]; w * h];
    majestic_core::par::each(&mut out, |i, o| {
        let (x, y) = (i % w, i / w);
        let (xl, xr, yu, yd) = (x.saturating_sub(d), (x + d).min(w - 1), y.saturating_sub(d), (y + d).min(h - 1));
        let (gx, gy) = (at(xr, y) - at(xl, y), at(x, yd) - at(x, yu));
        let g = ((gx * gx + gy * gy).sqrt() * gain - thr * 0.5).max(0.0) * 1.5;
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
/// Each step also turns by `turn` radians about `c` (rotations add up across passes just as
/// the scales multiply, so the rays spiral).
pub fn gather_pass(img: &Image, c: [f64; 2], ratio: f64, gamma: [f64; 3], turn: f64) -> Image {
    // One weight for all three colours (the usual case) is a good deal less work per sample.
    let same = gamma[0] == gamma[1] && gamma[1] == gamma[2];
    match (same, turn != 0.0) {
        (true, false) => gather::<true, false>(img, c, ratio, gamma, 0.0),
        (false, false) => gather::<false, false>(img, c, ratio, gamma, 0.0),
        (true, true) => gather::<true, true>(img, c, ratio, gamma, turn),
        (false, true) => gather::<false, true>(img, c, ratio, gamma, turn),
    }
}

fn gather<const SAME: bool, const TURN: bool>(img: &Image, c: [f64; 2], ratio: f64, gamma: [f64; 3], turn: f64) -> Image {
    let mut f = [1.0f64; TAPS];
    for k in 1..TAPS {
        f[k] = f[k - 1] * ratio;
    }
    // Reversed rays (ratio over 1) fade the same way as they go on.
    let raw = f.map(|x| gamma.map(|g| x.min(1.0 / x).powf(g)));
    let total: [f64; 3] = std::array::from_fn(|c| raw.iter().map(|r| r[c]).sum());
    let w: [[f32; 3]; TAPS] = raw.map(|r| std::array::from_fn(|c| (r[c] / total[c]) as f32));
    // Scale times rotation of each tap.
    let rot: [[f32; 2]; TAPS] = std::array::from_fn(|k| {
        let (sin, cos) = (turn * k as f64).sin_cos();
        [(f[k] * cos) as f32, (f[k] * sin) as f32]
    });
    let f = f.map(|x| x as f32);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let src = Padded::new(img, Edge::Transparent);
    let mut out = Image::new(img.width, img.height);
    if img.width == 0 {
        return out;
    }
    // Every sample lies between its pixel and the source point. With the source point inside
    // the frame they all do, and the sampler can skip its range checks.
    let inside = !TURN && ratio <= 1.0 && src.inside(cx, cy);
    majestic_core::par::rows(&mut out.data, img.width, |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(img.width)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let dy = y as f32 + 0.5 - cy;
            if inside && SAME {
                // The usual case: the first sample is the pixel itself, and each other one runs
                // along a level line of its own.
                let own = &img.data[y * img.width..][..img.width];
                let lines: [_; TAPS] = std::array::from_fn(|k| src.level_line(cy + dy * f[k], w[k][0]));
                for (x, (o, p)) in row.iter_mut().zip(own).enumerate() {
                    let dx = x as f32 + 0.5 - cx;
                    let mut acc = [p[0] * w[0][0], p[1] * w[0][0], p[2] * w[0][0]];
                    for k in 1..TAPS {
                        let s = lines[k].rgb(cx + dx * f[k]);
                        acc[0] += s[0];
                        acc[1] += s[1];
                        acc[2] += s[2];
                    }
                    *o = [acc[0], acc[1], acc[2], 0.0];
                }
                continue;
            }
            for (x, o) in row.iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - cx;
                // Only the colour is gathered: the rays' coverage is worked out from it at the end.
                let mut acc = [0.0f32; 4];
                for k in 0..TAPS {
                    let (sx, sy) = if TURN {
                        (cx + dx * rot[k][0] - dy * rot[k][1], cy + dx * rot[k][1] + dy * rot[k][0])
                    } else {
                        (cx + dx * f[k], cy + dy * f[k])
                    };
                    let s = if inside {
                        src.at_inside(sx, sy)
                    } else {
                        src.at(sx, sy)
                    };
                    if SAME {
                        let v = w[k][0];
                        acc[0] += s[0] * v;
                        acc[1] += s[1] * v;
                        acc[2] += s[2] * v;
                    } else {
                        acc[0] += s[0] * w[k][0];
                        acc[1] += s[1] * w[k][1];
                        acc[2] += s[2] * w[k][2];
                    }
                }
                *o = acc;
            }
        }
    });
    out
}

/// How the rays run.
#[derive(Clone, Copy, Debug)]
pub struct Beam {
    /// 0–0.99 of the way back to the source point.
    pub length: f64,
    /// 0–1: how much they fade along their length.
    pub decay: f64,
    /// How long red, green and blue look, relative to `length`.
    pub rgb: [f64; 3],
    /// 0–1: the far end brighter, up to the near end's own light.
    pub outer: f64,
    /// Towards the source point instead of away from it.
    pub reverse: bool,
    /// Radians the rays turn over their length.
    pub twist: f64,
}

/// The rays of `source` from point `c` (buffer pixels), `length` and `decay` 0–1.
pub fn rays(source: Image, c: [f64; 2], length: f64, decay: f64) -> Image {
    beams(source, c, Beam { length, decay, rgb: [1.0; 3], outer: 0.0, reverse: false, twist: 0.0 })
}

/// The rays of `source` from point `c`.
pub fn beams(source: Image, c: [f64; 2], b: Beam) -> Image {
    // The rays run as far as the longest colour; the shorter ones fade out before that.
    let longest = b.rgb.iter().fold(1.0f64, |m, v| m.max(*v)).min(2.0);
    let length = (b.length * longest).min(b.length.max(0.99));
    let decay = b.decay;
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
    // A colour's length is how soon it fades: half as long, the same fade over half the way.
    let far = 1.0 - length;
    let gamma = b.rgb.map(|l| {
        let l = l / longest;
        let end = 1.0 - (length * l.clamp(0.0, 1.0)).min(0.99);
        // What is left at the end of a shortened colour: 5 %, on top of the set decay.
        let short = if l < 1.0 && far < 1.0 { (0.05f64.ln() / end.min(1.0 - 1e-3).ln()) * (1.0 - l) } else { 0.0 };
        (decay_gamma(length, decay) / l.max(0.01) + short) * (1.0 - b.outer.clamp(0.0, 1.0)) - b.outer.clamp(0.0, 1.0)
    });
    let mut img = source;
    let mut ratio = if b.reverse { 1.0 / q } else { q };
    let mut turn = if b.twist.is_finite() { b.twist / (n - 1.0) } else { 0.0 };
    for _ in 0..m {
        img = gather_pass(&img, c, ratio, gamma, turn);
        ratio = ratio.powi(TAPS as i32);
        turn *= TAPS as f64;
    }
    img
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("mode") == 1 || p.e("output") == 2 {
        return draw(frame, p, time); // shadows (or a view of what casts) aren't light to combine
    }
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

/// Steps of the shimmer around the circle.
const RING: usize = 4096;

/// How bright the beams are around the source point: smooth noise, about `freq` beams to the
/// circle, joined up at the ends.
fn shimmer_ring(freq: f64, drift: f64, seed: u32) -> Vec<f32> {
    let n = Gradient::new(0x5417 ^ seed);
    let r = (freq / std::f64::consts::TAU) as f32;
    (0..RING)
        .map(|i| {
            let t = (i as f64 / RING as f64 * std::f64::consts::TAU).sin_cos();
            n.fbm(t.1 as f32 * r, t.0 as f32 * r, drift as f32, 2.0, 0.5)
        })
        .collect()
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let intensity = p.f("intensity") as f32;
    let length = p.f("length") / 100.0;
    let only = p.e("output") == 1;
    let view = p.e("output") == 2;
    if !only && !view && (intensity <= 0.0 || length <= 0.0) {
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
    let half = w.min(h) >= WORK_MIN_SIZE && !view;
    // Half the thickness each way, in buffer pixels.
    let reach = ((p.f("edgeThick") * frame.scale / 2.0).round().clamp(1.0, 100.0)) as usize;
    let gain = if frame.scale < 1.0 { (p.f("edgeThick") * frame.scale / 2.0).clamp(0.0, 1.0) as f32 } else { 1.0 };
    let dark = p.e("mode") == 1;
    let chroma = (p.f("chroma") / 100.0) as f32;
    let cast = |px: [f32; 4]| {
        // (With Edges the outlines cast the shadows, as they cast the light.)
        let px = if dark && from != 3 {
            // Dark rays: the picture's darkness casts them.
            let a = px[3];
            [(a - px[0]).max(0.0), (a - px[1]).max(0.0), (a - px[2]).max(0.0), a]
        } else {
            px
        };
        let mut o = if from == 3 { px } else { source_px(px, from, thr) };
        if chroma != 1.0 {
            let l = luma([o[0], o[1], o[2]]);
            for v in o.iter_mut().take(3) {
                *v = (l + (*v - l) * chroma).max(0.0);
            }
        }
        o
    };
    // The usual case casts the picture's own light, with nothing to change on the way.
    let plain = !dark && chroma == 1.0;
    let mut source = match (from == 3, half) {
        (false, true) if plain => down2_map(frame.pixels, w, h, |px| source_px(px, from, thr)),
        (true, true) => down2_map(&edge_source(frame.pixels, w, h, thr, reach, gain), w, h, cast),
        (true, false) => {
            let mut e = edge_source(frame.pixels, w, h, thr, reach, gain);
            majestic_core::par::each(&mut e, |_, px| *px = cast(*px));
            Image { width: w, height: h, data: e }
        }
        (false, true) => down2_map(frame.pixels, w, h, cast),
        (false, false) => {
            let mut e = majestic_core::par::to_vec(frame.pixels);
            majestic_core::par::each(&mut e, |_, px| *px = cast(*px));
            Image { width: w, height: h, data: e }
        }
    };
    if view {
        majestic_core::par::copy(frame.pixels, &source.data);
        return Ok(());
    }
    // Half-resolution coordinates are full-resolution ones halved.
    let c = if half { [c[0] / 2.0, c[1] / 2.0] } else { c };
    let shimmer = (p.f("shimmer") / 100.0) as f32;
    if shimmer > 0.0 {
        let ring = shimmer_ring(p.f("shimmerFreq"), time * p.f("shimmerSpeed"), p.f("shimmerSeed") as u32);
        let (cx, cy, sw) = (c[0] as f32, c[1] as f32, source.width);
        // In frame pixels, so a preview at half resolution fades over the same distance.
        let fade = (frame.scale as f32 * if half { 4.0 } else { 8.0 }).max(1.0);
        let shift = (p.f("shimmerShift") / 360.0).fraction() as f32;
        majestic_core::par::each(&mut source.data, |i, o| {
            if o[0].max(o[1]).max(o[2]) <= 0.0 {
                return;
            }
            let (dx, dy) = ((i % sw) as f32 + 0.5 - cx, (i / sw) as f32 + 0.5 - cy);
            let t = (atan2_turns(dy, dx) - shift).fraction() * RING as f32;
            let (k, f) = (t as usize % RING, t.fract());
            let n = ring[k] + (ring[(k + 1) % RING] - ring[k]) * f;
            // At the point itself every direction meets: no beams there.
            let near = ((dx * dx + dy * dy) / (fade * fade)).min(1.0);
            let g = (1.0 + shimmer * 2.0 * n * near).max(0.0);
            for v in o.iter_mut().take(3) {
                *v *= g;
            }
        });
    }
    let beam = Beam {
        length,
        decay,
        rgb: ["lengthRed", "lengthGreen", "lengthBlue"].map(|id| p.f(id) / 100.0),
        outer: p.f("outerBright") / 100.0,
        reverse: false,
        twist: p.f("twist").to_radians(),
    };
    let reverse = (p.f("reverse") / 100.0) as f32;
    let back = (reverse > 0.0).then(|| beams(source.clone(), c, Beam { reverse: true, ..beam }));
    let mut r = beams(source, c, beam);
    if let Some(b) = back {
        majestic_core::par::each(&mut r.data, |i, o| {
            for ch in 0..3 {
                o[ch] += b.data[i][ch] * reverse;
            }
        });
    }
    let soft = p.f("blurRays") * frame.scale / if half { 6.0 } else { 3.0 };
    if soft > 0.1 {
        majestic_core::blur::gaussian(&mut r, soft * p.f("blurX") / 100.0, soft * p.f("blurY") / 100.0);
    }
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
    let shadow = p.color("shadowColor");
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
            if !only && !dark && mode == Blend::Add {
                for (o, g) in row.iter_mut().zip(&line) {
                    let rgb = [g[0] * k[0], g[1] * k[1], g[2] * k[2]];
                    *o = blend(*o, [rgb[0], rgb[1], rgb[2], light_alpha(rgb)], Blend::Add);
                }
                continue;
            }
            for (o, g) in row.iter_mut().zip(&line) {
                let rgb = [g[0] * k[0], g[1] * k[1], g[2] * k[2]];
                let light = [rgb[0], rgb[1], rgb[2], light_alpha(rgb)];
                *o = if only {
                    light
                } else if dark {
                    // Shadows: the darkness takes that share of the picture away.
                    [0, 1, 2, 3].map(|i| {
                        if i == 3 {
                            return o[3];
                        }
                        let a = rgb[i].clamp(0.0, 1.0);
                        o[i] * (1.0 - a) + shadow[i] * a * o[3]
                    })
                } else {
                    blend(*o, light, mode)
                };
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
