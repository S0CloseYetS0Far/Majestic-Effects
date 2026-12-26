//! # M_EmulsionGrain
//!
//! (1.20.0) *Red / Green / Blue Amount* and *Size* set each channel's grain on its own, like the
//! three emulsion layers of colour film (the blue layer's grain is usually the coarsest).
//!
//! Film grain: fine random texture over the picture, strongest in the midtones like the
//! silver grains of photographic film, renewed every frame.
//!
//! ## How it works
//!
//! 1. **White noise.** Every pixel gets four independent, approximately Gaussian random numbers
//!    (mean 0, spread 1; [`majestic_core::noise::gauss`]) from a hash of its position, the
//!    *Random Seed* and, with *Every Frame* animation, the frame's time. One is shared by all
//!    three channels (mono grain), the others are one per channel (colour grain).
//! 2. **Grain size.** Grains bigger than a pixel are made by blurring the noise with a
//!    Gaussian of σ = 0.42 × *Grain Size* (so a grain's half-height width is about its size).
//!    Blurring averages neighbouring random numbers, which lowers their spread: by the square
//!    root of the sum of the squared kernel weights, `sqrt(Σ k²)`. The blurred noise is divided
//!    by exactly that (measured on the blur kernel itself), so the grain keeps the same
//!    strength at any size. Grains smaller than a pixel (as at Half resolution) can't be
//!    drawn; a pixel then averages several, so the noise is weakened in proportion instead.
//! 3. **Colour.** *Color Grain* blends mono and per-channel noise,
//!    `n_c = ((1 − k)·mono + k·chan_c) / sqrt((1 − k)² + k²)`; the division keeps the spread
//!    at 1 for every blend of the two independent noises.
//! 4. **Tonal response.** Film grain shows most in the midtones. The grain's strength follows
//!    a smooth curve through *Shadows* at black, 100 % at mid-grey and *Highlights* at white
//!    (the parabola through those three points, by Lagrange interpolation), measured on the
//!    pixel's luminance.
//!    *Midtones* sets the strength in the middle and *Midtone Position* (with a move for each
//!    channel) where the middle is. *Octaves* adds coarser grain under the fine, *Grain Tint*
//!    colours it, *Hold Frames* keeps each grain for several frames.
//! 5. **Apply.** `c' = c + σ · response(L) · n_c` on the straight (un-premultiplied) colour,
//!    with σ = *Amount* × 0.1, never below 0. Transparent pixels stay transparent.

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

use majestic_core::blur;
use majestic_core::color::{luma, unpremultiply};
use majestic_core::noise::{gauss, hash2, hash32};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount", 30.0, 0.0, 300.0, 0.0, 100.0, 1),
    // Layer pixels.
    slider("size", "Grain Size", 1.2, 0.1, 50.0, 0.3, 6.0, 2),
    slider("color", "Color Grain", 40.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("shadows", "Shadows", 60.0, 0.0, 200.0, 0.0, 150.0, 1),
    slider("highlights", "Highlights", 40.0, 0.0, 200.0, 0.0, 150.0, 1),
    popup("animate", "Animation", &["Every Frame", "Still"], 0),
    slider("seed", "Random Seed", 0.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    // 1.20.0: per-channel grain, as film's three emulsion layers differ.
    slider("redAmount", "Red Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("greenAmount", "Green Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("blueAmount", "Blue Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("redSize", "Red Size %", 100.0, 10.0, 400.0, 25.0, 300.0, 0),
    slider("greenSize", "Green Size %", 100.0, 10.0, 400.0, 25.0, 300.0, 0),
    slider("blueSize", "Blue Size %", 100.0, 10.0, 400.0, 25.0, 300.0, 0),
    slider("mids", "Midtones", 100.0, 0.0, 200.0, 0.0, 150.0, 1),
    slider("midPos", "Midtone Position %", 50.0, 1.0, 99.0, 5.0, 95.0, 1),
    slider("redMidPos", "Red Midtone Move %", 0.0, -100.0, 100.0, -40.0, 40.0, 1),
    slider("greenMidPos", "Green Midtone Move %", 0.0, -100.0, 100.0, -40.0, 40.0, 1),
    slider("blueMidPos", "Blue Midtone Move %", 0.0, -100.0, 100.0, -40.0, 40.0, 1),
    slider("octaves", "Octaves", 1.0, 1.0, 6.0, 1.0, 4.0, 0),
    color("tint", "Grain Tint", [1.0, 1.0, 1.0, 1.0]),
    slider("hold", "Hold Frames", 1.0, 1.0, 1000.0, 1.0, 12.0, 0),
    // The black-and-white grain's own size and octaves.
    slider("monoSize", "Mono Size %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("monoOctaves", "Mono Octaves (0 = same)", 0.0, 0.0, 6.0, 0.0, 4.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.emulsiongrain",
    name: "M_EmulsionGrain",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Film grain with size, colour and shadow/midtone/highlight response, renewed every frame or held still.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Grain strength (standard deviation, 0–1 colour units) at 100 % Amount, midtones.
pub const SIGMA_AT_100: f32 = 0.1;

/// The blur σ for grains of `size` buffer pixels.
pub fn blur_sigma(size: f64) -> f64 {
    0.42 * size
}

/// How much blurring by `sigma` (with [`blur::gaussian`]) lowers the spread of white noise:
/// `sqrt(Σ k²)` over its 2-D kernel. The kernel is separable, so that is the 1-D sum squared;
/// the 1-D kernel is measured by blurring a single bright pixel.
pub fn noise_gain(sigma: f64) -> f64 {
    if !(sigma.is_finite() && sigma > 0.0) {
        return 1.0;
    }
    let half = (blur::reach(sigma).ceil() as usize + 4).min(4096);
    let n = 2 * half + 1;
    let mut line = Image::new(n, 1);
    if let Some(p) = line.data.get_mut(half) {
        *p = [1.0; 4];
    }
    blur::gaussian(&mut line, sigma, 0.0);
    let e1: f64 = line.data.iter().map(|p| (p[0] as f64).powi(2)).sum();
    // 2-D: (Σ k_i²)², so the spread falls by its square root, e1.
    e1.max(1e-12)
}

/// The grain strength curve through (0, `shadows`), (½, 1), (1, `highlights`), for luminance
/// `l` (clamped to 0–1, so over-range highlights use the Highlights value). Never negative.
pub fn response(l: f32, shadows: f32, highlights: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    // Lagrange basis polynomials for the nodes 0, ½, 1.
    let b0 = (2.0 * l - 1.0) * (l - 1.0);
    let bm = -4.0 * l * (l - 1.0);
    let b1 = l * (2.0 * l - 1.0);
    (shadows * b0 + bm + highlights * b1).max(0.0)
}

/// [`response`] with the midtone strength `mids` at luminance `pos`.
pub fn response_at(l: f32, shadows: f32, mids: f32, highlights: f32, pos: f32) -> f32 {
    let mut l = l.clamp(0.0, 1.0);
    if pos != 0.5 {
        // Bend the scale so that `pos` reads as the middle.
        l = if l < pos { l * 0.5 / pos } else { 0.5 + (l - pos) * 0.5 / (1.0 - pos) };
    }
    if mids == 1.0 {
        return response(l, shadows, highlights);
    }
    let b0 = (2.0 * l - 1.0) * (l - 1.0);
    let bm = -4.0 * l * (l - 1.0);
    let b1 = l * (2.0 * l - 1.0);
    (shadows * b0 + mids * bm + highlights * b1).max(0.0)
}

/// [`grain`] with `octaves` of it, each twice the size and half as strong, at the same spread.
fn octave_grain(w: usize, h: usize, size: f64, seed: u32, octaves: usize) -> Image {
    let mut out = grain(w, h, size, seed);
    let mut power = 1.0f32;
    for k in 1..octaves {
        let amp = 0.5f32.powi(k as i32);
        let coarse = grain(w, h, size * f64::from(1u32 << k), seed ^ hash32(k as u32));
        majestic_core::par::each(&mut out.data, |i, o| {
            for c in 0..4 {
                o[c] += coarse.data[i][c] * amp;
            }
        });
        power += amp * amp;
    }
    if power > 1.0 {
        let k = 1.0 / power.sqrt();
        majestic_core::par::each(&mut out.data, |_, o| *o = o.map(|v| v * k));
    }
    out
}

/// The seed of one frame: the Random Seed, and with animation the time in milliseconds (so
/// each frame of any frame rate gets its own grain, and re-rendering a frame gives the same).
pub fn frame_seed(seed: f64, time: f64, animate: bool) -> u32 {
    let s = if seed.is_finite() {
        seed.round().clamp(0.0, 4e9) as u32
    } else {
        0
    };
    let t = if animate && time.is_finite() {
        (time * 1000.0).round().clamp(-2e9, 2e9) as i64 as u32
    } else {
        0
    };
    hash32(s.wrapping_mul(0x9e37_79b9) ^ hash32(t))
}

/// The noise image: per pixel `[chan_r, chan_g, chan_b, mono]`, each with spread ~1 after
/// the grain-size blur.
///
/// Grains of 8 px and more are made on a smaller copy (4 to 8 of its pixels a grain) and
/// enlarged, which costs far less and keeps the blur's margin small.
pub fn grain(w: usize, h: usize, size: f64, seed: u32) -> Image {
    // NaN gives 1.
    let f = ((size / 4.0).floor() as usize).clamp(1, 1 << 20);
    if f < 2 || w == 0 || h == 0 {
        return grain_direct(w, h, size, seed);
    }
    let small = grain_direct(w.div_ceil(f) + 2, h.div_ceil(f) + 2, size / f as f64, seed);
    // Interpolating between neighbours (correlation rho) lowers the spread; give it back.
    let s = blur_sigma(size / f as f64);
    let rho = (-1.0 / (4.0 * s * s)).exp() as f32;
    let gain = 1.0 / (2.0 / 3.0 + rho / 3.0);
    let step = 1.0 / f as f32;
    let mut out = Image::new(w, h);
    majestic_core::par::rows(&mut out.data, w, |y0, band| {
        // The two small rows around, mixed; then along them.
        let mut line = vec![[0.0f32; 4]; small.width];
        for (i, row) in band.chunks_exact_mut(w).enumerate() {
            let v = ((y0 + i) as f32 + 0.5) * step + 0.5;
            let iy = v as usize;
            let ty = v - iy as f32;
            let (above, below) = small.data[iy * small.width..].split_at(small.width);
            for ((o, a), b) in line.iter_mut().zip(above).zip(below) {
                *o = [0, 1, 2, 3].map(|k| (a[k] + (b[k] - a[k]) * ty) * gain);
            }
            for (x, o) in row.iter_mut().enumerate() {
                let u = (x as f32 + 0.5) * step + 0.5;
                let ix = u as usize;
                let tx = u - ix as f32;
                if let Some([a, b]) = line.get(ix..ix + 2) {
                    *o = [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * tx);
                }
            }
        }
    });
    out
}

/// The noise is made a little larger than the frame and cropped after blurring, so the
/// blur's edges (where it would average in nothing) fall outside: the grain is as strong at
/// the frame's borders as in its middle.
fn grain_direct(w: usize, h: usize, size: f64, seed: u32) -> Image {
    let blurred = size >= 1.0;
    let s = blur_sigma(size);
    let m = if blurred {
        blur::reach(s).ceil() as usize + 2
    } else {
        0
    };
    let (pw, ph) = (w + 2 * m, h + 2 * m);
    let mut img = Image::new(pw, ph);
    majestic_core::par::rows(&mut img.data, pw, |y0, band| {
        for (i, p) in band.iter_mut().enumerate() {
            // Hash the frame position (x − m, y − m), so a pixel's noise doesn't depend on the
            // margin.
            let (x, y) = ((i % pw.max(1)) as u32, (y0 + i / pw.max(1)) as u32);
            let base = hash2(x.wrapping_sub(m as u32), y.wrapping_sub(m as u32), seed);
            *p = [
                gauss(hash32(base ^ 0x68e3_1da4)),
                gauss(hash32(base ^ 0xb529_7a4d)),
                gauss(hash32(base ^ 0x1b56_c4e9)),
                gauss(base),
            ];
        }
    });
    // Grains a pixel or larger: blur and restore the spread. Smaller ones: a pixel averages
    // about 1/size² of them, which lowers the spread by the factor `size`.
    let gain = if blurred {
        blur::gaussian(&mut img, s, s);
        1.0 / noise_gain(s)
    } else {
        size.max(0.0)
    } as f32;
    let mut out = Image::new(w, h);
    majestic_core::par::rows(&mut out.data, w.max(1), |y0, band| {
        for (y, row) in band
            .chunks_exact_mut(w.max(1))
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            let Some(src) = img.data.get((y + m) * pw + m..(y + m) * pw + m + w) else {
                continue;
            };
            for (o, p) in row.iter_mut().zip(src) {
                *o = [p[0] * gain, p[1] * gain, p[2] * gain, p[3] * gain];
            }
        }
    });
    out
}

/// A percentage of up to 1000 as a factor; 1 if not a number.
fn pc_wide(v: f64) -> f32 {
    if v.is_finite() { (v.clamp(10.0, 1000.0) / 100.0) as f32 } else { 1.0 }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let sigma = (p.f("amount") / 100.0) as f32 * SIGMA_AT_100;
    if sigma <= 0.0 || w == 0 || h == 0 {
        return Ok(());
    }
    // Hold Frames: the time of the first frame of the group (24 a second).
    let hold = p.f("hold").round().clamp(1.0, 1000.0);
    let time = if hold > 1.0 && time.is_finite() { (time * 24.0 / hold + 1e-6).floor() * hold / 24.0 } else { time };
    let seed = frame_seed(p.f("seed"), time, p.e("animate") == 0);
    let octaves = p.f("octaves").round().clamp(1.0, 6.0) as usize;
    let mut noise = octave_grain(w, h, p.f("size") * frame.scale, seed, octaves);
    // Per channel: the colour grain of each channel at its own size (film's blue layer is
    // typically the coarsest), and each channel's amount.
    let pc = |id: &str| {
        let v = p.f(id);
        if v.is_finite() { (v.clamp(0.0, 400.0) / 100.0) as f32 } else { 1.0 }
    };
    let amt = [pc("redAmount"), pc("greenAmount"), pc("blueAmount")];
    let sizes = [pc("redSize"), pc("greenSize"), pc("blueSize")];
    // A field of its own replaces its channel of the shared one at once: five whole pictures of
    // grain would not fit a plug-in's memory at 4K.
    let mut own = |c: usize, img: Image| majestic_core::par::each(&mut noise.data, |i, n| n[c] = img.data[i][c]);
    for (c, k) in sizes.iter().enumerate() {
        if (k - 1.0).abs() > 1e-3 {
            own(c, octave_grain(w, h, p.f("size") * frame.scale * f64::from(k.max(0.1)), seed ^ (0x51 + c as u32), octaves));
        }
    }
    let mono_size = pc_wide(p.f("monoSize"));
    let mono_octaves = match p.f("monoOctaves").round().clamp(0.0, 6.0) as usize {
        0 => octaves,
        n => n,
    };
    if (mono_size - 1.0).abs() > 1e-3 || mono_octaves != octaves {
        own(3, octave_grain(w, h, p.f("size") * frame.scale * f64::from(mono_size), seed, mono_octaves));
    }
    let k = (p.f("color") / 100.0) as f32;
    let norm = 1.0 / ((1.0 - k) * (1.0 - k) + k * k).sqrt();
    let (wm, wc) = ((1.0 - k) * norm, k * norm);
    let (sh, hi) = (
        (p.f("shadows") / 100.0) as f32,
        (p.f("highlights") / 100.0) as f32,
    );
    let mids = (p.f("mids") / 100.0) as f32;
    let middle = p.f("midPos");
    let pos = ["redMidPos", "greenMidPos", "blueMidPos"].map(|id| ((middle + p.f(id)) / 100.0).clamp(0.01, 0.99) as f32);
    let same = pos[0] == pos[1] && pos[1] == pos[2];
    let tint = p.color("tint");
    let amt = [0, 1, 2].map(|c| amt[c] * tint[c].clamp(0.0, 100.0));
    let n = Noise { field: &noise, amt, wm, wc };
    if same && mids == 1.0 && pos[0] == 0.5 {
        apply(frame, &n, |l| [sigma * response(l, sh, hi); 3]);
    } else {
        apply(frame, &n, |l| [0, 1, 2].map(|k| sigma * response_at(l, sh, mids, hi, pos[k])));
    }
    Ok(())
}

/// The grain field (one per colour and the shared one) and how much of each a channel takes.
struct Noise<'a> {
    field: &'a Image,
    amt: [f32; 3],
    wm: f32,
    wc: f32,
}

/// Adds the grain, `strength` of it per channel at each brightness.
fn apply(frame: &mut Frame, grain: &Noise, strength: impl Fn(f32) -> [f32; 3] + Sync) {
    let Noise { field: noise, amt, wm, wc } = *grain;
    let w = frame.width;
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let noise_rows = noise.data.get(y0 * w..).unwrap_or_default();
        for (o, n) in band.iter_mut().zip(noise_rows) {
            let a = o[3];
            if a <= 0.0 {
                continue;
            }
            let c = unpremultiply(*o);
            let s = strength(luma(c));
            let mono = n[3] * wm;
            let out = [
                (c[0] + s[0] * amt[0] * (mono + n[0] * wc)).max(0.0),
                (c[1] + s[1] * amt[1] * (mono + n[1] * wc)).max(0.0),
                (c[2] + s[2] * amt[2] * (mono + n[2] * wc)).max(0.0),
            ];
            *o = [out[0] * a, out[1] * a, out[2] * a, a];
        }
    });
}


#[cfg(test)]
mod tests;
