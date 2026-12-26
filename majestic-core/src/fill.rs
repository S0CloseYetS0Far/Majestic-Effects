//! Laying generated colour (gradients, textures) over a layer.
//!
//! Generators compute a **straight** (not premultiplied) RGBA colour for every pixel and hand it
//! to [`composite`], which combines it with the layer's own pixel according to the *Composite*
//! popup ([`COMPOSITE_OPTIONS`]) and *Opacity*:
//!
//! * **Replace**: the generated colour replaces the layer, alpha included, so a generator on a
//!   solid (or any layer) fills the whole buffer.
//! * **Fill Layer Shape**: the generated colour inside the layer's alpha: a gradient-filled
//!   title, for example. Coverage is the layer alpha times the generated alpha.
//! * **Multiply / Screen / Overlay**: the standard separable blend modes of the W3C
//!   *Compositing and Blending* specification, applied to the layer's straight colour `s` with
//!   the generated colour `g`:
//!   * Multiply `s·g` (darkens; white leaves the picture unchanged),
//!   * Screen `s + g − s·g` (lightens; black leaves it unchanged),
//!   * Overlay: Multiply (doubled) where `s < ½`, Screen (doubled) above, so contrast grows
//!     while mid-grey `g` leaves the picture unchanged.
//!
//!   The generated alpha is the blend's strength and the layer keeps its own alpha, so
//!   transparent areas stay transparent.
//!
//! *Opacity* finally mixes the result with the untouched pixel.

use crate::Px;
use crate::color::unpremultiply;
use crate::fast;
use crate::noise::{hash2, unit};

/// The options of a *Composite* popup drawn with [`combine`]: [`COMPOSITE_OPTIONS`], then Add
/// and Difference.
pub const MODES: &[&str] = &["Replace", "Fill Layer Shape", "Multiply", "Screen", "Overlay", "Add", "Difference"];

/// The generated colour `g` over the layer's pixel `o` by option `mode` of [`MODES`]. `under`
/// dims (or brightens) the layer in the modes that show it.
#[inline(always)]
pub fn combine(o: Px, g: Px, mode: usize, opacity: f32, under: f32) -> Px {
    let o = if under != 1.0 && mode >= 2 { [o[0] * under, o[1] * under, o[2] * under, o[3]] } else { o };
    if mode < 5 {
        return composite(o, g, Composite::from_index(mode), opacity);
    }
    let a = o[3];
    if a <= 0.0 {
        return o;
    }
    let s = crate::color::unpremultiply(o);
    let k = crate::fast::clamp(g[3], 0.0, 1.0) * crate::fast::clamp(opacity, 0.0, 1.0);
    let mut out = o;
    for c in 0..3 {
        let r = if mode == 5 { s[c] + g[c] } else { (s[c] - g[c]).abs() };
        out[c] = (s[c] + (r - s[c]) * k) * a;
    }
    out
}

/// The *Composite* popup's options, in [`Composite`] order.
pub const COMPOSITE_OPTIONS: &[&str] = &[
    "Replace",
    "Fill Layer Shape",
    "Multiply",
    "Screen",
    "Overlay",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Composite {
    Replace,
    FillShape,
    Multiply,
    Screen,
    Overlay,
}

impl Composite {
    /// From the popup index (anything unknown is Replace).
    pub fn from_index(i: usize) -> Composite {
        match i {
            1 => Composite::FillShape,
            2 => Composite::Multiply,
            3 => Composite::Screen,
            4 => Composite::Overlay,
            _ => Composite::Replace,
        }
    }
}

/// The layer pixel `o` (premultiplied) combined with generated straight colour `g` by `mode`,
/// then mixed with `o` by `opacity` (0–1).
#[inline(always)]
pub fn composite(o: Px, g: [f32; 4], mode: Composite, opacity: f32) -> Px {
    let ga = fast::clamp(g[3], 0.0, 1.0);
    let out = match mode {
        Composite::Replace => [g[0] * ga, g[1] * ga, g[2] * ga, ga],
        Composite::FillShape => {
            let a = ga * o[3];
            [g[0] * a, g[1] * a, g[2] * a, a]
        }
        _ => {
            let a = o[3];
            if a <= 0.0 {
                return o;
            }
            let s = unpremultiply(o);
            let f = |s: f32, g: f32| -> f32 {
                let r = match mode {
                    Composite::Multiply => s * g,
                    Composite::Screen => s + g - s * g,
                    _ => {
                        if s < 0.5 {
                            2.0 * s * g
                        } else {
                            1.0 - 2.0 * (1.0 - s) * (1.0 - g)
                        }
                    }
                };
                // The generated alpha says how strongly to blend.
                (s + (r - s) * ga) * a
            };
            [f(s[0], g[0]), f(s[1], g[1]), f(s[2], g[2]), a]
        }
    };
    if opacity >= 1.0 {
        return out;
    }
    let t = fast::clamp(opacity, 0.0, 1.0);
    [
        o[0] + (out[0] - o[0]) * t,
        o[1] + (out[1] - o[1]) * t,
        o[2] + (out[2] - o[2]) * t,
        o[3] + (out[3] - o[3]) * t,
    ]
}

/// Triangular dither noise for pixel (`x`, `y`) in −1…1: the sum of two independent uniform
/// values minus 1, the standard "TPDF" dither. Added to a smooth gradient at about one 8-bit
/// step (`1/255`) before EffectCraft quantises to 8 bpc, it turns visible bands into fine,
/// even grain, and its error is independent of the signal (unlike plain uniform dither).
#[inline(always)]
pub fn tpdf(x: u32, y: u32, seed: u32) -> f32 {
    let h = hash2(x, y, seed);
    // Two independent 16-bit halves of one hash.
    unit(h & 0xffff_0000) + unit(h << 16) - 1.0
}

/// One 8-bit step.
pub const LSB_8: f32 = 1.0 / 255.0;

/// The grid step (pixels, 1–4) a smooth generated field can be evaluated at: its finest detail
/// is `feature_px` across, and five or more samples across that are indistinguishable from
/// every pixel once interpolated.
pub fn grid_step(feature_px: f32) -> usize {
    if feature_px.is_finite() { ((feature_px / 5.0).floor() as usize).clamp(1, 4) } else { 1 }
}

/// `f` (a colour at buffer point (x, y), pixel centres at +0.5) for every pixel of a `w × h`
/// buffer, evaluated every `step` pixels each way and interpolated bilinearly between (step 1:
/// every pixel exactly). Smooth generators (clouds, noise textures) use it to do a fraction of
/// the work.
pub fn coarse_field(w: usize, h: usize, step: usize, f: impl Fn(f32, f32) -> [f32; 4] + Sync) -> Vec<[f32; 4]> {
    let step = step.max(1);
    let mut out = vec![[0.0f32; 4]; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    if step == 1 {
        crate::par::rows(&mut out, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                *o = f((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
            }
        });
        return out;
    }
    let (gw, gh) = (w / step + 2, h / step + 2);
    let mut grid = vec![[0.0f32; 4]; gw * gh];
    crate::par::rows(&mut grid, gw, |j0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            *o = f(((i % gw) * step) as f32 + 0.5, ((j0 + i / gw) * step) as f32 + 0.5);
        }
    });
    let inv = 1.0 / step as f32;
    crate::par::rows(&mut out, w, |y0, band| {
        // The two grid rows around, mixed; then `step` pixels from each value to the next.
        let mut line = vec![[0.0f32; 4]; gw];
        for (i, row) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + i;
            let ty = (y % step) as f32 * inv;
            let (above, below) = grid[y / step * gw..].split_at(gw);
            for ((o, a), b) in line.iter_mut().zip(above).zip(below) {
                *o = [0, 1, 2, 3].map(|c| a[c] * (1.0 - ty) + b[c] * ty);
            }
            for (few, two) in row.chunks_mut(step).zip(line.windows(2)) {
                let (a, b) = (two[0], two[1]);
                for (k, o) in few.iter_mut().enumerate() {
                    let tx = k as f32 * inv;
                    let sx = 1.0 - tx;
                    *o = [a[0] * sx + b[0] * tx, a[1] * sx + b[1] * tx, a[2] * sx + b[2] * tx, a[3] * sx + b[3] * tx];
                }
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_and_fill_shape() {
        let o = [0.2, 0.1, 0.0, 0.5];
        let g = [1.0, 0.5, 0.0, 1.0];
        assert_eq!(
            composite(o, g, Composite::Replace, 1.0),
            [1.0, 0.5, 0.0, 1.0]
        );
        assert_eq!(
            composite(o, g, Composite::FillShape, 1.0),
            [0.5, 0.25, 0.0, 0.5]
        );
        // Half-transparent generated colour.
        assert_eq!(
            composite(o, [1.0, 1.0, 1.0, 0.5], Composite::Replace, 1.0),
            [0.5, 0.5, 0.5, 0.5]
        );
        // Opacity 0 changes nothing, ½ is halfway.
        assert_eq!(composite(o, g, Composite::Replace, 0.0), o);
        let h = composite(o, g, Composite::Replace, 0.5);
        assert!((h[0] - 0.6).abs() < 1e-6 && (h[3] - 0.75).abs() < 1e-6);
    }

    #[test]
    fn blend_modes_follow_the_w3c_formulas_and_keep_alpha() {
        let o = [0.2, 0.4, 0.8, 0.5]; // straight 0.4, 0.8, 1.6 (over-range in 32 bpc)
        let g = [0.5, 0.5, 0.5, 1.0];
        let m = composite(o, g, Composite::Multiply, 1.0);
        assert!((m[0] - 0.1).abs() < 1e-6 && m[3] == 0.5);
        let s = composite(o, g, Composite::Screen, 1.0);
        assert!((s[0] - (0.4 + 0.5 - 0.2) * 0.5).abs() < 1e-6);
        // Overlay with mid-grey is the identity.
        let v = composite(o, g, Composite::Overlay, 1.0);
        for i in 0..4 {
            assert!((v[i] - o[i]).abs() < 1e-6, "{v:?}");
        }
        // Transparent pixels stay transparent, and generated alpha 0 changes nothing.
        assert_eq!(
            composite([0.0; 4], [1.0; 4], Composite::Screen, 1.0),
            [0.0; 4]
        );
        let z = composite(o, [0.0, 0.0, 0.0, 0.0], Composite::Multiply, 1.0);
        for i in 0..4 {
            assert!((z[i] - o[i]).abs() < 1e-6);
        }
    }

    #[test]
    fn dither_is_triangular_with_zero_mean() {
        let n = 200_000u32;
        let (mut sum, mut sq, mut inner) = (0.0f64, 0.0f64, 0u32);
        for i in 0..n {
            let v = tpdf(i % 1000, i / 1000, 7);
            assert!((-1.0..=1.0).contains(&v));
            sum += v as f64;
            sq += (v * v) as f64;
            if v.abs() < 0.5 {
                inner += 1;
            }
        }
        let mean = sum / n as f64;
        // Triangular on −1…1: variance 1/6, and 75 % of values within ±½.
        assert!(mean.abs() < 0.01, "{mean}");
        assert!((sq / n as f64 - 1.0 / 6.0).abs() < 0.01);
        assert!((inner as f64 / n as f64 - 0.75).abs() < 0.01);
    }

    #[test]
    fn coarse_fields_are_exact_at_step_1_and_interpolate_a_linear_field_exactly() {
        let f = |x: f32, y: f32| [x * 0.01, y * 0.02 + 0.1, 0.5, 1.0];
        let a = coarse_field(37, 23, 1, f);
        assert!(a.iter().enumerate().all(|(i, p)| *p == f((i % 37) as f32 + 0.5, (i / 37) as f32 + 0.5)));
        // A linear field is interpolated exactly at any step.
        let b = coarse_field(37, 23, 4, f);
        let worst = a.iter().zip(&b).flat_map(|(p, q)| (0..4).map(move |c| (p[c] - q[c]).abs())).fold(0.0f32, f32::max);
        assert!(worst < 1e-5, "{worst}");
        assert_eq!(grid_step(3.0), 1);
        assert_eq!(grid_step(100.0), 4);
    }
}
