//! # M_CameraFlare
//!
//! A procedural lens flare: the light a bright source makes inside a camera lens. Nothing is
//! sampled from the picture: every element is drawn from a formula and added over the layer.
//!
//! ## How it works
//!
//! All sizes are in units `u` = 1/1000 of the buffer's diagonal × *Size*, so the flare keeps
//! its proportions in any composition and at any preview resolution. `(dx, dy)` is a pixel's
//! offset from the *Light Position* and `r = √(dx² + dy²)` its distance.
//!
//! 1. **Glow.** Light scattered by the glass and the sensor, strongest at the source. The
//!    profile is a sum of three falloffs (a tight Gaussian hot spot, `exp(−(r/10u)²)`, and two
//!    exponential haloes, `0.35·exp(−r/45u)` and `0.08·exp(−r/160u)`), multiplied by the window
//!    `(1 − ρ²)²` with `ρ = r / 450u` so it reaches exactly 0 at 450u. It is tabulated once
//!    per frame (1024 entries, linear interpolation), so a pixel costs a table read instead of
//!    three `exp` calls.
//! 2. **Star rays.** Diffraction spikes from the aperture blades: *Star Rays* half-lines from the
//!    source at angles `Rotation + k·360°/N`. For each, `along = dx·cos θ + dy·sin θ` and
//!    `across = −dx·sin θ + dy·cos θ`; the ray's brightness is a Lorentzian across it,
//!    `w² / (w² + d²)` (`d = |across|` beside the ray and `d = r` behind the source, which joins
//!    up continuously at the source), times `(1 − along/L)²` along it, so it fades out at its
//!    length `L`. Each ray's length varies a little, from the *Seed*. The Lorentzian's tail never
//!    quite reaches 0, so it is multiplied by the window `1 − across²/(400·w²)`, which ends it
//!    smoothly at 20 widths (where it is below 1/400 of its peak anyway): pixels farther from a
//!    ray skip it after one dot product.
//! 3. **Anamorphic streak.** Anamorphic lenses squeeze the picture horizontally, which stretches
//!    bright points into a horizontal line: the same Lorentzian across (`d = |dy|`) and falloff
//!    along (`|dx|`), in its own (usually blue) *Streak Color*.
//! 4. **Halo.** A thin ring around the source (light reflected between lens elements). Its
//!    profile is the smooth bump `(1 − t²)²` for `|t| < 1`, `t = (r − R)/width`. With *Color
//!    Dispersion* the red, green and blue rings have slightly different radii
//!    (`R·(1 ± 0.08·dispersion)`), since glass bends short wavelengths more: a rainbow edge.
//! 5. **Ghosts.** Reflections between lens surfaces form out-of-focus images of the aperture
//!    lined up on the axis through the source and the lens centre: ghost `i` sits at
//!    `P = S + (C − S)·tᵢ` (`S` the source, `C` the *Lens Center*; `t = 1` is the centre and
//!    `t = 2` the mirror image of the source), so the ghosts swing across the frame as the
//!    light moves. Each has a seeded position, size, tint and strength. Its shape is the
//!    aperture: round, or a regular polygon with 5–8 blades, measured as
//!    `ρ = max_k(dx·nₖ) / apothem` over the blade normals `nₖ` (`ρ = 1` exactly on the polygon's
//!    edge), with a smoothstep soft edge, a slightly brighter rim, and per-channel sizes for
//!    dispersion. Some ghosts are hollow rings.
//! 6. **Flicker.** The brightness is scaled by `1 − Flicker·n(t)`, where `n` is smooth 1D value
//!    noise over time: seeded random values at whole steps of `t·Flicker Speed`, joined with
//!    smoothstep curves.
//! 7. **Triggers.** A light near a frame edge (*Edge Zone*, on either side of it) or near the
//!    *Lens Center* (*Center Radius*) can flare brighter and bigger, by the *Edge* and *Center*
//!    brightness and size.
//! 8. **Blur.** *Blur Flare* draws the flare averaged into blocks and blurs that.
//! 9. **Composite.** The flare is light, so it is added (or screened) over the layer like
//!    M_LightRays' rays; *Flare Only* outputs just the flare.
//!
//! ## Bounds
//!
//! The flare is drawn inside the layer's buffer. Apply it to an **adjustment layer** (or a
//! black solid set to Add) to flare the whole composition; on text layers the buffer is the
//! composition already. The Light Position may be outside the frame: the ghosts and rays still
//! cross it, as with a light just out of shot.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Blend, blend, light_alpha};
use majestic_core::fast;
use majestic_core::noise::{hash2, unit};
use majestic_core::finish::{ADD_FIRST, LIGHT};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const APERTURES: &[&str] = &["Round", "5 Blades", "6 Blades", "7 Blades", "8 Blades"];

const OWN: &[ParamDef] = &[
    point("source", "Light Position", [0.3, 0.3]),
    point("center", "Lens Center", [0.5, 0.5]),
    slider(
        "brightness",
        "Brightness",
        100.0,
        0.0,
        1000.0,
        0.0,
        300.0,
        1,
    ),
    // Percent; 100 % = units of 1/1000 of the frame diagonal.
    slider("size", "Size", 100.0, 1.0, 1000.0, 10.0, 300.0, 1),
    color("color", "Light Color", [1.0, 0.86, 0.7, 1.0]),
    slider("glow", "Glow", 100.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider("rays", "Star Rays", 6.0, 0.0, 32.0, 0.0, 16.0, 0),
    slider("rayLength", "Ray Length", 100.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider(
        "rayStrength",
        "Ray Strength",
        100.0,
        0.0,
        1000.0,
        0.0,
        300.0,
        1,
    ),
    angle("rotation", "Rotation", 15.0),
    slider(
        "streak",
        "Anamorphic Streak",
        40.0,
        0.0,
        1000.0,
        0.0,
        300.0,
        1,
    ),
    slider(
        "streakLength",
        "Streak Length",
        100.0,
        0.0,
        1000.0,
        0.0,
        300.0,
        1,
    ),
    color("streakColor", "Streak Color", [0.45, 0.65, 1.0, 1.0]),
    slider("halo", "Halo", 30.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider("ghosts", "Ghosts", 100.0, 0.0, 1000.0, 0.0, 300.0, 1),
    slider("ghostCount", "Ghost Count", 7.0, 0.0, 32.0, 0.0, 16.0, 0),
    popup("aperture", "Aperture Shape", APERTURES, 2),
    slider(
        "dispersion",
        "Color Dispersion",
        50.0,
        0.0,
        200.0,
        0.0,
        200.0,
        1,
    ),
    slider("seed", "Seed", 1.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    slider("flicker", "Flicker", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Changes per second.
    slider(
        "flickerSpeed",
        "Flicker Speed",
        8.0,
        0.0,
        60.0,
        0.0,
        30.0,
        1,
    ),
    popup("blend", "Blend Mode", ADD_FIRST, 0),
    popup("output", "Output", &["Composite", "Flare Only"], 0),
    checkbox("track", "Track Brightest Spot", false),
    slider("trackThreshold", "Track Threshold %", 60.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("flickerRandom", "Flicker Randomness %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("gamma", "Flare Gamma", 1.0, 0.1, 10.0, 0.2, 4.0, 2),
    color("hotspotColor", "Hotspot Color", [1.0, 1.0, 1.0, 1.0]),
    slider("hotspotSize", "Hotspot Size %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("rayThickness", "Ray Thickness %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("otherBright", "Other Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("otherColor", "Other Color", [1.0, 1.0, 1.0, 1.0]),
    slider("otherWidth", "Other Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("relHeight", "Relative Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    // Percent of the frame width.
    slider("blurFlare", "Blur Flare %", 0.0, 0.0, 50.0, 0.0, 5.0, 2),
    slider("edgeBright", "Edge Brightness %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("edgeScale", "Edge Size %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("edgeZone", "Edge Zone %", 30.0, 0.0, 200.0, 0.0, 100.0, 1),
    slider("edgeFalloff", "Edge Falloff", 2.0, 0.01, 20.0, 0.1, 8.0, 2),
    slider("edgeShift", "Edge Shift Out %", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
    checkbox("edgeOneWay", "Edge Stays Outside", false),
    slider("centerBright", "Center Brightness %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("centerScale", "Center Size %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("centerRadius", "Center Radius %", 30.0, 0.0, 200.0, 0.0, 100.0, 1),
    slider("centerFalloff", "Center Falloff", 1.0, 0.01, 20.0, 0.1, 8.0, 2),
    slider("trackShiftX", "Track Shift X %", 0.0, -200.0, 200.0, -50.0, 50.0, 1),
    slider("trackShiftY", "Track Shift Y %", 0.0, -200.0, 200.0, -50.0, 50.0, 1),
    checkbox("trackColor", "Track Color", false),
    // Added in 1.24: flares on the brightest spots, not only the first.
    slider("trackSpots", "Track Spots", 1.0, 1.0, 4.0, 1.0, 4.0, 0),
    // Percent of the frame width the picture is softened by before looking for the spots.
    slider("trackBlur", "Track Blur %", 0.0, 0.0, 50.0, 0.0, 10.0, 1),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.cameraflare",
    name: "M_CameraFlare",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Procedural lens flare: glow, star rays, anamorphic streak, halo ring and aperture-shaped ghosts along the lens axis, with dispersion and flicker.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Glow table size, and the glow's reach in units `u`.
const GLOW_N: usize = 1024;
const GLOW_REACH: f64 = 450.0;
/// Halo radius and half-width, in `u`.
const HALO_RADIUS: f32 = 260.0;
const HALO_WIDTH: f32 = 22.0;
/// Ray and streak lengths at 100 %, and their half-widths, in `u`.
const RAY_LENGTH: f32 = 300.0;
const RAY_WIDTH: f32 = 1.2;
const STREAK_LENGTH: f32 = 700.0;
const STREAK_WIDTH: f32 = 1.6;
/// Thinnest line, in buffer pixels: thinner lines would flicker between pixels.
const MIN_WIDTH: f32 = 0.6;
/// Lines end where their Lorentzian has fallen to 1/CUT of its peak (see [`window`]).
const CUT: f32 = 400.0;
/// Base ghost radius, in `u`.
const GHOST_RADIUS: f32 = 45.0;
/// Soft edge of the ghosts, as a fraction of their radius.
const GHOST_SOFT: f32 = 0.12;

/// The glow profile at distance `r` (in `u`), before the Glow amount (see the module docs).
pub fn glow_profile(r: f64) -> f64 {
    let rho = r / GLOW_REACH;
    if rho >= 1.0 {
        return 0.0;
    }
    let window = (1.0 - rho * rho).powi(2);
    ((-(r / 10.0).powi(2)).exp() + 0.35 * (-r / 45.0).exp() + 0.08 * (-r / 160.0).exp()) * window
}

/// The window `1 − d²/(CUT·w²)` that takes a line's Lorentzian `w²/(w² + d²)` smoothly to
/// exactly 0 at `d² = CUT·w²` (where it is 1/401 of its peak anyway): pixels farther from the
/// line can then skip it without a visible edge. `inv_cut` is `1/(CUT·w²)`.
#[inline(always)]
fn window(d2: f32, inv_cut: f32) -> f32 {
    1.0 - d2 * inv_cut
}

/// The smooth bump `(1 − t²)²` on `|t| < 1`.
#[inline(always)]
fn bump(t: f32) -> f32 {
    let q = 1.0 - t * t;
    if q > 0.0 { q * q } else { 0.0 }
}

/// `3t² − 2t³` of `t` clamped to 0..1.
#[inline(always)]
fn smooth01(t: f32) -> f32 {
    let t = fast::clamp(t, 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A colour from hue (turns), saturation and value 1 (the standard HSV hexcone).
fn hue_rgb(h: f32, s: f32) -> [f32; 3] {
    let h6 = (h - h.floor()) * 6.0;
    let c = |k: f32| {
        // Distance from this channel's hue, 0..3 around the wheel.
        let d = (h6 - k).abs();
        let d = if d > 3.0 { 6.0 - d } else { d };
        let pure = fast::clamp(2.0 - d, 0.0, 1.0);
        1.0 - s + s * pure
    };
    [c(0.0), c(2.0), c(4.0)]
}

/// One star ray: direction, 1 / length, strength.
#[derive(Clone, Copy, Debug)]
struct Ray {
    cos: f32,
    sin: f32,
    inv_len: f32,
    peak: f32,
}

/// One ghost, with its position for this frame.
#[derive(Clone, Copy, Debug)]
pub struct Ghost {
    pub center: [f32; 2],
    pub radius: f32,
    pub color: [f32; 3],
    pub hollow: bool,
}

/// The seeded ghost layout: (position along the axis `t`, radius in `u`, tint, strength,
/// hollow) for each of `count` ghosts.
pub fn ghost_layout(seed: u32, count: usize) -> Vec<(f32, f32, [f32; 3], f32, bool)> {
    (0..count as u32)
        .map(|i| {
            let r = |k: u32| unit(hash2(i, k, seed ^ 0x6a09_e667));
            let t = 0.15 + 2.15 * r(0);
            let size = 0.25 + 1.5 * r(1) * r(1);
            let tint = hue_rgb(r(2), 0.35 + 0.4 * r(3));
            let strength = 0.06 + 0.16 * r(4);
            (t, size, tint, strength, r(5) < 0.35)
        })
        .collect()
}

/// Everything about this frame's flare that doesn't depend on the pixel.
pub struct Flare {
    source: [f32; 2],
    /// Light colour × brightness.
    light: [f32; 3],
    /// The hot spot's colour × brightness.
    hot: [f32; 3],
    /// Whether the hot spot's colour differs from the light's.
    tinted: bool,
    /// 1 / relative height: vertical distances are multiplied by it.
    squash: f32,
    glow: Vec<f32>,
    /// Table entries per buffer pixel of distance; distances past the table are unlit.
    glow_scale: f32,
    rays: Vec<Ray>,
    ray_w2: f32,
    /// `1 / (CUT·w²)`: the window `1 − d²/(CUT·w²)` ends the ray's Lorentzian at `d² = CUT·w²`.
    ray_inv_cut: f32,
    /// Beyond this squared distance from the source no ray reaches.
    ray_reach2: f32,
    streak: [f32; 3],
    streak_w2: f32,
    streak_inv_cut: f32,
    streak_inv_len: f32,
    has_streak: bool,
    has_halo: bool,
    halo: [f32; 3],
    halo_r: [f32; 3],
    halo_inv_w: f32,
    /// The halo is lit only within this distance of the green ring.
    halo_extent: f32,
    ghosts: Vec<Ghost>,
    /// Blade normals and the factor turning `max dot / radius` into ρ.
    normals: Vec<[f32; 2]>,
    inv_apothem: f32,
    /// Per-channel radius factors for dispersion.
    ghost_k: [f32; 3],
    /// Ghosts this far beyond their radius (as a factor) are skipped.
    ghost_reach: f32,
}

/// Smooth value noise over time in 0..1 (see the module docs).
pub fn flicker_noise(t: f64, seed: u32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let f = t.floor();
    let i = f as i64 as u32;
    let s = smooth01((t - f) as f32);
    let (a, b) = (
        unit(hash2(i, 0x9e37, seed)),
        unit(hash2(i.wrapping_add(1), 0x9e37, seed)),
    );
    a + (b - a) * s
}

impl Flare {
    /// This frame's flare for a `w × h` buffer, or `None` when nothing would be drawn.
    pub fn new(p: &Params, w: usize, h: usize, time: f64) -> Option<Flare> {
        Flare::with_source(p, w, h, time, None, [1.0; 3])
    }

    /// [`Flare::new`] with the light at `source` (buffer pixels) instead of *Light Position*,
    /// its colour multiplied by `tint`.
    pub fn with_source(p: &Params, w: usize, h: usize, time: f64, source: Option<[f64; 2]>, tint: [f32; 3]) -> Option<Flare> {
        let (wf, hf) = (w as f64, h as f64);
        let diag = (wf * wf + hf * hf).sqrt();
        let mut s = source.unwrap_or_else(|| p.point("source", [wf, hf]));
        let mut c = p.point("center", [wf, hf]);
        if !(s.iter().chain(&c).all(|v| v.is_finite())) {
            return None;
        }
        // Keep the points within ten frame diagonals: far enough that the flare is out of
        // shot, near enough that f32 distances stay exact.
        for v in s.iter_mut().chain(c.iter_mut()) {
            *v = v.clamp(-10.0 * diag, 11.0 * diag);
        }
        let seed = p.f("seed") as u32;
        let flicker = (p.f("flicker") / 100.0) as f32;
        let flick = if flicker > 0.0 {
            let t = time * p.f("flickerSpeed");
            let random = (p.f("flickerRandom") / 100.0) as f32;
            // A regular beat, one per change, under the random one.
            let beat = if t.is_finite() { 0.5 - 0.5 * (std::f64::consts::TAU * t.fract()).cos() as f32 } else { 0.0 };
            1.0 - flicker * (beat + (flicker_noise(t, seed) - beat) * random)
        } else {
            1.0
        };
        let (bright_by, size_by) = triggers(p, s, c, wf, hf);
        let unit_px = diag / 1000.0 * p.f("size") / 100.0 * size_by;
        let u = unit_px as f32;
        if u.is_nan() || u <= 0.0 {
            return None;
        }
        let gain = (p.f("brightness") / 100.0) as f32 * flick * bright_by as f32;
        if gain.is_nan() || gain <= 0.0 {
            return None;
        }
        let lc = p.color("color");
        let light: [f32; 3] = std::array::from_fn(|i| lc[i] * gain * tint[i]);
        let hc = p.color("hotspotColor");
        let hot: [f32; 3] = std::array::from_fn(|i| light[i] * hc[i]);
        let oc = p.color("otherColor");
        let ob = (p.f("otherBright") / 100.0) as f32;
        let other: [f32; 3] = std::array::from_fn(|i| oc[i] * ob);
        let wide = (p.f("otherWidth") / 100.0) as f32;

        // Glow table, in buffer pixels: entry i is distance i / glow_scale.
        let glow_amount = p.f("glow") / 100.0;
        let reach_px = GLOW_REACH * unit_px * p.f("hotspotSize") / 100.0;
        let glow: Vec<f32> = if glow_amount > 0.0 && reach_px > 0.0 {
            (0..=GLOW_N)
                .map(|i| (glow_profile(i as f64 / GLOW_N as f64 * GLOW_REACH) * glow_amount) as f32)
                .collect()
        } else {
            Vec::new()
        };
        let glow_scale = (GLOW_N as f64 / reach_px) as f32;

        // Rays.
        let n_rays = p.f("rays").round() as usize;
        let ray_strength = (p.f("rayStrength") / 100.0) as f32;
        let ray_len = (p.f("rayLength") / 100.0) as f32 * RAY_LENGTH * u;
        let rot = p.f("rotation").to_radians();
        let thick = (p.f("rayThickness") / 100.0) as f32;
        let rays = if n_rays > 0 && ray_strength > 0.0 && ray_len > 0.0 && thick > 0.0 {
            (0..n_rays)
                .map(|k| {
                    let a = rot + k as f64 * std::f64::consts::TAU / n_rays as f64;
                    let vary = 0.7 + 0.3 * unit(hash2(k as u32, 0x5bd1, seed));
                    Ray {
                        cos: a.cos() as f32,
                        sin: a.sin() as f32,
                        inv_len: 1.0 / (ray_len * vary),
                        peak: ray_strength * 0.5,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let ray_w = fast::max(RAY_WIDTH * u * thick, MIN_WIDTH);

        // Streak.
        let sc = p.color("streakColor");
        let st = (p.f("streak") / 100.0) as f32 * gain * 0.6;
        let streak_len = (p.f("streakLength") / 100.0) as f32 * STREAK_LENGTH * u;
        let streak = if streak_len > 0.0 && wide > 0.0 {
            std::array::from_fn(|i| sc[i] * st * other[i] * tint[i])
        } else {
            [0.0; 3]
        };
        let streak_w = fast::max(STREAK_WIDTH * u * wide, MIN_WIDTH);

        // Halo.
        let disp = (p.f("dispersion") / 100.0) as f32;
        let ha = (p.f("halo") / 100.0) as f32 * 0.25;
        let halo: [f32; 3] = if wide > 0.0 { std::array::from_fn(|i| light[i] * ha * other[i]) } else { [0.0; 3] };
        let halo_w = fast::max(HALO_WIDTH * u * wide, MIN_WIDTH);
        let hr = HALO_RADIUS * u;
        let halo_r = [hr * (1.0 + 0.08 * disp), hr, hr * (1.0 - 0.08 * disp)];

        // Ghosts.
        let ga = (p.f("ghosts") / 100.0) as f32;
        let n_ghosts = if ga > 0.0 && wide > 0.0 {
            p.f("ghostCount").round() as usize
        } else {
            0
        };
        let axis = [(c[0] - s[0]) as f32, (c[1] - s[1]) as f32];
        let ghosts = ghost_layout(seed, n_ghosts)
            .into_iter()
            .map(|(t, size, hue, strength, hollow)| {
                let k = strength * ga;
                Ghost {
                    center: [s[0] as f32 + axis[0] * t, s[1] as f32 + axis[1] * t],
                    radius: fast::max(GHOST_RADIUS * size * u * wide, 0.5),
                    color: std::array::from_fn(|i| light[i] * hue[i] * other[i] * k),
                    hollow,
                }
            })
            .collect();
        let blades = match p.e("aperture") {
            0 => 0,
            i => i + 4,
        };
        let normals: Vec<[f32; 2]> = (0..blades)
            .map(|k| {
                // Rotated half a blade from the rays, so a polygon's corners point along them.
                let a = rot + (k as f64 + 0.5) * std::f64::consts::TAU / blades as f64;
                [a.cos() as f32, a.sin() as f32]
            })
            .collect();
        let inv_apothem = if blades > 0 {
            1.0 / (std::f64::consts::PI / blades as f64).cos() as f32
        } else {
            1.0
        };
        let ghost_k = [1.0 + 0.03 * disp, 1.0, 1.0 - 0.03 * disp];
        let ghost_reach = (1.0 + 0.03 * disp) * inv_apothem;

        Some(Flare {
            source: [s[0] as f32, s[1] as f32],
            light,
            hot,
            tinted: hot != light,
            squash: (100.0 / p.f("relHeight").max(1.0)) as f32,
            glow,
            glow_scale,
            rays,
            ray_w2: ray_w * ray_w,
            ray_inv_cut: 1.0 / (CUT * ray_w * ray_w),
            ray_reach2: (ray_len * ray_len + CUT * ray_w * ray_w) * 1.01,
            streak,
            streak_w2: streak_w * streak_w,
            streak_inv_cut: 1.0 / (CUT * streak_w * streak_w),
            streak_inv_len: if streak_len > 0.0 {
                1.0 / streak_len
            } else {
                0.0
            },
            has_streak: streak.iter().any(|c| *c != 0.0),
            has_halo: halo.iter().any(|c| *c != 0.0),
            halo,
            halo_r,
            halo_inv_w: 1.0 / halo_w,
            halo_extent: halo_w + 0.08 * disp * hr,
            ghosts,
            normals,
            inv_apothem,
            ghost_k,
            ghost_reach,
        })
    }

    /// The flare's light (linear RGB) at buffer point (`x`, `y`).
    pub fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let mut out = self.base_at(x, y);
        if self.tinted {
            let (dx, dy) = (x - self.source[0], (y - self.source[1]) * self.squash);
            if let Some(&g) = self.glow.get(((dx * dx + dy * dy).sqrt() * self.glow_scale) as usize) {
                for ((o, hot), light) in out.iter_mut().zip(self.hot).zip(self.light) {
                    *o += (hot - light) * g;
                }
            }
        }
        for g in &self.ghosts {
            self.add_ghost(g, x, y, &mut out);
        }
        out
    }

    /// Everything but the ghosts at (`x`, `y`).
    #[inline(always)]
    pub fn base_at(&self, x: f32, y: f32) -> [f32; 3] {
        let (dx, dy) = (x - self.source[0], (y - self.source[1]) * self.squash);
        let r2 = dx * dx + dy * dy;
        let r = r2.sqrt();
        let mut k = 0.0f32;

        // Glow.
        if let Some(last) = self.glow.len().checked_sub(1) {
            let f = r * self.glow_scale;
            let i = f as usize;
            if i < last
                && let (Some(a), Some(b)) = (self.glow.get(i), self.glow.get(i + 1))
            {
                k += a + (b - a) * (f - i as f32);
            }
        }
        // Rays. Each is windowed by its distance across, so most rays are skipped after one
        // dot product; behind the source the distance to the ray is `r`.
        if r2 < self.ray_reach2 && !self.rays.is_empty() {
            let behind = self.ray_w2 / (self.ray_w2 + r2);
            let one = |ray: &Ray, along: f32, across: f32, win: f32| {
                if along <= 0.0 {
                    ray.peak * behind * win
                } else {
                    let f = 1.0 - along * ray.inv_len;
                    if f > 0.0 { ray.peak * f * f * win * self.ray_w2 / (self.ray_w2 + across * across) } else { 0.0 }
                }
            };
            // With an even count the second half of the rays points opposite the first: both
            // lie on one line, so its distance is worked out once.
            let even = self.rays.len() % 2 == 0;
            let (first, second) = self.rays.split_at(if even { self.rays.len() / 2 } else { self.rays.len() });
            for (i, ray) in first.iter().enumerate() {
                let across = dy * ray.cos - dx * ray.sin;
                let win = window(across * across, self.ray_inv_cut);
                if win <= 0.0 {
                    continue;
                }
                let along = dx * ray.cos + dy * ray.sin;
                k += one(ray, along, across, win);
                if let Some(other) = second.get(i) {
                    k += one(other, -along, across, win);
                }
            }
        }
        let mut out = [self.light[0] * k, self.light[1] * k, self.light[2] * k];

        // Streak.
        let f = 1.0 - dx.abs() * self.streak_inv_len;
        let win = window(dy * dy, self.streak_inv_cut);
        if self.has_streak && f > 0.0 && win > 0.0 {
            let s = f * f * win * self.streak_w2 / (self.streak_w2 + dy * dy);
            for (o, c) in out.iter_mut().zip(self.streak) {
                *o += c * s;
            }
        }
        // Halo, one ring per channel.
        if self.has_halo && (r - self.halo_r[1]).abs() < self.halo_extent {
            for ((o, c), rc) in out.iter_mut().zip(self.halo).zip(self.halo_r) {
                *o += c * bump((r - rc) * self.halo_inv_w);
            }
        }
        out
    }

    /// Ghost `g`'s light at (`x`, `y`) added to `out`.
    #[inline(always)]
    fn add_ghost(&self, g: &Ghost, x: f32, y: f32, out: &mut [f32; 3]) {
        {
            let (gx, gy) = (x - g.center[0], (y - g.center[1]) * self.squash);
            let reach = g.radius * self.ghost_reach;
            if gx * gx + gy * gy >= reach * reach {
                return;
            }
            let rho = if self.normals.is_empty() {
                (gx * gx + gy * gy).sqrt() / g.radius
            } else {
                let mut m = f32::MIN;
                for n in &self.normals {
                    m = fast::max(m, gx * n[0] + gy * n[1]);
                }
                m * self.inv_apothem / g.radius
            };
            for ((o, c), kc) in out.iter_mut().zip(g.color).zip(self.ghost_k) {
                let q = rho / kc;
                let edge = 1.0 - smooth01((q - (1.0 - GHOST_SOFT)) * (1.0 / GHOST_SOFT));
                if edge <= 0.0 {
                    continue;
                }
                let q2 = q * q;
                // Filled: slightly brighter towards the rim. Hollow: mostly rim.
                let body = if g.hollow {
                    0.15 + q2 * q2 * q2
                } else {
                    0.75 + 0.25 * q2
                };
                *o += c * body * edge;
            }
        }
    }

    /// Gives the hot spot its own colour along one row: nothing to do when it has the light's.
    #[inline(never)]
    fn tint_spot_row(&self, yc: f32, line: &mut [[f32; 3]]) {
        if !self.tinted {
            return;
        }
        let dy = (yc - self.source[1]) * self.squash;
        for (x, o) in line.iter_mut().enumerate() {
            let dx = x as f32 + 0.5 - self.source[0];
            if let Some(&g) = self.glow.get(((dx * dx + dy * dy).sqrt() * self.glow_scale) as usize) {
                for ((o, hot), light) in o.iter_mut().zip(self.hot).zip(self.light) {
                    *o += (hot - light) * g;
                }
            }
        }
    }

    /// Adds the ghosts to one row of light, `line` (row centre `yc`): each ghost only over the
    /// pixels its bounding circle covers, so a ghost costs in proportion to its area rather
    /// than to the frame.
    pub fn add_ghosts_row(&self, yc: f32, line: &mut [[f32; 3]]) {
        let w = line.len() as f32;
        for g in &self.ghosts {
            let reach = g.radius * self.ghost_reach;
            let gy = (yc - g.center[1]) * self.squash;
            let half2 = reach * reach - gy * gy;
            if half2.is_nan() || half2 <= 0.0 {
                continue;
            }
            let half = half2.sqrt();
            // Pixel centres x + 0.5 within (cx − half, cx + half).
            let x0 = fast::clamp((g.center[0] - half - 0.5).floor(), 0.0, w) as usize;
            let x1 = fast::clamp((g.center[0] + half + 0.5).ceil(), 0.0, w) as usize;
            if let Some(span) = line.get_mut(x0..x1) {
                for (i, o) in span.iter_mut().enumerate() {
                    self.add_ghost(g, (x0 + i) as f32 + 0.5, yc, o);
                }
            }
        }
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let only = p.e("output") == 1;
    // Auto-track: a light sits on each of the brightest spots and fades out below the threshold.
    let mut flares: Vec<(Flare, f32)> = Vec::new();
    if p.b("track") {
        let n = p.f("trackSpots").round().clamp(1.0, 4.0) as usize;
        let blur = p.f("trackBlur") / 100.0 * w as f64;
        let thr = (p.f("trackThreshold").clamp(0.0, 100.0) / 100.0) as f32;
        for (mut spot, level) in brightest_spots(frame.pixels, w, h, n, blur) {
            let fade = fast::clamp((level - thr) / 0.1 + 1.0, 0.0, 1.0);
            if fade <= 0.0 {
                continue;
            }
            let tint = if p.b("trackColor") { spot_color(frame.pixels, w, h, spot) } else { [1.0; 3] };
            spot[0] += p.f("trackShiftX") / 100.0 * w as f64;
            spot[1] += p.f("trackShiftY") / 100.0 * h as f64;
            flares.extend(Flare::with_source(p, w, h, time, Some(spot), tint).map(|f| (f, fade)));
        }
    } else {
        flares.extend(Flare::new(p, w, h, time).map(|f| (f, 1.0)));
    }
    if flares.is_empty() {
        if only {
            frame.pixels.fill([0.0; 4]);
        }
        return Ok(());
    }
    let mode = if p.e("blend") == 1 {
        Blend::Screen
    } else {
        Blend::Add
    };
    let inv_gamma = (1.0 / p.f("gamma").max(0.1)) as f32;
    let sigma = p.f("blurFlare") / 100.0 * w as f64;
    if inv_gamma != 1.0 || sigma > 0.25 {
        graded(frame, &flares, mode, only, inv_gamma, sigma);
        return Ok(());
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let mut line = vec![[0.0f32; 3]; w];
        let mut spare = vec![[0.0f32; 3]; if flares.len() > 1 { w } else { 0 }];
        for (y, row) in band
            .chunks_exact_mut(w)
            .enumerate()
            .map(|(i, r)| (y0 + i, r))
        {
            flare_row(&flares, y as f32 + 0.5, &mut line, &mut spare);
            for (o, &l) in row.iter_mut().zip(&line) {
                let light = [l[0], l[1], l[2], light_alpha(l)];
                let under = if only { [0.0; 4] } else { *o };
                *o = blend(under, light, mode);
            }
        }
    });
    Ok(())
}

/// The light of every flare along the row with centre `yc`, each times its fade. `spare` is a
/// second row, needed only with more than one flare.
fn flare_row(flares: &[(Flare, f32)], yc: f32, line: &mut [[f32; 3]], spare: &mut [[f32; 3]]) {
    for (n, (flare, fade)) in flares.iter().enumerate() {
        let out: &mut [[f32; 3]] = if n == 0 { &mut *line } else { &mut *spare };
        for (x, l) in out.iter_mut().enumerate() {
            *l = flare.base_at(x as f32 + 0.5, yc);
        }
        flare.add_ghosts_row(yc, out);
        flare.tint_spot_row(yc, out);
        for l in out.iter_mut() {
            *l = [l[0] * fade, l[1] * fade, l[2] * fade];
        }
        if n > 0 {
            for (a, b) in line.iter_mut().zip(spare.iter()) {
                *a = [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
            }
        }
    }
}

/// [`draw`]'s compositing with *Flare Gamma* and *Blur Flare*.
#[inline(never)]
fn graded(frame: &mut Frame, flares: &[(Flare, f32)], mode: Blend, only: bool, inv_gamma: f32, sigma: f64) {
    let (w, h) = (frame.width, frame.height);
    let lay = |o: &mut majestic_core::Px, l: [f32; 3]| {
        let mut l = l;
        if inv_gamma != 1.0 {
            l = l.map(|v| if v > 0.0 { fast::min(v.powf(inv_gamma), 65_504.0) } else { 0.0 });
        }
        let light = [l[0], l[1], l[2], light_alpha(l)];
        let under = if only { [0.0; 4] } else { *o };
        *o = blend(under, light, mode);
    };
    let line_at = |yc: f32, line: &mut [[f32; 3]]| {
        let mut spare = vec![[0.0f32; 3]; if flares.len() > 1 { line.len() } else { 0 }];
        flare_row(flares, yc, line, &mut spare);
    };
    if sigma > 0.25 {
        let (step, soft) = blurred(w, h, sigma, line_at);
        let (inv, sw, sh) = (1.0 / step as f64, soft.width as f64, soft.height as f64);
        majestic_core::par::each(frame.pixels, |i, o| {
            let at = |v: usize, n: f64| ((v as f64 + 0.5) * inv).clamp(0.5, n - 0.5);
            let l = majestic_core::sample::bilinear(&soft, at(i % w, sw), at(i / w, sh));
            lay(o, [l[0], l[1], l[2]]);
        });
        return;
    }
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        let mut line = vec![[0.0f32; 3]; w];
        for (i, row) in band.chunks_exact_mut(w).enumerate() {
            line_at((y0 + i) as f32 + 0.5, &mut line);
            for (o, l) in row.iter_mut().zip(&line) {
                lay(o, *l);
            }
        }
    });
}

/// The flare averaged over `step × step` blocks and blurred by `sigma` pixels, with `step`.
fn blurred(w: usize, h: usize, sigma: f64, line_at: impl Fn(f32, &mut [[f32; 3]]) + Sync) -> (usize, majestic_core::Image) {
    let step = ((sigma / 2.0) as usize).clamp(1, 16);
    let mut small = majestic_core::Image::new(w.div_ceil(step), h.div_ceil(step));
    let sw = small.width;
    majestic_core::par::rows(&mut small.data, sw, |y0, band| {
        let mut line = vec![[0.0f32; 3]; w];
        for (i, row) in band.chunks_exact_mut(sw).enumerate() {
            let top = (y0 + i) * step;
            let bottom = (top + step).min(h);
            for y in top..bottom {
                line_at(y as f32 + 0.5, &mut line);
                for (o, block) in row.iter_mut().zip(line.chunks(step)) {
                    let k = 1.0 / (block.len() * (bottom - top)) as f32;
                    for l in block {
                        o[0] += l[0] * k;
                        o[1] += l[1] * k;
                        o[2] += l[2] * k;
                    }
                }
            }
        }
    });
    let s = sigma / step as f64;
    let soft = majestic_core::blur::gaussian_edges(&small, s, s, majestic_core::sample::Edge::Repeat);
    (step, soft)
}

/// How much brighter and bigger the flare is with the light at `s`: near the frame's edges
/// (*Edge* controls) and near the lens centre `c` (*Center* controls).
fn triggers(p: &Params, s: [f64; 2], c: [f64; 2], w: f64, h: f64) -> (f64, f64) {
    let near = |d: f64, zone: &str, falloff: &str| {
        let z = p.f(zone) / 100.0;
        if z > 0.0 { (1.0 - d / z).clamp(0.0, 1.0).powf(p.f(falloff)) } else { 0.0 }
    };
    // Distance inside the nearest edge, in frame widths (negative outside).
    let inside = s[0].min(w - s[0]).min(s[1]).min(h - s[1]) / w + p.f("edgeShift") / 100.0;
    let edge = near(if p.b("edgeOneWay") { inside.max(0.0) } else { inside.abs() }, "edgeZone", "edgeFalloff");
    let center = near((s[0] - c[0]).hypot(s[1] - c[1]) / w, "centerRadius", "centerFalloff");
    let by = |id: &str, amount: f64| 1.0 + (p.f(id) / 100.0 - 1.0) * amount;
    (by("edgeBright", edge) * by("centerBright", center), by("edgeScale", edge) * by("centerScale", center))
}

/// The colour of the picture around `spot`, its largest channel at 1.
fn spot_color(px: &[majestic_core::Px], w: usize, h: usize, spot: [f64; 2]) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    let (x0, y0) = ((spot[0].max(0.0) as usize).saturating_sub(4), (spot[1].max(0.0) as usize).saturating_sub(4));
    for y in y0..(y0 + 9).min(h) {
        for x in x0..(x0 + 9).min(w) {
            if let Some(p) = px.get(y * w + x) {
                for c in 0..3 {
                    sum[c] += fast::max(p[c], 0.0);
                }
            }
        }
    }
    let top = fast::max(fast::max(sum[0], sum[1]), sum[2]);
    if top > 0.0 && top.is_finite() { sum.map(|v| v / top) } else { [1.0; 3] }
}

/// The centres of the picture's `count` brightest spots (buffer pixels), brightest first, each
/// with its brightness (the largest channel, averaged over 8 × 8 blocks so a lone hot pixel
/// doesn't win, then over `blur` pixels), refined to the brightness-weighted centre of the
/// blocks around it. Spots are at least an eighth of the frame diagonal apart.
pub fn brightest_spots(px: &[majestic_core::Px], w: usize, h: usize, count: usize, blur: f64) -> Vec<([f64; 2], f32)> {
    const B: usize = 8;
    let (bw, bh) = (w.div_ceil(B).max(1), h.div_ceil(B).max(1));
    let mut blocks = vec![0.0f32; bw * bh];
    for (i, p) in px.iter().enumerate() {
        let (x, y) = (i % w.max(1), i / w.max(1));
        if let Some(b) = blocks.get_mut((y / B) * bw + x / B) {
            *b += fast::max(fast::max(p[0], p[1]), p[2]);
        }
    }
    // A running box average, across then down.
    let reach = if blur > 0.0 { ((blur / B as f64).round() as usize).min(bw.max(bh)) } else { 0 };
    if reach > 0 {
        for (step, len, lines, next) in [(1, bw, bh, bw), (bw, bh, bw, 1)] {
            for l in 0..lines {
                let line: Vec<f32> = (0..len).map(|i| blocks.get(l * next + i * step).copied().unwrap_or(0.0)).collect();
                for i in 0..len {
                    let around = line.get(i.saturating_sub(reach)..(i + reach + 1).min(len)).unwrap_or(&[]);
                    if let Some(b) = blocks.get_mut(l * next + i * step) {
                        *b = around.iter().sum::<f32>() / around.len().max(1) as f32;
                    }
                }
            }
        }
    }
    let apart = ((bw as f64).hypot(bh as f64) / 8.0).max(2.0);
    let mut taken = vec![false; blocks.len()];
    let mut spots = Vec::new();
    for _ in 0..count {
        let (mut best, mut at) = (f32::MIN, None);
        for (i, (b, t)) in blocks.iter().zip(&taken).enumerate() {
            if !t && *b > best {
                best = *b;
                at = Some(i);
            }
        }
        // All black or all non-finite: still one spot (the threshold fades it out).
        let at = match at {
            Some(at) => at,
            None if spots.is_empty() => 0,
            None => break,
        };
        let (cx, cy) = ((at % bw) as isize, (at / bw) as isize);
        let (mut sx, mut sy, mut sw) = (0.0f64, 0.0f64, 0.0f64);
        for dy in -1..=1isize {
            for dx in -1..=1isize {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x as usize >= bw || y as usize >= bh {
                    continue;
                }
                let v = f64::from(blocks.get(y as usize * bw + x as usize).copied().unwrap_or(0.0)).max(0.0).powi(4);
                sx += v * (x as f64 + 0.5);
                sy += v * (y as f64 + 0.5);
                sw += v;
            }
        }
        let spot = if sw > 0.0 { [sx / sw * B as f64, sy / sw * B as f64] } else { [w as f64 / 2.0, h as f64 / 2.0] };
        spots.push((spot.map(|v| v.min(w.max(h) as f64)), best / (B * B) as f32));
        for (i, t) in taken.iter_mut().enumerate() {
            let d = ((i % bw) as f64 - cx as f64).hypot((i / bw) as f64 - cy as f64);
            *t |= d <= apart;
        }
    }
    spots
}

#[cfg(test)]
mod tests;
