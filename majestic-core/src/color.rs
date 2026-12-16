//! Brightness, thresholds and blending on premultiplied pixels.

use crate::Px;
use crate::fast;

/// Rec. 709 luminance weights: how bright each primary looks to the eye (green most, blue
/// least). The same weights sRGB uses.
pub const LUMA_709: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Luminance of a straight (not premultiplied) colour.
pub fn luma(rgb: [f32; 3]) -> f32 {
    LUMA_709[0] * rgb[0] + LUMA_709[1] * rgb[1] + LUMA_709[2] * rgb[2]
}

/// The straight colour of a premultiplied pixel: colour ÷ alpha (black where it's transparent).
pub fn unpremultiply(p: Px) -> [f32; 3] {
    if p[3] <= 1e-6 {
        return [0.0; 3];
    }
    [p[0] / p[3], p[1] / p[3], p[2] / p[3]]
}

/// How the brightness that a threshold compares against is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brightness {
    /// Rec. 709 luminance: perceived brightness. A saturated blue barely glows.
    Luma,
    /// The brightest of R, G, B: every vivid colour can glow, as it does in a camera.
    MaxChannel,
}

impl Brightness {
    pub fn of(self, rgb: [f32; 3]) -> f32 {
        match self {
            Brightness::Luma => luma(rgb),
            Brightness::MaxChannel => fast::max(fast::max(rgb[0], rgb[1]), rgb[2]),
        }
    }
}

/// How much of a colour of brightness `b` passes a threshold `thr` with a soft knee of
/// half-width `knee` (all on the 0–1 scale, `b` may exceed 1 in 32 bpc): a factor to multiply
/// the colour by.
///
/// A hard threshold (`b > thr ? b − thr : 0`) makes glows pop on and off as a pixel crosses it.
/// The soft knee replaces the corner of that curve, between `thr − knee` and `thr + knee`, by a
/// parabola that joins both straight parts smoothly:
///
/// ```text
///            0                          for b ≤ thr − knee
/// out(b) =   (b − thr + knee)² / 4knee  for thr − knee < b < thr + knee
///            b − thr                    for b ≥ thr + knee
/// ```
///
/// (at `b = thr + knee` the parabola gives `(2knee)² / 4knee = knee = b − thr`, so the curve is
/// continuous, and its slope there is 1, like the straight part's). This is the well-known
/// "soft threshold" used for camera-like bloom in real-time renderers. Dividing `out(b)` by `b`
/// turns it into a factor that keeps the pixel's hue.
pub fn soft_threshold(b: f32, thr: f32, knee: f32) -> f32 {
    if !(b.is_finite() && b > 0.0) {
        return 0.0;
    }
    let knee = fast::max(knee, 1e-5);
    let soft = fast::clamp(b - thr + knee, 0.0, 2.0 * knee);
    let soft = soft * soft / (4.0 * knee);
    let out = fast::max(fast::max(soft, b - thr), 0.0);
    out / fast::max(b, 1e-5)
}

/// Blend modes for laying a premultiplied light layer `g` over a premultiplied pixel `o`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Light adds up: `o + g`. Physically right for light, and keeps over-range (HDR) values in
    /// 32 bpc projects; can clip to white in 8 bpc.
    Add,
    /// `o + g − o·g`: like projecting two slides onto one screen. It never lifts a pixel past
    /// white, so it is gentler on already bright pixels.
    Screen,
}

/// `g` laid over `o` with `mode`. Alpha always combines like Screen (`a + b − ab`), the
/// standard "union" of two coverages, so light can also spill onto transparent areas.
pub fn blend(o: Px, g: Px, mode: Blend) -> Px {
    let a = fast::clamp(o[3] + g[3] - o[3] * g[3], 0.0, 1.0);
    match mode {
        Blend::Add => [o[0] + g[0], o[1] + g[1], o[2] + g[2], a],
        Blend::Screen => {
            // The premultiplied form of Screen from the W3C compositing spec is
            // result = Sc + Dc − Sc·Dc = Dc + Sc·(1 − Dc). Written that way it reads "the light
            // fills the room left above the picture". Two guards for 32 bpc values:
            // the light is capped at 1 (Screen never lifts a pixel past white; use Add for
            // over-range light), and the room left is never negative, so an over-range pixel
            // is never darkened. In the 0–1 range this is exactly Screen.
            let s = |x: f32, y: f32| x + fast::clamp(y, 0.0, 1.0) * fast::max(1.0 - x, 0.0);
            [s(o[0], g[0]), s(o[1], g[1]), s(o[2], g[2]), a]
        }
    }
}

/// The coverage (alpha) to give light of premultiplied colour `rgb` when it lands on
/// transparent pixels: its brightest channel, clamped to 0..1. Light of colour (1, 0.5, 0) at
/// 20 % then shows as that colour at 20 % opacity, which over black is exactly 0.2 × the colour.
pub fn light_alpha(rgb: [f32; 3]) -> f32 {
    fast::clamp(fast::max(fast::max(rgb[0], rgb[1]), rgb[2]), 0.0, 1.0)
}

/// Linear interpolation between pixels: `a` at `t = 0`, `b` at `t = 1`.
pub fn mix(a: Px, b: Px, t: f32) -> Px {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_threshold_is_continuous_and_zero_below() {
        let (thr, knee) = (0.6, 0.15);
        assert_eq!(soft_threshold(0.3, thr, knee), 0.0);
        let mut last = 0.0;
        for i in 1..=300 {
            let b = i as f32 / 100.0;
            let out = soft_threshold(b, thr, knee) * b;
            assert!(out >= last - 1e-6, "monotonic at {b}");
            assert!((out - last).abs() < 0.02, "no jumps at {b}");
            last = out;
        }
        // Far above the knee it is exactly b − thr.
        assert!((soft_threshold(2.0, thr, knee) * 2.0 - 1.4).abs() < 1e-5);
        // A hostile input gives nothing rather than NaN.
        assert_eq!(soft_threshold(f32::NAN, thr, knee), 0.0);
    }

    #[test]
    fn screen_stays_in_range_and_add_keeps_hdr() {
        let o = [0.8, 0.2, 0.0, 1.0];
        let g = [0.5, 0.5, 0.5, 0.5];
        let s = blend(o, g, Blend::Screen);
        assert!(s.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!((s[0] - 0.9).abs() < 1e-6);
        let a = blend([2.0, 0.0, 0.0, 1.0], g, Blend::Add);
        assert!((a[0] - 2.5).abs() < 1e-6, "Add keeps over-range values");
        // Screen never darkens, also above 1, and leaves a pixel alone when there's no light.
        let s = blend([2.0, 0.5, 0.0, 1.0], [0.0; 4], Blend::Screen);
        assert_eq!(s, [2.0, 0.5, 0.0, 1.0]);
        let s = blend([2.0, 0.5, 0.0, 1.0], [3.0, 0.5, 3.0, 1.0], Blend::Screen);
        assert_eq!(
            [s[0], s[1], s[2]],
            [2.0, 0.75, 1.0],
            "over-range light is capped at white"
        );
        // Light on a transparent pixel gets the light's coverage.
        let t = blend([0.0; 4], [0.2, 0.1, 0.0, 0.2], Blend::Add);
        assert_eq!(t, [0.2, 0.1, 0.0, 0.2]);
    }
}
