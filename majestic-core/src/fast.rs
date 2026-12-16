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
