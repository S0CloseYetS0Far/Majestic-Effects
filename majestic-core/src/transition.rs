//! Shared pieces of the Majestic VFX transitions.
//!
//! EffectCraft's WebAssembly plug-ins see only their own layer, so a Majestic VFX transition works
//! like the transitions built into compositing apps: *Transition Completion* 0 % leaves the
//! layer untouched, 100 % makes it fully transparent, and in between the layer goes away in the
//! effect's own way, revealing whatever is below it. To bring a layer **in**, keyframe 100 % →
//! 0 %.
//!
//! ## Threshold reveals
//!
//! Wipes and dissolves give every pixel a **reveal value** `s` in 0–1: the point of the
//! transition at which that pixel disappears (a linear wipe uses the position along the wipe
//! direction, a dissolve uses noise). With progress `p` in 0–1, the pixel is kept where
//! `d = s − th > 0`, with the threshold
//!
//! ```text
//! th = p·(1 + 2m) − m
//! ```
//!
//! where the margin `m` is how far the soft edge (and any edge decoration) reaches in `s`. At
//! `p = 0` every pixel has `d ≥ m` (untouched: not even the soft edge shows), at `p = 1` every
//! pixel has `d ≤ −m` (gone), so the end points are exact whatever the softness, and in between
//! the edge sweeps through 0–1 at a steady rate.
//!
//! The soft edge is a smoothstep across `d = −soft/2 … soft/2` ([`keep`]).

use crate::fast;
use crate::params::{ParamDef, slider};

/// The *Transition Completion* parameter every Majestic VFX transition has (id `progress`).
pub const PROGRESS: ParamDef = slider(
    "progress",
    "Transition Completion",
    0.0,
    0.0,
    100.0,
    0.0,
    100.0,
    1,
);

/// The threshold for progress `p` (0–1) and margin `m` (see the module docs). The margin is
/// padded by a hair ([`MIN_MARGIN`], plus 0.01 % against rounding), so even a hard edge keeps
/// `s = 0` at `p = 0` and removes `s = 1` at `p = 1` exactly.
#[inline(always)]
pub fn threshold(p: f32, margin: f32) -> f32 {
    let m = fast::max(margin, 0.0) * 1.0001 + MIN_MARGIN;
    p * (1.0 + 2.0 * m) - m
}

/// The smallest margin [`threshold`] uses.
pub const MIN_MARGIN: f32 = 1e-4;

/// How much of a pixel `d` past the threshold is kept, 0–1: a smoothstep from `d = −soft/2`
/// (gone) to `d = soft/2` (kept). A softness of 0 is a hard edge.
#[inline(always)]
pub fn keep(d: f32, soft: f32) -> f32 {
    if soft <= 0.0 {
        return if d > 0.0 { 1.0 } else { 0.0 };
    }
    let t = fast::clamp(d / soft + 0.5, 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Progress from the *Transition Completion* value in percent, 0–1.
pub fn progress(percent: f64) -> f32 {
    if percent.is_finite() {
        (percent / 100.0).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// The smooth bump `(1 − t²)²` on `|t| < 1`, 0 outside: edge glows and bands.
#[inline(always)]
pub fn bump(t: f32) -> f32 {
    let q = 1.0 - t * t;
    if q > 0.0 { q * q } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_points_are_exact_for_any_margin() {
        for m in [0.0f32, 0.01, 0.3, 2.0] {
            for s in [0.0f32, 0.25, 1.0] {
                let soft = m * 2.0;
                assert_eq!(
                    keep(s - threshold(0.0, m), soft),
                    1.0,
                    "p = 0, s = {s}, m = {m}"
                );
                assert_eq!(
                    keep(s - threshold(1.0, m), soft),
                    0.0,
                    "p = 1, s = {s}, m = {m}"
                );
            }
        }
    }

    #[test]
    fn the_edge_sweeps_steadily() {
        // With margin m, the edge passes s at p = (s + m) / (1 + 2m).
        let m = 0.1f32;
        for s in [0.0f32, 0.3, 0.9] {
            let p = (s + m) / (1.0 + 2.0 * m);
            assert!((threshold(p, m) - s).abs() < 1e-3);
            assert!((keep(s - threshold(p, m), 0.2) - 0.5).abs() < 1e-2);
        }
        assert!(keep(0.05, 0.2) > 0.5 && keep(-0.05, 0.2) < 0.5);
        assert_eq!(keep(0.0, 0.0), 0.0);
        assert_eq!(progress(f64::NAN), 0.0);
        assert_eq!(progress(150.0), 1.0);
        assert_eq!(bump(0.0), 1.0);
        assert_eq!(bump(1.5), 0.0);
    }
}
