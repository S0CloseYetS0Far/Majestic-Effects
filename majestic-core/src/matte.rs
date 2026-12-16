//! Matte refining: shrink or grow a matte, soften its edge, jitter it with noise, blur it.
//!
//! The matte is blurred by a Gaussian of σ, which turns a hard edge into the normal curve
//! `Φ(d/σ)` of the signed distance `d` (inside positive). Thresholding that at `Φ(−grow/σ)` puts
//! the new edge `grow` pixels further out (negative grow: further in), and a linear ramp of
//! *softness* pixels across the threshold (its slope there is `φ(grow/σ)/σ`) gives the new edge
//! its width. Straight edges move exactly; corners round off by about σ. Noise moves the edge
//! in and out by up to *noise* pixels.

use crate::noise::Gradient;
use crate::{Image, Px, blur, fill};

/// What to do to a matte. Distances in buffer pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Refine {
    /// Moves the edge out (positive) or in (negative).
    pub grow: f32,
    /// The width of the new edge.
    pub softness: f32,
    /// A Gaussian blur (σ) of the result.
    pub post_blur: f32,
    /// How far noise moves the edge in and out.
    pub noise: f32,
    /// The size of the noise's features.
    pub noise_size: f32,
    /// The noise's position in time (animates it).
    pub noise_z: f32,
    pub seed: u32,
}

/// The standard normal cumulative distribution (Abramowitz & Stegun 7.1.26, error < 2e-7).
pub fn phi_cdf(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let erf = 1.0 - poly * (-z * z).exp();
    if x >= 0.0 { 0.5 * (1.0 + erf) } else { 0.5 * (1.0 - erf) }
}

/// The refined matte of `img` (its alpha channel is the matte), and the image blurred by the
/// σ used, when it was blurred: premultiplied colour spread past the old edge, which the caller
/// can unpremultiply to colour a grown edge.
pub fn refine(img: &Image, r: &Refine) -> (Vec<f32>, Option<Image>) {
    let (w, h) = (img.width, img.height);
    let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
    let (grow, soft, noise) = (ok(r.grow), ok(r.softness).max(0.0), ok(r.noise).max(0.0));
    let mut blurred = None;
    let mut m: Vec<f32> = if grow.abs() < 0.01 && soft <= 0.01 && noise <= 0.01 {
        img.data.iter().map(|p| p[3]).collect()
    } else {
        let sigma = (grow.abs() * 0.5).max(soft * 0.5).max(noise * 0.5).max(0.7);
        let mut b = img.clone();
        blur::gaussian(&mut b, f64::from(sigma), f64::from(sigma));
        let thr = phi_cdf(f64::from(-grow / sigma)) as f32;
        let g = f64::from(grow / sigma);
        let slope = ((-0.5 * g * g).exp() / (2.0 * std::f64::consts::PI).sqrt()) as f32 / sigma;
        let slope = slope.max(1e-7);
        let inv = 1.0 / (slope * soft.max(0.5));
        let field = (noise > 0.01).then(|| {
            let size = ok(r.noise_size).max(2.0);
            let grad = Gradient::new(r.seed);
            fill::coarse_field(w, h, fill::grid_step(size), |x, y| {
                let n = grad.fbm(x / size, y / size, ok(r.noise_z), 3.0, 0.5) * 1.6;
                [n.clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
            })
        });
        let out = b
            .data
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let n = field.as_ref().and_then(|f| f.get(i)).map_or(0.0, |f| f[0] * noise * slope);
                crate::fast::clamp(0.5 + (p[3] - thr + n) * inv, 0.0, 1.0)
            })
            .collect();
        blurred = Some(b);
        out
    };
    let post = ok(r.post_blur);
    if post > 0.05 {
        let mut t = Image::new(w, h);
        for (o, v) in t.data.iter_mut().zip(&m) {
            o[3] = *v;
        }
        blur::gaussian(&mut t, f64::from(post), f64::from(post));
        for (v, o) in m.iter_mut().zip(&t.data) {
            *v = o[3].clamp(0.0, 1.0);
        }
    }
    (m, blurred)
}

/// The straight colour of pixel `i`: from `src` where it is solid enough, else from the
/// blurred copy (colour spread outward), else black.
pub fn colour(src: &[Px], blurred: Option<&Image>, i: usize) -> [f32; 3] {
    let p = src.get(i).copied().unwrap_or([0.0; 4]);
    if p[3] > 0.05 {
        return [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
    }
    if let Some(b) = blurred.and_then(|b| b.data.get(i)) {
        if b[3] > 1e-4 {
            return [b[0] / b[3], b[1] / b[3], b[2] / b[3]];
        }
    }
    if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Image {
        let mut img = Image::new(60, 20);
        for y in 0..20 {
            for x in 20..40 {
                img.data[y * 60 + x] = [1.0; 4];
            }
        }
        img
    }

    /// The first x (from the left, row 10) where the matte passes 0.5.
    fn edge(m: &[f32]) -> usize {
        (0..60).find(|x| m[10 * 60 + x] >= 0.5).unwrap()
    }

    #[test]
    fn grow_and_shrink_move_the_edge_by_that_many_pixels() {
        assert!((phi_cdf(0.0) - 0.5).abs() < 1e-7 && (phi_cdf(1.0) - 0.841_344_7).abs() < 1e-6);
        let (same, _) = refine(&square(), &Refine::default());
        assert_eq!(edge(&same), 20);
        let (g, b) = refine(&square(), &Refine { grow: 5.0, softness: 1.0, ..Refine::default() });
        assert!((14..=15).contains(&edge(&g)), "{}", edge(&g));
        assert!(b.is_some());
        let (s, _) = refine(&square(), &Refine { grow: -5.0, softness: 1.0, ..Refine::default() });
        assert!((24..=25).contains(&edge(&s)), "{}", edge(&s));
        // Softness widens the ramp.
        let (soft, _) = refine(&square(), &Refine { softness: 10.0, ..Refine::default() });
        assert!(soft[10 * 60 + 17] > 0.1 && soft[10 * 60 + 17] < 0.5);
    }

    #[test]
    fn noise_and_post_blur_change_the_edge() {
        let (n, _) = refine(&square(), &Refine { noise: 6.0, noise_size: 8.0, softness: 1.0, ..Refine::default() });
        let edges: Vec<usize> = (0..20).map(|y| (0..60).find(|x| n[y * 60 + x] >= 0.5).unwrap_or(60)).collect();
        assert!(edges.iter().min() != edges.iter().max(), "{edges:?}");
        let (p, _) = refine(&square(), &Refine { post_blur: 4.0, ..Refine::default() });
        assert!(p[10 * 60 + 18] > 0.05 && p[10 * 60 + 18] < 0.5);
    }
}
