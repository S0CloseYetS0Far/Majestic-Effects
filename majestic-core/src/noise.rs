//! Noise: integer hashing, white noise and smooth gradient noise.
//!
//! Everything here is deterministic: the same coordinates and seed give the same value on every
//! machine and inside the WebAssembly sandbox, so a frame renders the same every time.
//!
//! * [`hash32`] scrambles a 32-bit integer so that neighbouring inputs give unrelated outputs
//!   (an xor-shift-multiply mixer: alternately fold the high bits down with an xor-shift and
//!   spread them up with an odd multiplication).
//! * [`white`] and [`white_gauss`] turn a hash into random numbers per pixel (film grain).
//! * [`Gradient`] is **gradient noise** after Ken Perlin's published "improved noise" (2002):
//!   space is cut into unit cubes; each lattice corner gets a pseudo-random gradient direction
//!   (from a seeded permutation table); a point's value is the blend of the 8 corners' linear
//!   ramps `g · (p − corner)`, blended with the quintic fade `6t⁵ − 15t⁴ + 10t³` so the result
//!   is smooth (its first and second derivatives are continuous). [`Gradient::fbm`] sums
//!   octaves of it ("fractal Brownian motion"): each octave doubles the frequency and scales the
//!   amplitude by the roughness, which gives the turbulent, cloud-like detail of displacement
//!   maps.

/// A well-mixed 32-bit hash of `x`: flipping any input bit flips about half the output bits.
/// The constants are a published low-bias choice for this xor-shift-multiply construction.
#[inline(always)]
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// A hash of a pixel position and a seed.
#[inline(always)]
pub fn hash2(x: u32, y: u32, seed: u32) -> u32 {
    hash32(x ^ hash32(y ^ hash32(seed)))
}

/// A uniform random number in `[0, 1)` from a hash (its top 24 bits, which an `f32` holds
/// exactly).
#[inline(always)]
pub fn unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Uniform white noise in `[0, 1)` at pixel (`x`, `y`).
#[inline(always)]
pub fn white(x: u32, y: u32, seed: u32) -> f32 {
    unit(hash2(x, y, seed))
}

/// Approximately Gaussian random number with mean 0 and standard deviation 1, from one hash.
///
/// The four bytes of the hash are four independent uniform numbers; their sum is close to a
/// bell curve already (the Irwin–Hall distribution, by the central limit theorem). Each byte
/// `b / 255` has variance 1/12, so the sum of four has mean 2 and variance 1/3: subtracting 2
/// and multiplying by √3 gives mean 0 and variance 1. The tails stop at ±2√3 ≈ ±3.46σ, which
/// for grain is a feature: no single pixel ever flies far off.
#[inline(always)]
pub fn gauss(h: u32) -> f32 {
    let s = (h & 0xff) + ((h >> 8) & 0xff) + ((h >> 16) & 0xff) + (h >> 24);
    (s as f32 * (1.0 / 255.0) - 2.0) * 1.732_050_8
}

/// [`gauss`] at pixel (`x`, `y`).
#[inline(always)]
pub fn white_gauss(x: u32, y: u32, seed: u32) -> f32 {
    gauss(hash2(x, y, seed))
}

/// Seeded gradient noise (see the module docs).
pub struct Gradient {
    /// A permutation of 0..=255, written twice so that `perm[i + j]` needs no wrap for
    /// `i, j ≤ 255`.
    perm: [u8; 512],
}

impl Gradient {
    /// The noise for `seed`: the permutation table is shuffled with a Fisher–Yates shuffle
    /// driven by [`hash32`], so each seed gives an unrelated pattern.
    pub fn new(seed: u32) -> Gradient {
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        let mut state = hash32(seed ^ 0x9e37_79b9);
        for i in (1..256usize).rev() {
            state = hash32(state.wrapping_add(i as u32));
            p.swap(i, (state % (i as u32 + 1)) as usize);
        }
        let mut perm = [0u8; 512];
        for (i, v) in perm.iter_mut().enumerate() {
            *v = p[i & 255];
        }
        Gradient { perm }
    }

    #[inline(always)]
    fn p(&self, i: usize) -> usize {
        self.perm[i & 511] as usize
    }

    /// Noise at (`x`, `y`, `z`), about −1…1 (typically within ±0.6), 0 at every lattice
    /// point.
    pub fn at(&self, x: f32, y: f32, z: f32) -> f32 {
        #[cfg(target_arch = "x86_64")]
        if x.abs() < 1e9 && y.abs() < 1e9 && z.abs() < 1e9 {
            return self.at_sse(x, y, z);
        }
        self.at_plain(x, y, z)
    }

    /// [`Gradient::at`] for moderate coordinates, all eight corners at once: the same numbers
    /// from the same arithmetic, without a branch per corner.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn at_sse(&self, x: f32, y: f32, z: f32) -> f32 {
        use std::arch::x86_64::*;
        // SAFETY: SSE2 is part of every x86-64 processor; the loads and stores each cover one
        // 16-byte array.
        unsafe {
            let floor = |v: __m128| {
                let t = _mm_cvtepi32_ps(_mm_cvttps_epi32(v));
                _mm_sub_ps(t, _mm_and_ps(_mm_cmpgt_ps(t, v), _mm_set1_ps(1.0)))
            };
            // Wrapped into 0..256, where the table repeats, then split into cell and position.
            let p = _mm_setr_ps(x, y, z, 0.0);
            let p = _mm_sub_ps(p, _mm_mul_ps(floor(_mm_mul_ps(p, _mm_set1_ps(1.0 / 256.0))), _mm_set1_ps(256.0)));
            let cell = floor(p);
            let (mut c, mut t, mut f) = ([0i32; 4], [0.0f32; 4], [0.0f32; 4]);
            _mm_storeu_si128(c.as_mut_ptr().cast(), _mm_cvttps_epi32(cell));
            let p = _mm_sub_ps(p, cell);
            _mm_storeu_ps(t.as_mut_ptr(), p);
            let ease = _mm_add_ps(_mm_mul_ps(p, _mm_sub_ps(_mm_mul_ps(p, _mm_set1_ps(6.0)), _mm_set1_ps(15.0))), _mm_set1_ps(10.0));
            _mm_storeu_ps(f.as_mut_ptr(), _mm_mul_ps(_mm_mul_ps(_mm_mul_ps(p, p), p), ease));
            let [xi, yi, zi, _] = c.map(|v| v as usize & 255);
            let a = self.p(xi) + yi;
            let (aa, ab) = (self.p(a) + zi, self.p(a + 1) + zi);
            let b = self.p(xi + 1) + yi;
            let (ba, bb) = (self.p(b) + zi, self.p(b + 1) + zi);
            let (px, py) = (_mm_setr_ps(t[0], t[0] - 1.0, t[0], t[0] - 1.0), _mm_setr_ps(t[1], t[1], t[1] - 1.0, t[1] - 1.0));
            // The ramps of the four corners of one z face.
            let face = |up: usize, z: f32| {
                let g = |i: usize| _mm_loadu_ps(GRAD4[self.p(i + up) & 15].as_ptr());
                let (mut gx, mut gy, mut gz, mut g3) = (g(aa), g(ba), g(ab), g(bb));
                _MM_TRANSPOSE4_PS(&mut gx, &mut gy, &mut gz, &mut g3);
                _mm_add_ps(_mm_add_ps(_mm_mul_ps(gx, px), _mm_mul_ps(gy, py)), _mm_mul_ps(gz, _mm_set1_ps(z)))
            };
            let (near, far) = (face(0, t[2]), face(1, t[2] - 1.0));
            let (left, right) = (_mm_shuffle_ps::<0b10_00_10_00>(near, far), _mm_shuffle_ps::<0b11_01_11_01>(near, far));
            let mut e = [0.0f32; 4];
            _mm_storeu_ps(e.as_mut_ptr(), _mm_add_ps(left, _mm_mul_ps(_mm_set1_ps(f[0]), _mm_sub_ps(right, left))));
            let (y1, y2) = (e[0] + f[1] * (e[1] - e[0]), e[2] + f[1] * (e[3] - e[2]));
            y1 + f[2] * (y2 - y1)
        }
    }

    fn at_plain(&self, x: f32, y: f32, z: f32) -> f32 {
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return 0.0;
        }
        // The table repeats every 256 units: wrapping by multiples of 256 changes nothing and
        // keeps the numbers small, where f32 still has fine steps.
        let wrap = |v: f32| v - (v * (1.0 / 256.0)).floor() * 256.0;
        let (x, y, z) = (wrap(x), wrap(y), wrap(z));
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = (fx as usize & 255, fy as usize & 255, fz as usize & 255);
        // Position inside the cube, 0..1 on each axis.
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (fade(x), fade(y), fade(z));
        // Hashes of the 8 corners (Perlin's nested table lookups).
        let a = self.p(xi) + yi;
        let (aa, ab) = (self.p(a) + zi, self.p(a + 1) + zi);
        let b = self.p(xi + 1) + yi;
        let (ba, bb) = (self.p(b) + zi, self.p(b + 1) + zi);
        let lerp = |t: f32, a: f32, b: f32| a + t * (b - a);
        let x1 = lerp(
            u,
            grad(self.p(aa), x, y, z),
            grad(self.p(ba), x - 1.0, y, z),
        );
        let x2 = lerp(
            u,
            grad(self.p(ab), x, y - 1.0, z),
            grad(self.p(bb), x - 1.0, y - 1.0, z),
        );
        let y1 = lerp(v, x1, x2);
        let x1 = lerp(
            u,
            grad(self.p(aa + 1), x, y, z - 1.0),
            grad(self.p(ba + 1), x - 1.0, y, z - 1.0),
        );
        let x2 = lerp(
            u,
            grad(self.p(ab + 1), x, y - 1.0, z - 1.0),
            grad(self.p(bb + 1), x - 1.0, y - 1.0, z - 1.0),
        );
        let y2 = lerp(v, x1, x2);
        lerp(w, y1, y2)
    }

    /// The noise along a row: `out[i] = at(x0 + i·step, y, z)`, much faster than calling
    /// [`Gradient::at`] for each point.
    ///
    /// Along a row only `x` changes, so everything that depends on `y` and `z` is worked out
    /// once per lattice cell. By linearity the noise inside a cell is
    /// `(1 − u)·A(t) + u·B(t)` (`t` the position across the cell, `u = fade(t)`), where `A`
    /// and `B` are the left and right faces' four corner ramps already blended in `y` and `z`:
    /// each is a straight line in `t`, `A(t) = α₀·t + β₀`, `B(t) = α₁·(t − 1) + β₁`. A point
    /// then costs a fade and three multiply-adds instead of eight gradient dot products.
    pub fn row(&self, x0: f64, step: f64, y: f64, z: f64, out: &mut [f32]) {
        if !(x0.is_finite() && step.is_finite() && y.is_finite() && z.is_finite()) {
            out.fill(0.0);
            return;
        }
        // The table repeats every 256 units: wrapping by multiples of 256 changes nothing and
        // keeps the numbers small.
        let wrap = |v: f64| v - (v / 256.0).floor() * 256.0;
        let (x0, y, z) = (wrap(x0), wrap(y), wrap(z));
        let (fy, fz) = (y.floor(), z.floor());
        let (yi, zi) = (fy as usize & 255, fz as usize & 255);
        let (ty, tz) = ((y - fy) as f32, (z - fz) as f32);
        let (v, w) = (fade(ty), fade(tz));
        // Weight of each (dy, dz) corner pair, and the y/z part of its ramp: g_y·(ty − dy) +
        // g_z·(tz − dz).
        let wyz = [(1.0 - v) * (1.0 - w), v * (1.0 - w), (1.0 - v) * w, v * w];
        let mut cell = i64::MAX;
        let (mut a0, mut b0, mut a1, mut b1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for (i, o) in out.iter_mut().enumerate() {
            let x = x0 + i as f64 * step;
            let fx = x.floor();
            let xi = fx as i64;
            if xi != cell {
                cell = xi;
                let xi = (xi & 255) as usize;
                let a = self.p(xi) + yi;
                let b = self.p(xi + 1) + yi;
                // Corner hashes in (dy, dz) order 00, 10, 01, 11 for the left (x) and right
                // (x + 1) faces, as in `at`.
                let (aa, ab, ba, bb) = (
                    self.p(a) + zi,
                    self.p(a + 1) + zi,
                    self.p(b) + zi,
                    self.p(b + 1) + zi,
                );
                let left = [self.p(aa), self.p(ab), self.p(aa + 1), self.p(ab + 1)];
                let right = [self.p(ba), self.p(bb), self.p(ba + 1), self.p(bb + 1)];
                let face = |hashes: [usize; 4]| {
                    let (mut alpha, mut beta) = (0.0f32, 0.0f32);
                    for (k, h) in hashes.iter().enumerate() {
                        let g = GRAD[h & 15];
                        let (dy, dz) = ((k & 1) as f32, (k >> 1) as f32);
                        alpha += wyz[k] * g[0];
                        beta += wyz[k] * (g[1] * (ty - dy) + g[2] * (tz - dz));
                    }
                    (alpha, beta)
                };
                (a0, b0) = face(left);
                (a1, b1) = face(right);
            }
            let t = (x - fx) as f32;
            let left = a0 * t + b0;
            let right = a1 * (t - 1.0) + b1;
            *o = left + fade(t) * (right - left);
        }
    }

    /// Fractal sum of `octaves` octaves (1–10, fractional allowed) at (`x`, `y`, `z`): octave
    /// `o` is the noise at `2^o` times the frequency with amplitude `roughness^o`. A fractional
    /// part fades the last octave in, so animating the number of octaves adds detail smoothly.
    /// Each octave is also shifted by an odd offset so the octaves' lattice points (where each
    /// is 0) don't line up.
    ///
    /// Divided by `sqrt(Σ amplitude²)`: octaves are independent, so their variances add, and
    /// this keeps the overall spread the same whatever the number of octaves or the roughness.
    /// Changing Complexity then adds detail without making the result stronger.
    pub fn fbm(&self, x: f32, y: f32, z: f32, octaves: f32, roughness: f32) -> f32 {
        let octaves = if octaves.is_finite() {
            octaves.clamp(1.0, 10.0)
        } else {
            1.0
        };
        let (mut sum, mut amp, mut norm, mut freq) = (0.0f32, 1.0f32, 0.0f32, 1.0f32);
        let full = octaves.ceil() as usize;
        for o in 0..full {
            // The last octave weighs its fraction (a whole number of octaves weighs 1).
            let part = if o + 1 == full {
                octaves - o as f32
            } else {
                1.0
            };
            let a = amp * part;
            let shift = o as f32 * 17.31;
            sum += a * self.at(x * freq + shift, y * freq - shift, z * freq + shift * 0.5);
            norm += a * a;
            amp *= roughness;
            freq *= 2.0;
        }
        if norm > 0.0 { sum / norm.sqrt() } else { 0.0 }
    }

    /// [`Gradient::fbm`] along a row: `out[i] = fbm(x0 + i·step, y, z, octaves, roughness)`,
    /// octave by octave with [`Gradient::row`] (`buf` is scratch space of the same length).
    #[allow(clippy::too_many_arguments)]
    pub fn fbm_row(
        &self,
        x0: f64,
        step: f64,
        y: f64,
        z: f64,
        octaves: f32,
        roughness: f32,
        buf: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        let octaves = if octaves.is_finite() {
            octaves.clamp(1.0, 10.0)
        } else {
            1.0
        };
        out.fill(0.0);
        buf.resize(out.len(), 0.0);
        let (mut amp, mut norm, mut freq) = (1.0f32, 0.0f32, 1.0f64);
        let full = octaves.ceil() as usize;
        for o in 0..full {
            let part = if o + 1 == full {
                octaves - o as f32
            } else {
                1.0
            };
            let a = amp * part;
            // The same shifts as `fbm` (computed in f32 there).
            let shift = (o as f32 * 17.31) as f64;
            self.row(
                x0 * freq + shift,
                step * freq,
                y * freq - shift,
                z * freq + shift * 0.5,
                buf,
            );
            for (o, b) in out.iter_mut().zip(buf.iter()) {
                *o += a * b;
            }
            norm += a * a;
            amp *= roughness;
            freq *= 2.0;
        }
        if norm > 0.0 {
            let k = 1.0 / norm.sqrt();
            out.iter_mut().for_each(|v| *v *= k);
        }
    }

    /// The spread (standard deviation) of [`Gradient::at`] over the plane, measured: what
    /// [`Gradient::fbm`] values are divided by to get a spread of 1.
    pub const STD: f32 = 0.27;
    /// The measured spread of the noise's slope (`∂/∂x` or `∂/∂y`, per unit): what a
    /// displacement along the noise's gradient is divided by.
    pub const SLOPE_STD: f32 = 0.69;
}

/// The gradient vectors [`grad`] picks for each of the 16 hash values, as `(x, y, z)`.
const GRAD: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

/// [`GRAD`] with a fourth number, to load each in one go.
#[cfg(target_arch = "x86_64")]
const GRAD4: [[f32; 4]; 16] = {
    let mut out = [[0.0; 4]; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = [GRAD[i][0], GRAD[i][1], GRAD[i][2], 0.0];
        i += 1;
    }
    out
};

/// Perlin's quintic fade `6t⁵ − 15t⁴ + 10t³`: 0 at 0, 1 at 1, with zero first and second
/// derivatives at both ends, so the cells join without visible creases.
#[inline(always)]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// The dot product of `(x, y, z)` with one of the 12 cube-edge directions `(±1, ±1, 0)`,
/// `(±1, 0, ±1)`, `(0, ±1, ±1)` (16 cases with 4 repeated), picked by the low 4 bits of
/// `h`, as in the improved-noise reference.
#[inline(always)]
fn grad(h: usize, x: f32, y: f32, z: f32) -> f32 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean_std(v: &[f32]) -> (f64, f64) {
        let n = v.len() as f64;
        let m = v.iter().map(|x| *x as f64).sum::<f64>() / n;
        let var = v.iter().map(|x| (*x as f64 - m).powi(2)).sum::<f64>() / n;
        (m, var.sqrt())
    }

    #[test]
    fn a_row_may_run_backwards_past_zero() {
        let g = Gradient::new(5);
        let mut row = [0.0; 40];
        g.row(3.3, -0.4, 0.6, 0.2, &mut row);
        for (i, v) in row.iter().enumerate() {
            let want = g.at(3.3 - 0.4 * i as f32, 0.6, 0.2);
            assert!((v - want).abs() < 1e-4, "{i}: {v} {want}");
        }
    }

    #[test]
    fn the_fast_noise_is_the_plain_one() {
        let g = Gradient::new(5);
        for i in 0..200_000u32 {
            let size = [2.0, 300.0, 1e5, 9e8][i as usize % 4];
            let v = |k: u32| (unit(hash2(i, k, 1)) - 0.5) * size;
            let (x, y, z) = (v(0), v(1), if i % 3 == 0 { 0.0 } else { v(2) });
            let (a, b) = (g.at(x, y, z), g.at_plain(x, y, z));
            assert!(a == b, "{x} {y} {z}: {a} {b}");
        }
        for odd in [f32::NAN, f32::INFINITY, -1e30, 1e30, -0.0, -1e-30, 256.0, -256.0] {
            assert_eq!(g.at(odd, 0.3, 0.7), g.at_plain(odd, 0.3, 0.7), "{odd}");
        }
    }

    #[test]
    fn white_noise_is_uniform_and_gauss_is_unit() {
        let u: Vec<f32> = (0..200_000u32)
            .map(|i| white(i % 400, i / 400, 7))
            .collect();
        assert!(u.iter().all(|v| (0.0..1.0).contains(v)));
        let (m, s) = mean_std(&u);
        assert!(
            (m - 0.5).abs() < 0.005 && (s - (1.0f64 / 12.0).sqrt()).abs() < 0.005,
            "{m} {s}"
        );
        let g: Vec<f32> = (0..200_000u32)
            .map(|i| white_gauss(i % 400, i / 400, 7))
            .collect();
        let (m, s) = mean_std(&g);
        assert!(m.abs() < 0.01 && (s - 1.0).abs() < 0.01, "{m} {s}");
        // Neighbours are uncorrelated.
        let c: f64 = (0..100_000u32)
            .map(|i| {
                (white_gauss(i % 400, i / 400, 7) * white_gauss(i % 400 + 1, i / 400, 7)) as f64
            })
            .sum::<f64>()
            / 100_000.0;
        assert!(c.abs() < 0.02, "correlation {c}");
        assert_ne!(white(3, 4, 1), white(3, 4, 2), "the seed changes the noise");
    }

    #[test]
    fn gradient_noise_is_smooth_bounded_and_zero_on_the_lattice() {
        let n = Gradient::new(3);
        assert_eq!(n.at(5.0, 7.0, 2.0), 0.0);
        let mut last = n.at(0.0, 0.3, 0.7);
        let mut vals = vec![];
        for i in 1..20_000 {
            let x = i as f32 * 0.001;
            let v = n.at(x, 0.3, 0.7);
            assert!(v.abs() <= 1.0);
            assert!((v - last).abs() < 0.01, "continuous at {x}");
            last = v;
            vals.push(v);
        }
        assert_eq!(n.at(f32::NAN, 0.0, 0.0), 0.0);
        assert!(n.at(1e9, -1e9, 3e7).is_finite());
        // Different seeds, different noise.
        let m = Gradient::new(4);
        assert!((0..50).any(|i| {
            (n.at(i as f32 * 0.37, 0.5, 0.5) - m.at(i as f32 * 0.37, 0.5, 0.5)).abs() > 0.1
        }));
    }

    #[test]
    fn fbm_rows_match_fbm() {
        let n = Gradient::new(5);
        let (mut buf, mut out) = (Vec::new(), vec![0.0f32; 300]);
        n.fbm_row(-3.1, 0.043, 2.6, 0.7, 3.5, 0.6, &mut buf, &mut out);
        for (i, v) in out.iter().enumerate() {
            let want = n.fbm((-3.1 + 0.043 * i as f64) as f32, 2.6, 0.7, 3.5, 0.6);
            assert!((v - want).abs() < 3e-3, "{i}: {v} vs {want}");
        }
    }

    #[test]
    fn rows_match_single_points() {
        let n = Gradient::new(21);
        let mut out = vec![0.0f32; 700];
        for (x0, step, y, z) in [
            (0.13, 0.071, 3.7, 0.2),
            (-40.5, 0.5, -2.25, 9.9),
            (1000.3, 0.013, 77.7, 300.1),
            (255.9, 0.2, 0.0, 0.0),
        ] {
            n.row(x0, step, y, z, &mut out);
            for (i, v) in out.iter().enumerate() {
                let x = x0 + i as f64 * step;
                let want = n.at(x as f32, y as f32, z as f32);
                assert!((v - want).abs() < 2e-3, "({x}, {y}, {z}): {v} vs {want}");
            }
        }
        // The table of gradients is the same as `grad`'s.
        for (h, g) in GRAD.iter().enumerate() {
            assert_eq!(
                grad(h, 0.3, 0.5, 0.7),
                g[0] * 0.3 + g[1] * 0.5 + g[2] * 0.7,
                "hash {h}"
            );
        }
    }

    #[test]
    fn fbm_keeps_its_spread_whatever_the_octaves() {
        let n = Gradient::new(11);
        let sample = |oct: usize, r: f32| -> f64 {
            let v: Vec<f32> = (0..40_000)
                .map(|i| {
                    n.fbm(
                        (i % 200) as f32 * 0.173,
                        (i / 200) as f32 * 0.173,
                        0.4,
                        oct as f32,
                        r,
                    )
                })
                .collect();
            mean_std(&v).1
        };
        let one = sample(1, 0.5);
        for (oct, r) in [(3, 0.5), (6, 0.5), (4, 0.8)] {
            let s = sample(oct, r);
            assert!(
                (s / one - 1.0).abs() < 0.2,
                "{oct} octaves, roughness {r}: std {s} vs {one}"
            );
        }
        assert!(
            (one / Gradient::STD as f64 - 1.0).abs() < 0.15,
            "std of one octave {one}"
        );
        // A fractional octave count blends smoothly between the whole numbers.
        let (a, b, c) = (
            n.fbm(3.3, 1.7, 0.2, 2.0, 0.5),
            n.fbm(3.3, 1.7, 0.2, 2.001, 0.5),
            n.fbm(3.3, 1.7, 0.2, 3.0, 0.5),
        );
        assert!((a - b).abs() < 1e-3 && (a - c).abs() > 1e-3);
    }
}
