//! Float helpers for the hot pixel loops.
//!
//! Rust's `f32::max`, `min` and `clamp` follow IEEE 754's NaN rules, which WebAssembly's own
//! `f32.max` / `f32.min` instructions don't, so each one compiles to a short sequence of
//! compares and selects. WebAssembly plug-ins run in an interpreter, where those extra
//! instructions add up over millions of pixels. These versions are one compare and one select
//! each. On not-a-number they return the other argument (`clamp` returns `lo`), which is all a
//! pixel loop needs: never NaN out of a NaN coordinate or colour.

/// The larger of `a` and `b`; `b` if `a` is NaN.
#[inline(always)]
pub fn max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// The smaller of `a` and `b`; `b` if `a` is NaN.
#[inline(always)]
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// `x` limited to `lo..=hi` (`lo ≤ hi`); `lo` if `x` is NaN.
#[inline(always)]
pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    min(max(x, lo), hi)
}

/// The part of a number after its whole part, counted upwards from the whole number below: 0.75
/// for −0.25. The same as `rem_euclid(1.0)`, which calls a slow library function.
pub trait Fraction {
    /// 0–1 (1 itself only for a negative number too small to tell from 0).
    fn fraction(self) -> Self;
}

impl Fraction for f32 {
    #[inline(always)]
    fn fraction(self) -> f32 {
        self - self.floor()
    }
}

impl Fraction for f64 {
    #[inline(always)]
    fn fraction(self) -> f64 {
        self - self.floor()
    }
}

/// Sine and cosine of `t` turns to within 10⁻⁶, without a library call: the angle is brought
/// into the eighth of a turn round the nearest quarter, where short Taylor polynomials reach
/// that far, and the quarter says which is which.
#[inline(always)]
pub fn sin_cos_turns(t: f32) -> (f32, f32) {
    let quarters = (4.0 * t + 0.5).floor();
    let x = (4.0 * t - quarters) * std::f32::consts::FRAC_PI_2;
    let z = x * x;
    let s = x * (1.0 - z * (1.0 / 6.0 - z * (1.0 / 120.0 - z * (1.0 / 5040.0))));
    let c = 1.0 - z * (0.5 - z * (1.0 / 24.0 - z * (1.0 / 720.0 - z * (1.0 / 40320.0))));
    match quarters as i32 & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// `e^x` to within 10⁻⁶ of it, without a library call, for the usual fades `exp(−…)`: 0 below
/// −87 and for NaN, and `x` is taken as 88 above that. `e^x = 2^n · e^r` with `|r| ≤ ln 2 / 2`,
/// where a Taylor polynomial of degree 6 reaches that far; `2^n` is written straight into the
/// exponent bits.
#[inline(always)]
pub fn exp(x: f32) -> f32 {
    if !(x > -87.0) {
        return 0.0;
    }
    let x = min(x, 88.0);
    let n = (x * std::f32::consts::LOG2_E + 0.5).floor();
    // ln 2 in two parts, so that taking n of them off loses nothing.
    let r = x - n * 0.693_145_75 - n * 1.428_606_8e-6;
    let p = 1.0 + r * (1.0 + r * (0.5 + r * (1.0 / 6.0 + r * (1.0 / 24.0 + r * (1.0 / 120.0 + r * (1.0 / 720.0))))));
    p * f32::from_bits(((n as i32 + 127) as u32) << 23)
}

/// `sin(2π·t)` to about ±0.001, without a library call (several times cheaper in the
/// interpreter). `t` is reduced to `x` in −½…½, `y = 2x`, and `sin(πy)` is approximated by the
/// parabola `s = 4y(1 − |y|)` (exact at 0, ±½ and ±1), corrected by `s + 0.225·(s|s| − s)`,
/// which pulls the parabola onto the sine curve (a well-known approximation for real-time
/// graphics). Patterns such as marble veins and wood rings need a smooth periodic wave, not
/// the last digit of precision.
#[inline(always)]
pub fn sin_turns(t: f32) -> f32 {
    let x = t - (t + 0.5).floor();
    let y = 2.0 * x;
    let ay = if y < 0.0 { -y } else { y };
    let s = 4.0 * y * (1.0 - ay);
    let abs_s = if s < 0.0 { -s } else { s };
    s + 0.225 * (s * abs_s - s)
}

/// The angle of (`x`, `y`) in turns, −½…½ (`atan2(y, x) / 2π`), to within 3·10⁻⁶ turns (0.001°),
/// without a library call. The ratio `a = min/max` of |x| and |y| lies in 0…1, where `atan a`
/// is approximated by an odd polynomial of degree 11 (a widely published minimax fit with
/// error about 10⁻⁵ rad); the octant is then restored from which of |x|, |y| was larger and
/// their signs. (0, 0) and NaN give 0.
#[inline(always)]
pub fn atan2_turns(y: f32, x: f32) -> f32 {
    let (ax, ay) = (if x < 0.0 { -x } else { x }, if y < 0.0 { -y } else { y });
    let (lo, hi) = if ax < ay { (ax, ay) } else { (ay, ax) };
    if !(hi > 0.0 && lo >= 0.0) {
        return 0.0;
    }
    let a = lo / hi;
    let s = a * a;
    let mut r = a
        * (0.999_977_26
            + s * (-0.332_623_47
                + s * (0.193_543_46 + s * (-0.116_432_87 + s * (0.052_653_32 - s * 0.011_721_2)))));
    if ay > ax {
        r = std::f32::consts::FRAC_PI_2 - r;
    }
    if x < 0.0 {
        r = std::f32::consts::PI - r;
    }
    if y < 0.0 {
        r = -r;
    }
    r * (1.0 / std::f32::consts::TAU)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_is_the_euclidean_remainder() {
        for v in [0.0f32, 0.25, -0.25, 7.125, -7.125, 1.0, -1.0, -1e-9, 1e-9, 123456.7, -98765.4, 3e9] {
            assert_eq!(v.fraction(), v.rem_euclid(1.0), "{v}");
            assert_eq!(f64::from(v).fraction(), f64::from(v).rem_euclid(1.0), "{v}");
        }
    }

    #[test]
    fn exp_matches_the_library() {
        for i in -8699..8800 {
            let x = i as f32 / 100.0;
            let want = f64::from(x).exp();
            assert!((f64::from(exp(x)) / want - 1.0).abs() < 1e-6, "{x}: {}, not {want}", exp(x));
        }
        assert_eq!([exp(0.0), exp(-87.5), exp(f32::NEG_INFINITY), exp(f32::NAN)], [1.0, 0.0, 0.0, 0.0]);
        assert!(exp(1e9).is_finite());
    }

    #[test]
    fn sin_cos_turns_matches_the_library() {
        for i in -4000..4000 {
            let t = i as f32 / 1999.0;
            let (s, c) = (f64::from(t) * std::f64::consts::TAU).sin_cos();
            let (a, b) = sin_cos_turns(t);
            assert!((f64::from(a) - s).abs() < 1e-6 && (f64::from(b) - c).abs() < 1e-6, "{t}: {a} {b}, not {s} {c}");
        }
    }

    #[test]
    fn atan2_turns_matches_atan2() {
        for i in 0..3600 {
            let a = (i as f32 / 3600.0) * std::f32::consts::TAU;
            for r in [0.001f32, 1.0, 750.0] {
                let (x, y) = (r * a.cos(), r * a.sin());
                let want = y.atan2(x) / std::f32::consts::TAU;
                let got = atan2_turns(y, x);
                // The same angle, allowing for −½ and ½ at the seam.
                let mut d = (got - want).abs();
                if d > 0.5 {
                    d = 1.0 - d;
                }
                assert!(d < 3e-6, "{x} {y}: {got} vs {want}");
            }
        }
        assert_eq!(atan2_turns(0.0, 0.0), 0.0);
        assert_eq!(atan2_turns(f32::NAN, 1.0), 0.0);
        assert_eq!(atan2_turns(1.0, f32::NAN), 0.0);
    }

    #[test]
    fn sin_turns_is_close_to_sine() {
        for i in -2000..2000 {
            let t = i as f32 / 397.0;
            let want = (t * std::f32::consts::TAU).sin();
            assert!((sin_turns(t) - want).abs() < 0.0011, "{t}");
        }
    }

    #[test]
    fn helpers_match_std_and_never_return_nan_from_nan_input() {
        for (a, b) in [(1.0, 2.0), (-3.0, 0.5), (2.0, 2.0), (0.0, -0.0)] {
            assert_eq!(max(a, b), a.max(b));
            assert_eq!(min(a, b), a.min(b));
        }
        assert_eq!(max(f32::NAN, 1.0), 1.0);
        assert_eq!(min(f32::NAN, 1.0), 1.0);
        assert_eq!(clamp(f32::NAN, 0.0, 1.0), 0.0);
        assert_eq!(clamp(5.0, 0.0, 1.0), 1.0);
        assert_eq!(clamp(-5.0, 0.0, 1.0), 0.0);
        assert_eq!(clamp(0.25, 0.0, 1.0), 0.25);
    }
}
