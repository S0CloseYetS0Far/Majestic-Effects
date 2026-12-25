//! Multi-size glows on a resolution pyramid, shared by M_BloomGlow and M_NeonEdges.
//!
//! A glow here is a light image blurred at several sizes (each layer's σ doubles) and summed
//! with weights: a tight core plus a wide haze, as real lens glows have. Wide blurs are done on
//! the [`crate::pyramid`] level where they are still about a pixel wide, so a 300 px glow costs
//! about the same as a 30 px one.

use crate::Image;
use crate::params::{ParamDef, Params, slider};

/// The σ (buffer pixels) of each blur layer, tightest first: the widest has σ = radius / 3 so
/// that its visible reach (3σ) is the Radius, and each tighter one halves it.
pub fn layer_sigmas(radius_px: f64, layers: usize) -> Vec<f64> {
    let n = layers.clamp(1, 6);
    let widest = radius_px.max(0.0) / 3.0;
    (0..n)
        .map(|k| widest / f64::from(1u32 << (n - 1 - k)))
        .collect()
}

/// The weight of each blur layer, tightest first: layer `k` weighs `s^k` with `s` = Wide Halo
/// Strength / 100. The tight core always weighs 1, 100 % gives every wider layer the same
/// weight, lower values fade the wide haze and higher ones make it dominate.
///
/// The weights are deliberately *not* normalised to sum to 1: a blur spreads a layer's light
/// over a larger area, so it is already dimmer per pixel the wider it is. Normalising on top of
/// that would make every extra layer thin out the core.
pub fn layer_weights(layers: usize, strength: f64) -> Vec<f64> {
    let n = layers.clamp(1, 6);
    let s = if strength.is_finite() {
        strength.clamp(0.0, 2.0)
    } else {
        0.0
    };
    (0..n).map(|k| s.powi(k as i32)).collect()
}

/// The least blur (variance, in pixels² of the level) a layer still gets on its pyramid level,
/// on top of what the resampling adds. Half a pixel² keeps the scaled-down glow smooth.
pub const MIN_LEVEL_VARIANCE: f64 = 0.5;

/// The pyramid level a blur of `sigma` (full-resolution pixels) is computed at: the smallest
/// image on which the blur, after the resampling blur is taken off, is still at least
/// [`MIN_LEVEL_VARIANCE`] wide. That is level 1 from σ ≈ 1.7 px, 2 from 3.5, 3 from 7.1,
/// 4 from 14.3: each level up halves the image.
pub fn level_for(sigma: f64) -> u32 {
    if !sigma.is_finite() {
        return 0;
    }
    let mut l = 0u32;
    while l < 16 {
        let next = l + 1;
        let s = sigma / f64::from(1u32 << next);
        if s * s < crate::pyramid::resample_variance(next) + MIN_LEVEL_VARIANCE {
            break;
        }
        l = next;
    }
    l
}

/// The pyramid levels of the blur layers, never so deep that the image is under 4 pixels.
pub fn levels(sigmas: &[f64], width: usize, height: usize) -> Vec<u32> {
    let mut max_level = 0u32;
    while max_level < 16 && (width >> (max_level + 1)) >= 4 && (height >> (max_level + 1)) >= 4 {
        max_level += 1;
    }
    sigmas
        .iter()
        .map(|s| level_for(*s).min(max_level))
        .collect()
}

/// The sum of the bright pass blurred by each of `sigmas` (full-resolution pixels) times its
/// weight. `base` is the bright pass at pyramid level `base_level` (0 = full resolution; no
/// layer may be on a lower level), and so is the result.
///
/// Each blur is computed on the **pyramid** level where it is still about a pixel wide
/// ([`level_for`], [`crate::pyramid`]): the bright pass is halved in size `l` times,
/// blurred there by what is left of σ once the resampling blur is taken off,
/// `σ_l = sqrt(σ² / 4^l − resample_variance(l))`, and scaled back up. A 1080p frame with the
/// default 80 px radius then blurs images of 960 × 540 and smaller only. The layers are summed
/// on the way up: going from level `l` to `l − 1`, the sum so far is upsampled and the layers of
/// level `l − 1` are added.
pub fn glow(
    base: Image,
    base_level: u32,
    sigmas: &[f64],
    weights: &[f64],
    levels: &[u32],
) -> Image {
    let weights = weights.iter().map(|w| [*w as f32; 3]).collect();
    Plan { sigmas: sigmas.to_vec(), weights, levels: levels.to_vec(), stretch: [1.0, 1.0] }.glow(base, base_level)
}

/// The width controls of a glow, with the usual warm core and blue haze as defaults.
pub const WIDTHS: &[ParamDef] = &[
    slider("widthX", "Width X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthY", "Width Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthRed", "Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthGreen", "Width Green %", 120.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthBlue", "Width Blue %", 140.0, 0.0, 1000.0, 0.0, 300.0, 0),
];

/// A glow whose red, green and blue spread differently, and further one way than the other.
///
/// The colours don't need blurs of their own. The layers' σ double, so a colour `w` times as
/// wide lies between two of them, and mixing those two (by variance) gives it. A few more
/// weights, and at most a few more (cheap, wide) layers, do what three glows would.
#[derive(Clone, Debug)]
pub struct Plan {
    sigmas: Vec<f64>,
    weights: Vec<[f32; 3]>,
    levels: Vec<u32>,
    stretch: [f64; 2],
}

impl Plan {
    /// For a `w × h` frame: layers `sigmas` (each twice the one before) with `weights`,
    /// red, green and blue `rgb` times as wide, and `stretch` times as wide across and down.
    pub fn new(sigmas: &[f64], weights: &[f64], rgb: [f64; 3], stretch: [f64; 2], w: usize, h: usize) -> Plan {
        let stretch = stretch.map(|v| if v.is_finite() { v.max(0.0) } else { 1.0 });
        let mut layers: Vec<(f64, [f32; 3])> = vec![];
        let mut add = |sigma: f64, c: usize, wt: f64| {
            if wt <= 0.0 {
                return;
            }
            match layers.iter_mut().find(|l| (l.0 - sigma).abs() <= sigma * 1e-6) {
                Some(l) => l.1[c] += wt as f32,
                None => {
                    let mut rgb = [0.0; 3];
                    rgb[c] = wt as f32;
                    layers.push((sigma, rgb));
                }
            }
        };
        for (s, wt) in sigmas.iter().zip(weights) {
            for (c, width) in rgb.iter().enumerate() {
                let width = if width.is_finite() { width.max(0.0) } else { 1.0 };
                if *s <= 0.0 || width < 0.01 {
                    add(0.0, c, *wt);
                    continue;
                }
                // The layers below and above σ·width, on the grid of doublings.
                let below = (width.log2() + 1e-9).floor();
                let lo = s * below.exp2();
                let t = ((s * width / lo).powi(2) - 1.0) / 3.0;
                let t = if t < 1e-6 { 0.0 } else { t };
                add(lo, c, wt * (1.0 - t));
                add(lo * 2.0, c, wt * t);
            }
        }
        layers.sort_by(|a, b| a.0.total_cmp(&b.0));
        let least = stretch[0].min(stretch[1]);
        let narrow: Vec<f64> = layers.iter().map(|l| l.0 * least).collect();
        Plan {
            levels: levels(&narrow, w, h),
            sigmas: layers.iter().map(|l| l.0).collect(),
            weights: layers.iter().map(|l| l.1).collect(),
            stretch,
        }
    }

    /// [`Plan::new`] with the [`WIDTHS`] controls.
    pub fn with_widths(sigmas: &[f64], weights: &[f64], p: &Params, w: usize, h: usize) -> Plan {
        let v = |id: &str| p.f(id) / 100.0;
        Plan::new(sigmas, weights, [v("widthRed"), v("widthGreen"), v("widthBlue")], [v("widthX"), v("widthY")], w, h)
    }

    /// 1 when every layer is worked out at half resolution or less, so that the light only has
    /// to be made at half resolution; else 0.
    pub fn base_level(&self) -> u32 {
        u32::from(!self.levels.is_empty() && self.levels.iter().all(|l| *l >= 1))
    }

    /// The glow of `base`, which is at pyramid level `base_level`, and so is the result.
    pub fn glow(&self, base: Image, base_level: u32) -> Image {
        let deepest = self.levels.iter().copied().max().unwrap_or(0).max(base_level);
        let mut pyramid = vec![base];
        for l in base_level + 1..=deepest {
            let Some(last) = pyramid.last() else { break };
            let next = crate::pyramid::down_to(last, l);
            pyramid.push(next);
        }
        // From the deepest level up: upsample the sum so far, add this level's layers.
        let mut acc: Option<Image> = None;
        while let Some(img) = pyramid.pop() {
            let l = base_level + pyramid.len() as u32;
            let mut sum = match acc.take() {
                Some(coarse) => crate::pyramid::up2(&coarse, img.width, img.height),
                None => Image::new(img.width, img.height),
            };
            // This level's layers, as (variances left to blur at this level, weight), narrowest
            // first. They are blurred as a cascade: Gaussians compose by adding variances, so
            // each layer is the previous one blurred by the variance still missing.
            let scale = f64::from(1u32 << l);
            let mut here: Vec<([f64; 2], [f32; 3])> = (0..self.levels.len())
                .filter(|i| self.levels[*i] == l)
                .map(|i| {
                    let v = self.stretch.map(|k| ((self.sigmas[i] * k / scale).powi(2) - crate::pyramid::resample_variance(l)).max(0.0));
                    (v, self.weights[i])
                })
                .collect();
            here.sort_by(|a, b| (a.0[0] + a.0[1]).total_cmp(&(b.0[0] + b.0[1])));
            let mut layer = img;
            let mut done = [0.0f64; 2];
            for (v, wt) in here {
                let step = [(v[0] - done[0]).max(0.0).sqrt(), (v[1] - done[1]).max(0.0).sqrt()];
                crate::blur::gaussian(&mut layer, step[0], step[1]);
                done = [v[0].max(done[0]), v[1].max(done[1])];
                add_scaled(&mut sum, &layer, wt);
            }
            acc = Some(sum);
        }
        acc.unwrap_or_else(|| Image::new(0, 0))
    }
}


fn add_scaled(sum: &mut Image, layer: &Image, wt: [f32; 3]) {
    // The coverage follows the widest-reaching colour.
    let (r, g, b, a) = (wt[0], wt[1], wt[2], wt[0].max(wt[1]).max(wt[2]));
    crate::par::rows(&mut sum.data, 1, |i, band| {
        // Spelled out: the plug-in interpreter charges for every load of a loop over channels.
        for (o, c) in band.iter_mut().zip(&layer.data[i..]) {
            *o = [o[0] + c[0] * r, o[1] + c[1] * g, o[2] + c[2] * b, o[3] + c[3] * a];
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The glow of one white pixel: its light (sum) and variance across and down, for red.
    fn spot(plan: &Plan, c: usize) -> (f64, f64, f64) {
        let n = 257usize;
        let mut img = Image::new(n, n);
        img.data[n / 2 * n + n / 2] = [1.0; 4];
        let g = plan.glow(img, 0);
        let (mut sum, mut vx, mut vy) = (0.0f64, 0.0f64, 0.0f64);
        for (i, px) in g.data.iter().enumerate() {
            let (x, y) = ((i % n) as f64 - 128.0, (i / n) as f64 - 128.0);
            let v = f64::from(px[c]);
            sum += v;
            vx += v * x * x;
            vy += v * y * y;
        }
        (sum, vx / sum, vy / sum)
    }

    #[test]
    fn colours_and_axes_get_their_own_width() {
        let n = 257;
        let one = Plan::new(&[8.0], &[1.0], [1.0; 3], [1.0; 2], n, n);
        let (sum, vx, _) = spot(&one, 0);
        assert!((sum - 1.0).abs() < 0.02 && (vx.sqrt() - 8.0).abs() < 0.4, "{sum} {vx}");
        let wide = Plan::new(&[8.0], &[1.0], [1.0, 1.2, 1.4], [1.0; 2], n, n);
        for (c, w) in [1.0, 1.2, 1.4].into_iter().enumerate() {
            let (sum, vx, _) = spot(&wide, c);
            assert!((sum - 1.0).abs() < 0.02 && (vx.sqrt() - 8.0 * w).abs() < 0.5, "colour {c}: {sum} {}", vx.sqrt());
        }
        let flat = Plan::new(&[8.0], &[1.0], [1.0; 3], [2.0, 0.5], n, n);
        let (_, vx, vy) = spot(&flat, 0);
        assert!((vx.sqrt() - 16.0).abs() < 0.8 && (vy.sqrt() - 4.0).abs() < 0.4, "{} {}", vx.sqrt(), vy.sqrt());
    }
}
