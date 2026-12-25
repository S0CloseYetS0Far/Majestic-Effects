//! Multi-size glows on a resolution pyramid, shared by M_BloomGlow and M_NeonEdges.
//!
//! A glow here is a light image blurred at several sizes (each layer's σ doubles) and summed
//! with weights: a tight core plus a wide haze, as real lens glows have. Wide blurs are done on
//! the [`crate::pyramid`] level where they are still about a pixel wide, so a 300 px glow costs
//! about the same as a 30 px one.

use crate::Image;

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
    let deepest = levels.iter().copied().max().unwrap_or(0).max(base_level);
    let mut pyramid = vec![base];
    for l in base_level + 1..=deepest {
        let Some(last) = pyramid.last() else { break };
        let next = crate::pyramid::down_to(last, l);
        pyramid.push(next);
    }
    // From the deepest level up: upsample the sum so far, add this level's layers.
    let mut acc: Option<Image> = None;
    for (i, img) in pyramid.iter().enumerate().rev() {
        let l = base_level + i as u32;
        let mut sum = match acc.take() {
            Some(coarse) => crate::pyramid::up2(&coarse, img.width, img.height),
            None => Image::new(img.width, img.height),
        };
        // This level's layers, as (variance left to blur at this level, weight), narrowest
        // first. They are blurred as a cascade: Gaussians compose by adding variances, so each
        // layer is the previous one blurred by the variance still missing.
        let scale = f64::from(1u32 << l);
        let mut here: Vec<(f64, f32)> = sigmas
            .iter()
            .zip(weights)
            .zip(levels)
            .filter(|(_, level)| **level == l)
            .map(|((sigma, weight), _)| {
                (
                    ((sigma / scale).powi(2) - crate::pyramid::resample_variance(l)).max(0.0),
                    *weight as f32,
                )
            })
            .collect();
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !here.is_empty() {
            let mut layer = img.clone();
            let mut done = 0.0;
            for (v, wt) in here {
                let step = (v - done).max(0.0).sqrt();
                crate::blur::gaussian(&mut layer, step, step);
                done = v.max(done);
                add_scaled(&mut sum, &layer, wt);
            }
        }
        acc = Some(sum);
    }
    acc.unwrap_or_else(|| Image::new(0, 0))
}

fn add_scaled(sum: &mut Image, layer: &Image, wt: f32) {
    crate::par::rows(&mut sum.data, 1, |i, band| {
        for (o, c) in band.iter_mut().zip(&layer.data[i..]) {
            for ch in 0..4 {
                o[ch] += c[ch] * wt;
            }
        }
    });
}
