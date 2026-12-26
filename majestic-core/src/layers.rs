//! Fractal noise over a whole frame: octaves with large features on a coarse grid, the fine ones
//! at every pixel. Fields are `w × h` pixels; a term gets a pixel's indices.

use crate::noise::Gradient;
use crate::par;

/// Each octave's share of [`Gradient::fbm`].
pub fn weights(octaves: f32, roughness: f32) -> Vec<f32> {
    let n = octaves.clamp(1.0, 10.0);
    let full = n.ceil() as usize;
    let mut out: Vec<f32> = (0..full).map(|o| roughness.powi(o as i32) * if o + 1 == full { n - o as f32 } else { 1.0 }).collect();
    let norm = out.iter().map(|a| a * a).sum::<f32>().sqrt().max(1e-9);
    out.iter_mut().for_each(|a| *a /= norm);
    out
}

/// Octave `o` of [`Gradient::fbm`], unweighted.
pub fn octave(g: &Gradient, x: f32, y: f32, z: f32, o: usize) -> f32 {
    let f = (1u32 << o.min(16)) as f32;
    let s = o as f32 * 17.31;
    g.at(x * f + s, y * f - s, z * f + s * 0.5)
}

/// The sum over octaves `o` of `weights[o] * term(point(x, y), o)`. `lattice` is the size in
/// pixels of the first octave's cells where they are smallest: each octave is sampled at least
/// five times across it and interpolated. `grain` is that size ignoring any squashing: octaves
/// too fine to show by it (under three quarters of a pixel, or about a pixel and too faint to
/// see) are left out.
pub fn layered<P: Copy>(w: usize, h: usize, weights: &[f32], [lattice, grain]: [f32; 2], point: impl Fn(usize, usize) -> P + Sync, term: impl Fn(P, usize) -> f32 + Sync) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    let step_of = |o: usize| {
        let halve = (1u32 << o.min(16)) as f32;
        let (cell, grain) = (lattice / halve, grain / halve);
        if grain < 0.75 || (grain < 1.5 && weights.get(o).is_some_and(|a| *a < 0.008)) {
            0
        } else if cell >= 28.0 {
            4
        } else if cell >= 12.0 {
            2
        } else {
            1
        }
    };
    for step in [4usize, 2, 1] {
        let octs: Vec<usize> = (0..weights.len()).filter(|&o| step_of(o) == step).collect();
        if octs.is_empty() {
            continue;
        }
        let sum = |x: usize, y: usize| {
            let p = point(x, y);
            octs.iter().map(|&o| weights.get(o).map_or(0.0, |a| a * term(p, o))).sum::<f32>()
        };
        if step == 1 {
            par::rows(&mut out, w, |y0, band| {
                for (i, v) in band.iter_mut().enumerate() {
                    *v += sum(i % w, y0 + i / w);
                }
            });
            continue;
        }
        let (gw, gh) = (w / step + 2, h / step + 2);
        let mut grid = vec![0.0f32; gw * gh];
        par::rows(&mut grid, gw, |j0, band| {
            for (i, v) in band.iter_mut().enumerate() {
                *v = sum((i % gw) * step, (j0 + i / gw) * step);
            }
        });
        let inv = 1.0 / step as f32;
        par::rows(&mut out, w, |y0, band| {
            // The two grid rows around, mixed; then `step` pixels from each value to the next.
            let mut line = vec![0.0f32; gw];
            for (i, row) in band.chunks_exact_mut(w).enumerate() {
                let y = y0 + i;
                let ty = (y % step) as f32 * inv;
                let (above, below) = grid[y / step * gw..].split_at(gw);
                for ((o, a), b) in line.iter_mut().zip(above).zip(below) {
                    *o = a + (b - a) * ty;
                }
                for (few, two) in row.chunks_mut(step).zip(line.windows(2)) {
                    let (a, more) = (two[0], (two[1] - two[0]) * inv);
                    for (k, v) in few.iter_mut().enumerate() {
                        *v += a + more * k as f32;
                    }
                }
            }
        });
    }
    out
}

/// [`Gradient::fbm`] along every row, for noise whose rows are straight in noise space (exact
/// and much faster): pixel (`x`, `y`) is at `(x0 + x·dx, v)` with `(x0, dx, v) = line(y)`; a row
/// without a line stays 0.
#[allow(clippy::too_many_arguments)]
pub fn rows(g: &Gradient, w: usize, h: usize, line: impl Fn(usize) -> Option<(f64, f64, f64)> + Sync, z: f32, octaves: f32, roughness: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    par::rows(&mut out, w, |y0, band| {
        let mut buf = Vec::new();
        for (j, row) in band.chunks_mut(w).enumerate() {
            if let Some((x0, dx, v)) = line(y0 + j) {
                g.fbm_row(x0, dx, v, f64::from(z), octaves, roughness, &mut buf, row);
            }
        }
    });
    out
}
