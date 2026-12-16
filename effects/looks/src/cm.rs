//! Colour maths for M_Looks: transfer functions, an opponent colour plane, hue, curves.
//!
//! All of it is textbook: the sRGB transfer function (IEC 61966-2-1), Rec. 709 luma weights
//! and the Rec. 709 Y′CbCr matrix (ITU-R BT.709), HSV hue (Smith 1978), the Fritsch–Carlson
//! monotone cubic (1980) and the Hill function (a standard sigmoid in log exposure).

use majestic_core::color::LUMA_709;

/// sRGB-encoded value → linear light. Extended to all reals: odd-symmetric below 0, and the
/// power law continues above 1 (float footage keeps its over-range values).
#[inline]
pub fn decode(v: f32) -> f32 {
    let a = v.abs();
    let l = if a <= 0.040_45 {
        a / 12.92
    } else {
        ((a + 0.055) / 1.055).powf(2.4)
    };
    l.copysign(v)
}

/// Linear light → sRGB-encoded (the inverse of [`decode`]).
#[inline]
pub fn encode(v: f32) -> f32 {
    let a = v.abs();
    let e = if a <= 0.003_130_8 {
        a * 12.92
    } else {
        1.055 * a.powf(1.0 / 2.4) - 0.055
    };
    e.copysign(v)
}

pub fn luma(c: [f32; 3]) -> f32 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

/// Rec. 709 Y′CbCr scale factors: `Cb = (B − Y) / KB`, `Cr = (R − Y) / KR`.
const KB: f32 = 1.8556;
const KR: f32 = 1.5748;

/// `[Y, Cb, Cr]`: luma and the two colour-difference axes (the "opponent plane", where a hue
/// is an angle and saturation a length).
#[inline]
pub fn to_ycc(c: [f32; 3]) -> [f32; 3] {
    let y = luma(c);
    [y, (c[2] - y) / KB, (c[0] - y) / KR]
}

/// The inverse of [`to_ycc`]: `R = Y + KR·Cr`, `B = Y + KB·Cb`, and G from the luma sum.
#[inline]
pub fn from_ycc(v: [f32; 3]) -> [f32; 3] {
    let r = v[0] + KR * v[2];
    let b = v[0] + KB * v[1];
    let g = (v[0] - LUMA_709[0] * r - LUMA_709[2] * b) / LUMA_709[1];
    [r, g, b]
}

/// Rotate the colour around the grey axis by `deg` degrees and scale its colourfulness by
/// `sat`: luma is kept exactly (the rotation and scaling happen in the Cb–Cr plane).
#[inline]
pub fn rotate_sat(c: [f32; 3], deg: f32, sat: f32) -> [f32; 3] {
    let v = to_ycc(c);
    let (s, co) = deg.to_radians().sin_cos();
    let (cb, cr) = (v[1] * co - v[2] * s, v[1] * s + v[2] * co);
    from_ycc([v[0], cb * sat, cr * sat])
}

/// HSV hue in degrees (0 red, 120 green, 240 blue) and saturation `(max − min) / max`.
#[inline]
pub fn hue_sat(c: [f32; 3]) -> (f32, f32) {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    let d = mx - mn;
    if d <= 1e-6 || mx <= 1e-6 {
        return (0.0, 0.0);
    }
    let h = if mx == c[0] {
        60.0 * ((c[1] - c[2]) / d)
    } else if mx == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    (h.rem_euclid(360.0), d / mx)
}

/// The fully saturated colour of hue `deg` (HSV with S = V = 1).
pub fn hue_rgb(deg: f32) -> [f32; 3] {
    let h = deg.rem_euclid(360.0) / 60.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        1.0 - (k.min(4.0 - k).clamp(0.0, 1.0))
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// A hue's direction in the Cb–Cr plane, as an angle in radians (what [`rotate_sat`] turns).
pub fn hue_angle_ycc(deg: f32) -> f32 {
    let v = to_ycc(hue_rgb(deg));
    v[2].atan2(v[1])
}

/// The difference `a − b` of two angles in degrees, in `(−180, 180]`.
#[inline]
pub fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// `3t² − 2t³` between `e0` and `e1` (0 below, 1 above).
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much a colour (sRGB-encoded) looks like skin: hues around orange (about 0°–50°),
/// moderate saturation, not too dark. 0–1, smooth.
pub fn skin(c_enc: [f32; 3]) -> f32 {
    let (h, s) = hue_sat(c_enc);
    let v = c_enc[0].max(c_enc[1]).max(c_enc[2]);
    let hue = 1.0 - smoothstep(18.0, 32.0, angle_diff(h, 25.0).abs());
    let sat = smoothstep(0.08, 0.2, s) * (1.0 - smoothstep(0.65, 0.85, s));
    hue * sat * smoothstep(0.12, 0.3, v)
}

/// A monotone curve through points at `x = 0, ¼, ½, ¾, 1` (Fritsch–Carlson): between the
/// points it is a cubic Hermite spline whose slopes are limited so the curve never overshoots
/// (it keeps going up where the points do, so no inverted tones). Past the ends it continues
/// in a straight line with the end slopes (float values over 1 keep a sensible slope).
#[derive(Clone, Copy, Debug)]
pub struct Curve {
    y: [f32; 5],
    m: [f32; 5],
    identity: bool,
}

impl Curve {
    pub fn new(y: [f32; 5]) -> Curve {
        let h = 0.25f32;
        let mut d = [0.0f32; 4];
        for i in 0..4 {
            d[i] = (y[i + 1] - y[i]) / h;
        }
        let mut m = [0.0f32; 5];
        m[0] = d[0];
        m[4] = d[3];
        for i in 1..4 {
            m[i] = if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                (d[i - 1] + d[i]) / 2.0
            };
        }
        // Fritsch–Carlson: keep (α, β) = (m_i / d, m_{i+1} / d) inside the circle of radius 3.
        for i in 0..4 {
            if d[i].abs() < 1e-9 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
                continue;
            }
            let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
            let r = a * a + b * b;
            if r > 9.0 {
                let t = 3.0 / r.sqrt();
                m[i] = t * a * d[i];
                m[i + 1] = t * b * d[i];
            }
        }
        let identity = y
            .iter()
            .enumerate()
            .all(|(i, v)| (v - i as f32 * 0.25).abs() < 1e-6);
        Curve { y, m, identity }
    }

    pub fn is_identity(&self) -> bool {
        self.identity
    }

    #[inline]
    pub fn at(&self, x: f32) -> f32 {
        if x <= 0.0 {
            return self.y[0] + self.m[0] * x;
        }
        if x >= 1.0 {
            return self.y[4] + self.m[4] * (x - 1.0);
        }
        let i = ((x * 4.0) as usize).min(3);
        let h = 0.25;
        let t = (x - i as f32 * h) / h;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        h00 * self.y[i] + h10 * h * self.m[i] + h01 * self.y[i + 1] + h11 * h * self.m[i + 1]
    }
}

/// The film S-curve, in linear light: the Hill function `y = A·x^a / (x^a + B)` with `a` the
/// contrast, its two constants fixed by two conditions: mid grey stays put, `y(0.18) = 0.18`,
/// and the white point `W` (in linear light) lands on 1, `y(W) = 1`. Solving those:
///
/// ```text
/// g = 0.18^a,   B = 0.82·W^a·g / (0.18·W^a − g),   A = (W^a + B) / W^a
/// ```
///
/// (`0.18·W^a > g` whenever `a > 1` and `W ≥ 1`). In log exposure it is a logistic S: darker
/// tones get steeper contrast (the toe), brighter ones compress smoothly towards `A`, a little
/// over 1 (the shoulder), so nothing clips hard. Then a toe crush `τ`: below `2τ`, `y` is
/// multiplied by a smoothstep from 0 that meets 1 with zero slope at `2τ` (C¹-continuous).
#[derive(Clone, Copy, Debug)]
pub struct Film {
    a: f32,
    big_a: f32,
    b: f32,
    tau: f32,
}

impl Film {
    pub fn new(contrast: f32, white: f32, toe: f32) -> Film {
        let a = contrast.clamp(1.001, 4.0);
        let w = white.max(1.0);
        let wa = w.powf(a);
        let g = 0.18f32.powf(a);
        let b = 0.82 * wa * g / (0.18 * wa - g).max(1e-9);
        Film {
            a,
            big_a: (wa + b) / wa,
            b,
            tau: toe.clamp(0.0, 1.0) * 0.1,
        }
    }

    #[inline]
    pub fn at(&self, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        let xa = x.powf(self.a);
        let y = self.big_a * xa / (xa + self.b);
        if self.tau > 0.0 && y < 2.0 * self.tau {
            y * smoothstep(0.0, 2.0 * self.tau, y)
        } else {
            y
        }
    }
}

/// Highlight roll-off above a knee `k` (linear light), with white point `w` (≥ k): extended
/// Reinhard on `t = (x − k)/(1 − k)`, `t_w = (w − k)/(1 − k)`:
///
/// ```text
/// y = k + (1 − k) · t·(1 + t/t_w²) / (1 + t)
/// ```
///
/// Slope 1 at the knee (no kink), `y(w) = 1` (the white point lands on white), and it keeps
/// rising past it, slowly. Below the knee nothing changes.
#[inline]
pub fn rolloff(x: f32, k: f32, w: f32) -> f32 {
    if x <= k || k >= 1.0 {
        return x;
    }
    let s = 1.0 - k;
    let t = (x - k) / s;
    let tw = ((w - k) / s).max(1e-3);
    k + s * t * (1.0 + t / (tw * tw)) / (1.0 + t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_round_trips_and_hits_known_values() {
        for v in [-0.5f32, 0.0, 0.002, 0.04, 0.18, 0.5, 1.0, 3.0] {
            assert!((decode(encode(v)) - v).abs() < 1e-5 * v.abs().max(1.0), "{v}");
        }
        assert!((encode(0.18) - 0.4613).abs() < 1e-3, "18 % grey is about 46 % encoded");
        assert!((decode(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ycc_round_trips_and_rotation_keeps_luma() {
        let c = [0.8, 0.4, 0.1];
        let back = from_ycc(to_ycc(c));
        for i in 0..3 {
            assert!((back[i] - c[i]).abs() < 1e-5);
        }
        let r = rotate_sat(c, 120.0, 1.3);
        assert!((luma(r) - luma(c)).abs() < 1e-5);
        let same = rotate_sat(c, 0.0, 1.0);
        assert!((same[0] - c[0]).abs() < 1e-5 && (same[2] - c[2]).abs() < 1e-5);
    }

    #[test]
    fn hues_are_hsv_hues() {
        assert!((hue_sat([1.0, 0.0, 0.0]).0 - 0.0).abs() < 1e-4);
        assert!((hue_sat([0.0, 1.0, 0.0]).0 - 120.0).abs() < 1e-4);
        assert!((hue_sat([0.0, 0.0, 1.0]).0 - 240.0).abs() < 1e-4);
        assert!((hue_sat([1.0, 0.5, 0.0]).0 - 30.0).abs() < 1e-4);
        for d in [0.0f32, 30.0, 200.0, 330.0] {
            assert!(angle_diff(hue_sat(hue_rgb(d)).0, d).abs() < 1e-3, "{d}");
        }
        assert_eq!(angle_diff(350.0, 10.0), -20.0);
    }

    #[test]
    fn curves_pass_their_points_and_stay_monotone() {
        let id = Curve::new([0.0, 0.25, 0.5, 0.75, 1.0]);
        assert!(id.is_identity());
        for i in 0..=20 {
            let x = i as f32 / 20.0;
            assert!((id.at(x) - x).abs() < 1e-5);
        }
        let s = Curve::new([0.0, 0.15, 0.5, 0.88, 1.0]);
        let mut prev = -1.0;
        for i in 0..=400 {
            let x = i as f32 / 400.0;
            let y = s.at(x);
            assert!(y >= prev - 1e-6, "monotone at {x}");
            prev = y;
        }
        assert!((s.at(0.25) - 0.15).abs() < 1e-5 && (s.at(0.75) - 0.88).abs() < 1e-5);
    }

    #[test]
    fn the_film_curve_keeps_grey_and_lands_white() {
        let f = Film::new(1.6, 4.0, 0.0);
        assert!((f.at(0.18) - 0.18).abs() < 1e-4);
        assert!((f.at(4.0) - 1.0).abs() < 1e-4);
        assert!(f.at(0.05) < 0.05, "the toe darkens shadows");
        assert!(f.at(1.0) < 1.0 && f.at(8.0) > 1.0, "a soft shoulder, no hard clip");
        let crushed = Film::new(1.6, 4.0, 1.0);
        assert!(crushed.at(0.02) < f.at(0.02) && (crushed.at(0.5) - f.at(0.5)).abs() < 1e-6);
    }

    #[test]
    fn the_rolloff_meets_the_line_and_lands_white() {
        assert_eq!(rolloff(0.5, 0.7, 4.0), 0.5);
        assert!((rolloff(4.0, 0.7, 4.0) - 1.0).abs() < 1e-5);
        let e = 1e-3;
        assert!(((rolloff(0.7 + e, 0.7, 4.0) - 0.7) / e - 1.0).abs() < 0.01, "slope 1 at the knee");
    }
}
