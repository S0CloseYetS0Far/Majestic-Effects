//! Lens bokeh: the aperture's sample points and a shaped (iris) defocus.

use crate::color::LUMA_709;
use crate::pyramid::{down_levels, up2};
use crate::sample::{Edge, Padded};
use crate::{Image, par};

/// The unit-disc sample points (Vogel spiral), scaled to a polygon of `blades` sides turned by
/// `turn` radians when `blades ≥ 3`.
pub fn kernel(n: usize, blades: u32, turn: f32) -> Vec<[f32; 2]> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..n)
        .map(|i| {
            let r = ((i as f32 + 0.5) / n as f32).sqrt();
            let a = i as f32 * golden;
            let r = if blades >= 3 {
                let seg = std::f32::consts::TAU / blades as f32;
                let t = (a - turn).rem_euclid(seg) - seg / 2.0;
                r * (seg / 2.0).cos() / t.cos()
            } else {
                r
            };
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

/// `img` defocused through an aperture of `radius` px (`blades` ≥ 3: a polygon turned by
/// `turn` radians, else round), highlights above `thr` boosted by up to `1 + boost` first so they
/// bloom into clear discs. Radii past 6 px run on a smaller copy (up to 48 samples).
pub fn iris(img: &Image, radius: f32, blades: u32, turn: f32, boost: f32, thr: f32) -> Image {
    let (w, h) = (img.width, img.height);
    if radius < 0.5 || w == 0 || h == 0 {
        return img.clone();
    }
    let mut lit = img.clone();
    if boost > 0.0 {
        par::each(&mut lit.data, |_, px| {
            if px[3] <= 1e-6 {
                return;
            }
            let l = (LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2]) / px[3];
            let t = ((l - thr) / (1.0 - thr).max(0.05)).clamp(0.0, 1.0);
            let k = 1.0 + boost * t * t * (3.0 - 2.0 * t);
            for v in px.iter_mut().take(3) {
                *v *= k;
            }
        });
    }
    let mut level = 0u32;
    while level < 4 && radius / (1u32 << level) as f32 > 6.0 && (w >> (level + 1)) >= 8 && (h >> (level + 1)) >= 8 {
        level += 1;
    }
    let small = down_levels(&lit, level);
    let r = radius / (1u32 << level) as f32;
    let n = ((r * r * 0.8) as usize).clamp(16, 48);
    let ker = kernel(n, blades, turn);
    let (sw, sh) = (small.width, small.height);
    let src = Padded::new(&small, Edge::Repeat);
    let mut out = Image::new(sw, sh);
    par::rows(&mut out.data, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % sw) as f32 + 0.5, (y0 + i / sw) as f32 + 0.5);
            let mut acc = [0.0f32; 4];
            for k in &ker {
                let q = src.at(x + k[0] * r, y + k[1] * r);
                for c in 0..4 {
                    acc[c] += q[c];
                }
            }
            *o = acc.map(|v| v / n as f32);
        }
    });
    let mut big = out;
    for l in (0..level).rev() {
        big = up2(&big, w.div_ceil(1 << l), h.div_ceil(1 << l));
    }
    big
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iris_keeps_flat_pictures_flat_and_spreads_a_point() {
        let flat = Image { width: 64, height: 64, data: vec![[0.4; 4]; 64 * 64] };
        assert!(iris(&flat, 20.0, 6, 0.0, 0.0, 0.8).data.iter().all(|p| (p[0] - 0.4).abs() < 1e-4));
        let mut dot = Image::new(64, 64);
        dot.data[32 * 64 + 32] = [1.0; 4];
        let o = iris(&dot, 4.0, 0, 0.0, 0.0, 0.8);
        assert!(o.data[32 * 64 + 35][0] > 0.0 && o.data[32 * 64 + 40][0] == 0.0);
    }
}
