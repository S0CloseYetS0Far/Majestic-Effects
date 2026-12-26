//! Other frames: what an effect that looks at time gets from EffectCraft.
//!
//! * **WebAssembly ABI 2** hands a plug-in the layer's frames just before and after the current
//!   one ([`Neighbours`]), resampled onto the current frame's grid. Which frames those are is
//!   [`neighbour_times`]: at a frame boundary the frames one step either side, between frames
//!   the two frames that bracket the time.
//! * **External helpers** may ask for the layer at *any* layer time and for the parameters at
//!   any time ([`TimeHost`]). The native helper gives ABI 2 effects exactly the same neighbours
//!   (the same times, resampled the same way), so they render identically either way.
//!
//! The neighbours are the effect's *input* at those times: the layer with its masks and the
//! effects above this one. EffectCraft gives an adjustment layer no input at other times (its
//! input is the composition below, which it renders only for the current time). Helpers can
//! instead read *another* layer at any time through a layer parameter ([`TimeHost::layer_at`]),
//! which is how the Majestic VFX time effects work on adjustment layers: the user picks the clip.

use crate::Px;

/// One neighbouring frame: its layer time (seconds) and its pixels on the current frame's grid.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub time: f64,
    pub pixels: &'a [Px],
}

/// The frames around the current one, when the layer has pixels there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Neighbours<'a> {
    pub prev: Option<Side<'a>>,
    pub next: Option<Side<'a>>,
}

impl Neighbours<'_> {
    /// No other frames (ABI 1 hosts, adjustment layers, single frames).
    pub fn none() -> Neighbours<'static> {
        Neighbours {
            prev: None,
            next: None,
        }
    }

    /// The length of one frame in seconds, worked out from the neighbours' times around `time`.
    ///
    /// At a frame boundary the neighbours sit one frame either side (equal gaps); between frames
    /// they bracket `time` (unequal gaps that add up to one frame). An exact mid-frame time is
    /// read as a boundary, which can only overstate the step. `None` without both neighbours
    /// and with only one, its gap.
    pub fn frame_step(&self, time: f64) -> Option<f64> {
        match (self.prev, self.next) {
            (Some(p), Some(n)) => {
                let (a, b) = (time - p.time, n.time - time);
                if !(a > 0.0 && b > 0.0) {
                    return None;
                }
                Some(if (a - b).abs() <= 1e-6 * (a + b) {
                    a
                } else {
                    a + b
                })
            }
            (Some(s), None) | (None, Some(s)) => {
                let d = (s.time - time).abs();
                (d > 0.0).then_some(d)
            }
            (None, None) => None,
        }
    }
}

/// The layer times of the frames around `time` on a `fps` grid: the frame before and after it
/// at a frame boundary, the two frames that bracket it between frames. This is EffectCraft's
/// own rule for ABI 2 plug-ins (`neighbour_times` in its `plugin` crate), reproduced so the
/// helper asks for the same frames. Frame times are not exact in floating point (at NTSC rates
/// `time · fps` often lands a few ulps off an integer), so a near-integer counts as a boundary.
pub fn neighbour_times(time: f64, fps: f64) -> (f64, f64) {
    if !fps.is_finite() || fps <= 0.0 {
        return (time - 1.0 / 30.0, time + 1.0 / 30.0);
    }
    let step = 1.0 / fps;
    let at = time * fps;
    if (at - at.round()).abs() < 1e-6 {
        (time - step, time + step)
    } else {
        (at.floor() / fps, at.ceil() / fps)
    }
}

/// What an external helper can ask EffectCraft for during a render (see EffectCraft's
/// `docs/external-helpers.md`, "Callbacks during a render").
pub trait TimeHost {
    /// The effect's input at layer time `t`, resampled onto the current frame's grid; `None`
    /// when the layer has nothing there.
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>>;
    /// `use_frame(i, frame)` for the input at each of `times` ([`TimeHost::frame_at`]), in
    /// order, until it returns `false`. The helper runs it on another thread, so one frame is
    /// worked on while EffectCraft makes the next (one more than needed when it stops early).
    fn frames(&mut self, times: &[f64], use_frame: &mut (dyn FnMut(usize, Option<Vec<Px>>) -> bool + Send)) {
        for (i, t) in times.iter().enumerate() {
            let frame = self.frame_at(*t);
            if !use_frame(i, frame) {
                break;
            }
        }
    }
    /// The layer chosen in layer parameter `param` at layer time `t` (this layer's time,
    /// mapped through the composition), with its masks and effects, resampled onto the current
    /// frame's grid; `None` when no layer is chosen or it has nothing there.
    fn layer_at(&mut self, _param: &str, _t: f64) -> Option<Vec<Px>> {
        None
    }
    /// All flattened parameter values at layer time `t`.
    fn params_at(&mut self, t: f64) -> Option<Vec<f64>>;
    /// The composition's frame rate.
    fn frame_rate(&self) -> f64;
    /// The layer's source range in layer time `(first, end)`, when it has one.
    fn frame_range(&self) -> Option<(f64, f64)>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_one_frame_away_on_a_boundary_and_bracket_otherwise() {
        let (p, n) = neighbour_times(1.0, 30.0);
        assert!((p - (1.0 - 1.0 / 30.0)).abs() < 1e-12 && (n - (1.0 + 1.0 / 30.0)).abs() < 1e-12);
        let (p, n) = neighbour_times(1.01, 30.0);
        assert!((p - 30.0 / 30.0).abs() < 1e-12 && (n - 31.0 / 30.0).abs() < 1e-12);
        // NTSC: frame 1001 at 29.97 is a boundary although time·fps isn't exactly 1001.
        let fps = 30000.0 / 1001.0;
        let t = 1001.0 / fps;
        let (p, n) = neighbour_times(t, fps);
        assert!((n - p - 2.0 / fps).abs() < 1e-9);
    }

    #[test]
    fn the_frame_step_comes_from_the_neighbour_times() {
        let px = [[0.0f32; 4]; 1];
        let side = |time| Some(Side { time, pixels: &px });
        let at = |t: f64, fps: f64| {
            let (p, n) = neighbour_times(t, fps);
            Neighbours {
                prev: side(p),
                next: side(n),
            }
            .frame_step(t)
            .unwrap()
        };
        assert!((at(2.0, 25.0) - 0.04).abs() < 1e-12);
        assert!((at(2.013, 25.0) - 0.04).abs() < 1e-9, "between frames");
        assert_eq!(Neighbours::none().frame_step(1.0), None);
    }
}
