//! # M_Textures
//!
//! Thirteen procedural textures, all measured from *Center* in units of *Size* (pan with
//! Center, zoom with Size), animated by *Evolution Speed*, toned from *Low Color* to *High
//! Color* (or along a spectrum with *Colorful*) and laid over the layer with the shared
//! composite modes (`majestic_core::fill`):
//!
//! * **Plasma**: a sum of four moving sine waves (horizontal, vertical, diagonal, radial).
//! * **Moire**: the interference of two sets of fine rings whose centres drift apart.
//! * **Loops**: rings around jittered points, overlapping into chain-mail loops.
//! * **Spots**: round spots at jittered points (cellular F1 noise, smoothstepped).
//! * **Tiles**: tiles of random shades with grout lines between them.
//! * **Weave**: threads going over and under, shaded across each thread.
//! * **Chroma Spiral**: a spectrum wound into a spiral (*Complexity* arms), turning over time.
//! * **Micro**: fine, high-contrast ridged noise (brushed metal, rough stone).
//! * **Neurons**: glowing filaments along cell walls (cellular F2 − F1 near 0).
//! * **Folded**: domain-warped fractal noise, `fbm(p + 2·fbm(p))`: folds like cloth or marble.
//! * **Flux**: flowing streaks, sine bands bent by fractal noise.
//! * **Noise Emboss**: fractal noise lit from the top left (its slope): hammered relief.
//! * **Noise Paint**: warped noise cut into flat bands, like loose paint strokes.
//! * **Psyko Blobs**: wandering metaballs whose field is cut into repeating bands.
//! * **Psyko Stripes**: stripes bent and flowing with fractal noise.
//!
//! Shared controls: *Relative Y Frequency*, *Rotate*, *Shift Speed*, *Phase* / *Phase Speed*
//! (cycles the tones through the pattern), *Color Split* (the three channels out of phase),
//! *Warp* (extra bending), *Thickness*, *Softness* and *Bands* (each pattern reads them its own
//! way: see [`Look`]), a middle colour, brightness, offset, saturation, hue, glow and more
//! combine modes. All neutral by default.
//!
//! *Complexity* sets the octaves (detail) of the noise-based textures; *Random Seed* gives
//! another texture. The smooth ones (Plasma, Folded, Flux, Noise Emboss, Noise Paint's noise
//! before it is banded) are worked out every
//! few pixels, as fine as their finest octave needs, and interpolated.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::layers;

use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::fill::{Composite, MODES, combine, composite};
use majestic_core::finish::hue_sat;
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const KINDS: &[&str] = &[
    "Plasma", "Moire", "Loops", "Spots", "Tiles", "Weave", "Chroma Spiral", "Micro", "Neurons", "Folded", "Flux", "Noise Emboss",
    "Noise Paint", "Psyko Blobs", "Psyko Stripes",
];

pub const PARAMS: &[ParamDef] = &[
    popup("kind", "Texture", KINDS, 0),
    slider("size", "Size", 120.0, 2.0, 10_000.0, 10.0, 800.0, 1),
    point("center", "Center", [0.5, 0.5]),
    slider("complexity", "Complexity", 3.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("speed", "Evolution Speed", 0.3, -20.0, 20.0, -2.0, 2.0, 2),
    color("low", "Low Color", [0.04, 0.02, 0.1, 1.0]),
    color("high", "High Color", [1.0, 0.75, 0.35, 1.0]),
    checkbox("colorful", "Colorful", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("composite", "Composite", MODES, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("freqY", "Relative Y Frequency", 1.0, 0.01, 100.0, 0.1, 10.0, 2),
    angle("rotate", "Rotate", 0.0),
    slider("shiftX", "Shift Speed X", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("shiftY", "Shift Speed Y", 0.0, -100.0, 100.0, -5.0, 5.0, 2),
    slider("phase", "Phase", 0.0, -1000.0, 1000.0, -2.0, 2.0, 2),
    slider("phaseSpeed", "Phase Speed", 0.0, -100.0, 100.0, -2.0, 2.0, 2),
    slider("split", "Color Split %", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
    slider("warp", "Warp %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("thickness", "Thickness %", 100.0, 0.0, 400.0, 0.0, 300.0, 0),
    slider("softness", "Softness %", 100.0, 1.0, 1000.0, 5.0, 400.0, 0),
    slider("bands", "Bands %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    angle("lightAngle", "Emboss Light Angle", 315.0),
    checkbox("invert", "Invert", false),
    checkbox("useMiddle", "Use Middle Color", false),
    color("middle", "Middle Color", [0.6, 0.2, 0.4, 1.0]),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("offset", "Offset Darks %", 0.0, -800.0, 200.0, -100.0, 100.0, 1),
    slider("saturation", "Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("hue", "Hue Shift", 0.0),
    slider("glow", "Glow %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowWidth", "Glow Width", 30.0, 1.0, 1000.0, 2.0, 200.0, 0),
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    checkbox("useMiddle2", "Use Middle Color 2", false),
    color("middle2", "Middle Color 2", [0.5, 0.5, 0.5, 1.0]),
    checkbox("useMiddle3", "Use Middle Color 3", false),
    color("middle3", "Middle Color 3", [0.8, 0.8, 0.8, 1.0]),
    slider("moireX", "Moire Ring Offset X", 0.0, -100.0, 100.0, -3.0, 3.0, 2),
    slider("moireY", "Moire Ring Offset Y", 0.0, -100.0, 100.0, -3.0, 3.0, 2),
    // Added in 1.24.
    slider("softnessR", "Edge Softness Red %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("softnessG", "Edge Softness Green %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("softnessB", "Edge Softness Blue %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("glowRed", "Glow Width Red %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("glowGreen", "Glow Width Green %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("glowBlue", "Glow Width Blue %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    slider("weaveOctH", "Weave Horizontal Octaves", 1.0, 1.0, 8.0, 1.0, 8.0, 1),
    slider("weaveOctV", "Weave Vertical Octaves", 1.0, 1.0, 8.0, 1.0, 8.0, 1),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.textures",
    name: "M_Textures",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Thirteen animated procedural textures: plasma, moire, loops, spots, tiles, weave, chroma spiral, micro, neurons, folded, flux, noise emboss, noise paint.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Cellular noise: distances to the nearest and second-nearest jittered point (cell units),
/// and the nearest point's hash.
pub fn worley(u: f32, v: f32, seed: u32) -> (f32, f32, u32) {
    let (cx, cy) = (u.floor(), v.floor());
    let (mut f1, mut f2, mut id) = (f32::INFINITY, f32::INFINITY, 0u32);
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + i as f32, cy + j as f32);
            let h = hash2(gx as i32 as u32, gy as i32 as u32, seed);
            let (px, py) = (gx + unit(h), gy + unit(hash32(h)));
            let d = ((u - px).powi(2) + (v - py).powi(2)).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = h;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A spectrum colour around the wheel.
pub fn spectrum(t: f32) -> [f32; 3] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|o| 0.5 + 0.5 * sin_turns(t + o + 0.25))
}

/// The per-pattern controls, as factors (1 = the plain texture).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Spot radius, tile grout, filament width (other patterns: how much of it is bright).
    pub thick: f32,
    /// Edge softness (other patterns: below 1 hardens the tones).
    pub soft: f32,
    /// Rings, arms, bands, stripes or paint levels (Folded: fold strength).
    pub bands: f32,
    /// Moire: the second set of rings, moved by this much more.
    pub rings: [f32; 2],
    /// Noise Emboss: the direction the slope is taken, away from the light.
    pub light: [f32; 2],
    /// Weave: octaves of fibres along the horizontal and the vertical threads (1 = none).
    pub fibres: [f32; 2],
}

impl Look {
    pub const PLAIN: Look = Look { thick: 1.0, soft: 1.0, bands: 1.0, rings: [0.0, 0.0], light: [1.0, 1.0], fibres: [1.0, 1.0] };

    /// Thickness and Softness for the patterns without edges of their own.
    fn tone(&self, k: usize, t: f32) -> f32 {
        if matches!(k, 3 | 4 | 8) || (self.thick == 1.0 && self.soft == 1.0) {
            return t;
        }
        ((t - 0.5) / self.soft + 0.5 + (self.thick - 1.0) * 0.5).clamp(0.0, 1.0)
    }
}

/// The texture value (0–1) of kind `k` at (`u`, `v`) (Size units), evolution `z`.
#[allow(clippy::too_many_arguments)]
pub fn value(k: usize, u: f32, v: f32, z: f32, oct: f32, g: &Gradient, seed: u32) -> f32 {
    value_raw(k, u, v, z, oct, g, seed, false, &Look::PLAIN)
}

/// [`value`] with a [`Look`]; Noise Paint and Psyko Stripes give their value before it is cut
/// into bands when `raw`.
#[allow(clippy::too_many_arguments)]
pub fn value_raw(k: usize, u: f32, v: f32, z: f32, oct: f32, g: &Gradient, seed: u32, raw: bool, look: &Look) -> f32 {
    let fbm = |x: f32, y: f32, w: f32| g.fbm(x, y, w, oct, 0.5) * 1.6;
    let b = look.bands;
    // An edge between `mid - half` and `mid + half`.
    let edge_at = |mid: f32, half: f32, x: f32| smooth(mid - half, mid + half.max(1e-4), x);
    let val = match k {
        0 => {
            let s = sin_turns(u * 0.5 * b + z) + sin_turns(v * 0.37 * b + z * 1.3) + sin_turns((u + v) * 0.29 * b + z * 0.7) + sin_turns((u * u + v * v).sqrt() * 0.6 * b - z);
            0.5 + s / 8.0
        }
        1 => {
            let off = 0.4 + 0.2 * sin_turns(z * 0.1);
            let r1 = (u * u + v * v).sqrt();
            let r2 = ((u - off - look.rings[0]).powi(2) + (v - off * 0.5 - look.rings[1]).powi(2)).sqrt();
            0.5 + 0.25 * (sin_turns(r1 * 4.0 * b) + sin_turns(r2 * 4.0 * b))
        }
        2 => {
            let (f1, _, _) = worley(u, v + z * 0.1, seed);
            0.5 + 0.5 * sin_turns(f1 * 3.0 * b - z)
        }
        3 => {
            let (f1, _, _) = worley(u, v + z * 0.1, seed);
            1.0 - edge_at(0.27 * look.thick, 0.05 * look.soft, f1)
        }
        4 => {
            let (fx, fy) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
            let edge = fx.min(1.0 - fx).min(fy).min(1.0 - fy);
            let shade = 0.25 + 0.75 * unit(hash2(u.floor() as i32 as u32, v.floor() as i32 as u32, seed));
            shade * edge_at(0.03 * look.thick, 0.03 * look.soft, edge)
        }
        5 => {
            let (cx, cy) = (u.floor() as i64, v.floor() as i64);
            let (fx, fy) = (u.rem_euclid(1.0), v.rem_euclid(1.0));
            let flat = (cx + cy).rem_euclid(2) == 0;
            let across = if flat { fy } else { fx };
            let thread = sin_turns(across * 0.5).max(0.0);
            let shade = thread * (0.6 + 0.4 * sin_turns((if flat { fx } else { fy }) * 0.5));
            // Fibres: noise stretched along the thread.
            let n = look.fibres[usize::from(!flat)] - 1.0;
            if n > 0.0 {
                let (a, c) = if flat { (u, v * 10.0) } else { (u * 10.0, v) };
                shade * (1.0 + n.min(1.0) * g.fbm(a, c, z, n.max(1.0), 0.6))
            } else {
                shade
            }
        }
        6 => {
            let r = (u * u + v * v).sqrt();
            (atan2_turns(v, u) * (oct * b).round().max(1.0) + r * 0.5 * b - z).rem_euclid(1.0)
        }
        7 => {
            let n = g.fbm(u * 6.0, v * 6.0, z, oct, 0.6).abs();
            (1.0 - n * 2.5).clamp(0.0, 1.0).powi(3)
        }
        8 => {
            let (f1, f2, _) = worley(u, v + z * 0.05, seed);
            let wall = f2 - f1;
            let t = look.thick;
            (1.0 - edge_at(0.04 * t, 0.04 * t * look.soft, wall)) + 0.25 * (1.0 - edge_at(0.15 * t, 0.15 * t * look.soft, wall))
        }
        9 => {
            let a = fbm(u, v, z);
            let c = fbm(u + 5.2, v + 1.3, z);
            0.5 + 0.5 * fbm(u + 2.0 * b * a, v + 2.0 * b * c, z)
        }
        10 => {
            let n = fbm(u * 0.5, v * 0.5, z);
            0.5 + 0.5 * sin_turns((u * 1.5 + n * 1.5) * b - z)
        }
        11 => {
            let e = 0.02;
            let (ex, ey) = (e * look.light[0], e * look.light[1]);
            let d = fbm(u + ex, v + ey, z) - fbm(u - ex, v - ey, z);
            0.5 + d * 8.0
        }
        12 => {
            let a = fbm(u * 0.7, v * 0.7, z);
            let n = 0.5 + 0.5 * fbm(u + a, v - a, z + 3.1);
            if raw { n } else { (n * 6.0 * b).floor() / (6.0 * b - 1.0).max(1.0) }
        }
        13 => blob_value(&blobs(z), u, v, b),
        _ => {
            // Stripes bent by noise, flowing.
            let x = u * 0.8 * b + fbm(u * 0.5, v * 0.5, z) * 1.5 - (z * 0.3).rem_euclid(1.0);
            // Raw: the unwrapped value (scaled into range), wrapped after interpolation.
            if raw { x / 64.0 + 0.5 } else { x.rem_euclid(1.0) }
        }
    };
    val.clamp(0.0, 1.0)
}

/// Where the six metaballs of Psyko Blobs are at evolution `z` (Lissajous paths).
fn blobs(z: f32) -> [(f32, f32); 6] {
    [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0].map(|k| (1.5 * sin_turns(z * 0.07 * (1.0 + k * 0.3) + k * 0.17), 1.2 * sin_turns(z * 0.05 * (1.0 + k * 0.21) + k * 0.31 + 0.25)))
}

/// The metaballs' field cut into repeating bands.
fn blob_value(at: &[(f32, f32); 6], u: f32, v: f32, bands: f32) -> f32 {
    let f: f32 = at.iter().map(|&(bx, by)| 0.25 / ((u - bx).powi(2) + (v - by).powi(2) + 0.02)).sum();
    (f * 0.25 * bands).rem_euclid(1.0)
}

/// Mirrors `t` back into 0–1 (the identity inside it).
fn fold(t: f32) -> f32 {
    let u = t.rem_euclid(2.0);
    if u > 1.0 { 2.0 - u } else { u }
}

/// The bright parts of the tones on a quarter-size copy, blurred.
fn glow_of(t: &[f32], w: usize, h: usize, sigma: f64) -> (Vec<f32>, usize) {
    let (sw, sh) = (w.div_ceil(4), h.div_ceil(4));
    let mut small: Vec<f32> = majestic_core::par::map(sw * sh, |i| {
        let (x, y) = ((i % sw) * 4 + 1, (i / sw) * 4 + 1);
        t.get(y.min(h - 1) * w + x.min(w - 1)).map_or(0.0, |v| v.powi(3))
    });
    majestic_core::blur::gaussian1(&mut small, sw, sh, sigma / 4.0, sigma / 4.0);
    (small, sw)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let opacity = num("opacity", 100.0, 0.0, 100.0) / 100.0;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let size = (fin(p.f("size"), 120.0).max(2.0) * s) as f32;
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let oct = num("complexity", 3.0, 1.0, 8.0);
    let t_now = fin(time, 0.0);
    let z = (t_now * fin(p.f("speed"), 0.3)) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let g = Gradient::new(seed);
    let kind = p.e("kind").min(KINDS.len() - 1);
    let colorful = p.b("colorful") || kind == 6;
    let mode = p.e("composite").min(MODES.len() - 1);
    let freq_y = num("freqY", 1.0, 0.01, 100.0);
    let turn = num("rotate", 0.0, -1e6, 1e6) / 360.0;
    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
    let shift = ["shiftX", "shiftY"].map(|id| (fin(p.f(id), 0.0).clamp(-100.0, 100.0) * t_now).rem_euclid(4096.0) as f32);
    let warp = num("warp", 0.0, 0.0, 1000.0) / 100.0;
    let light_turn = num("lightAngle", 315.0, -1e6, 1e6) / 360.0;
    let mut look = Look {
        thick: num("thickness", 100.0, 0.0, 400.0) / 100.0,
        soft: num("softness", 100.0, 1.0, 1000.0) / 100.0,
        bands: num("bands", 100.0, 1.0, 1000.0) / 100.0,
        rings: [num("moireX", 0.0, -100.0, 100.0), num("moireY", 0.0, -100.0, 100.0)],
        // Away from the light: (1, 1) at 315°.
        light: [-sin_turns(light_turn) * std::f32::consts::SQRT_2, sin_turns(light_turn + 0.25) * std::f32::consts::SQRT_2],
        fibres: [num("weaveOctH", 1.0, 1.0, 8.0), num("weaveOctV", 1.0, 1.0, 8.0)],
    };
    // Softness per colour, for the textures with edges (Spots, Tiles, Neurons): when the three
    // differ the texture is worked out once per colour.
    let mut soft_rgb = None;
    if matches!(kind, 3 | 4 | 8) {
        let f = ["softnessR", "softnessG", "softnessB"].map(|id| num(id, 100.0, 0.0, 1000.0) / 100.0);
        if f[0] == f[1] && f[1] == f[2] {
            look.soft *= f[0];
        } else {
            soft_rgb = Some(f.map(|f| Look { soft: look.soft * f, ..look }));
        }
    }
    // The smooth noise textures (Plasma, Folded, Flux, Noise Emboss) are worked out on a coarser
    // grid, as fine as their finest octave needs; the ones with sharp edges at every pixel.
    let finest = size / 2f32.powf(oct - 1.0) / freq_y.max(1.0) / look.bands.max(1.0);
    let step = if matches!(kind, 0 | 9 | 10 | 11 | 12 | 14) && look.soft >= 1.0 { majestic_core::fill::grid_step(finest) } else { 1 };
    let banded = kind == 12 || kind == 14;
    // Warp is smooth (two octaves): worked out on a coarse grid that reaches past the frame.
    let (wstep, margin) = (majestic_core::fill::grid_step(size / freq_y.max(1.0) / 2.0), 8);
    let bend = (warp > 0.0).then(|| {
        let (gw, gh) = ((w + margin) / wstep + 2, (h + margin) / wstep + 2);
        let grid: Vec<[f32; 2]> = majestic_core::par::map(gw * gh, |i| {
            let (x, y) = (((i % gw) * wstep) as f32 + 0.5, ((i / gw) * wstep) as f32 + 0.5);
            let (dx, dy) = ((x - cx) / size, (y - cy) / size);
            let (u, v) = (dx * cs + dy * sn + shift[0], (dy * cs - dx * sn) * freq_y + shift[1]);
            [g.fbm(u + 11.3, v, z, 2.0, 0.5) * warp, g.fbm(u, v + 7.9, z, 2.0, 0.5) * warp]
        });
        (grid, gw)
    });
    // Texture coordinates of buffer point (x, y).
    let uv = |x: f32, y: f32| {
        let (dx, dy) = ((x - cx) / size, (y - cy) / size);
        let (mut u, mut v) = (dx * cs + dy * sn + shift[0], (dy * cs - dx * sn) * freq_y + shift[1]);
        if let Some((grid, gw)) = &bend {
            let (fx, fy) = ((x - 0.5) / wstep as f32, (y - 0.5) / wstep as f32);
            let (x0, y0) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let at = |a: usize, b: usize| grid.get(b * gw + a).copied().unwrap_or([0.0; 2]);
            let (p, q, r, t) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            let mix = |c: usize| (p[c] * (1.0 - tx) + q[c] * tx) * (1.0 - ty) + (r[c] * (1.0 - tx) + t[c] * tx) * ty;
            u += mix(0);
            v += mix(1);
        }
        (u, v)
    };
    // Noise textures with detail down to the pixels: built octave by octave (see `layers`).
    let field = if step == 1 && matches!(kind, 7 | 9..=12 | 14) {
        let b = look.bands;
        // Past the frame by `margin`: the coarse grids of a second layer read from there.
        let (bw, bh) = (w + margin, h + margin);
        let straight = warp == 0.0 && sn == 0.0 && cs == 1.0;
        let lattice = size / freq_y.max(1.0) / (1.0 + warp);
        // fbm(u·k + ox, v·k + oy, z) at every pixel.
        let noise = |k: f32, [ox, oy]: [f32; 2], rough: f32| {
            if straight {
                let x0 = f64::from(((0.5 - cx) / size + shift[0]) * k + ox);
                let row = |y: usize| f64::from(((y as f32 + 0.5 - cy) / size * freq_y + shift[1]) * k + oy);
                layers::rows(&g, bw, bh, |y| Some((x0, f64::from(k / size), row(y))), z, oct, rough)
            } else {
                let amp = layers::weights(oct, rough);
                let point = |x: usize, y: usize| uv(x as f32 + 0.5, y as f32 + 0.5);
                layers::layered(bw, bh, &amp, [lattice / k, size / k], point, |(u, v), o| layers::octave(&g, u * k + ox, v * k + oy, z, o))
            }
        };
        // The second, bent layer: fbm at coordinates pushed by `bent` (stretch: how much finer
        // the bending makes it on screen).
        let second = |stretch: f32, dz: f32, bent: &(dyn Fn(usize, f32, f32) -> (f32, f32) + Sync)| {
            let amp = layers::weights(oct, 0.5);
            let point = |x: usize, y: usize| {
                let (u, v) = uv(x as f32 + 0.5, y as f32 + 0.5);
                bent(y * bw + x, u, v)
            };
            layers::layered(w, h, &amp, [lattice / stretch, size], point, |(u, v), o| layers::octave(&g, u, v, z + dz, o))
        };
        let get = |f: &[f32], i: usize| 1.6 * f.get(i).copied().unwrap_or(0.0);
        // Each pixel's value from its coordinates, its index and its index in the wider fields.
        let paint = |value: &(dyn Fn(f32, f32, usize, usize) -> f32 + Sync)| {
            majestic_core::par::map(w * h, |i| {
                let (x, y) = (i % w, i / w);
                let (u, v) = uv(x as f32 + 0.5, y as f32 + 0.5);
                [value(u, v, i, y * bw + x).clamp(0.0, 1.0), 0.0, 0.0, 0.0]
            })
        };
        match kind {
            7 => {
                let n = noise(6.0, [0.0, 0.0], 0.6);
                paint(&|_, _, _, j| (1.0 - n.get(j).map_or(0.0, |n| n.abs()) * 2.5).clamp(0.0, 1.0).powi(3))
            }
            9 => {
                let (a, c) = (noise(1.0, [0.0, 0.0], 0.5), noise(1.0, [5.2, 1.3], 0.5));
                let n = second(1.0 + b, 0.0, &|j, u, v| (u + 2.0 * b * get(&a, j), v + 2.0 * b * get(&c, j)));
                paint(&|_, _, i, _| 0.5 + 0.5 * get(&n, i))
            }
            10 => {
                let n = noise(0.5, [0.0, 0.0], 0.5);
                paint(&|u, _, _, j| 0.5 + 0.5 * sin_turns((u * 1.5 + get(&n, j) * 1.5) * b - z))
            }
            11 => {
                let (ex, ey) = (0.02 * look.light[0], 0.02 * look.light[1]);
                let (p, m) = (noise(1.0, [ex, ey], 0.5), noise(1.0, [-ex, -ey], 0.5));
                paint(&|_, _, _, j| 0.5 + (get(&p, j) - get(&m, j)) * 8.0)
            }
            12 => {
                let a = noise(0.7, [0.0, 0.0], 0.5);
                let n = second(3.0, 3.1, &|j, u, v| (u + get(&a, j), v - get(&a, j)));
                paint(&|_, _, i, _| 0.5 + 0.5 * get(&n, i))
            }
            _ => {
                let n = noise(0.5, [0.0, 0.0], 0.5);
                paint(&|u, _, _, j| (u * 0.8 * b + get(&n, j) * 1.5 - (z * 0.3).rem_euclid(1.0)) / 64.0 + 0.5)
            }
        }
    } else {
        // The value on the grid; Noise Paint is cut into its bands only after interpolation, so
        // the band edges stay sharp.
        let balls = blobs(z);
        majestic_core::fill::coarse_field(w, h, step, |x, y| {
            let (u, v) = uv(x, y);
            let val = if soft_rgb.is_some() {
                0.0
            } else if kind == 13 {
                blob_value(&balls, u, v, look.bands).clamp(0.0, 1.0)
            } else {
                value_raw(kind, u, v, z, oct, &g, seed, banded, &look)
            };
            match &soft_rgb {
                Some(l) => {
                    let [r, gr, b] = l.map(|l| value_raw(kind, u, v, z, oct, &g, seed, banded, &l));
                    [r, gr, b, 0.0]
                }
                None => [val, 0.0, 0.0, 0.0],
            }
        })
    };
    let levels = 6.0 * look.bands;
    let tone_of = |raw: f32| {
        let t = match kind {
            12 => ((raw * levels).floor() / (levels - 1.0).max(1.0)).clamp(0.0, 1.0),
            14 => ((raw - 0.5) * 64.0).rem_euclid(1.0),
            _ => raw,
        };
        look.tone(kind, t)
    };

    let phase = (fin(p.f("phase"), 0.0).clamp(-1000.0, 1000.0) + t_now * fin(p.f("phaseSpeed"), 0.0).clamp(-100.0, 100.0)).rem_euclid(1.0) as f32 * 2.0;
    let split = num("split", 0.0, -100.0, 100.0) / 100.0;
    let invert = p.b("invert");
    let cycled = phase != 0.0 || split != 0.0 || invert;
    let under = num("bgBrightness", 100.0, 0.0, 1000.0) / 100.0;
    let gain = num("brightness", 100.0, 0.0, 1000.0) / 100.0;
    let lift = num("offset", 0.0, -800.0, 200.0) / 100.0;
    let sat = num("saturation", 100.0, 0.0, 800.0) / 100.0;
    let hue = num("hue", 0.0, -1e6, 1e6);
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(f64::from(hue), sat));
    let graded = gain != 1.0 || lift != 0.0 || turned.is_some();
    let (lo, hi) = (p.color("low"), p.color("high"));
    let mid = p.b("useMiddle").then(|| p.color("middle"));
    // More than one middle colour: all the stops, evenly spaced.
    let mut stops = Vec::new();
    if p.b("useMiddle2") || p.b("useMiddle3") {
        stops.push(lo);
        stops.extend(mid);
        stops.extend([("useMiddle2", "middle2"), ("useMiddle3", "middle3")].iter().filter(|m| p.b(m.0)).map(|m| p.color(m.1)));
        stops.push(hi);
    }
    let ramp = |t: f32| -> [f32; 4] {
        if colorful {
            let sp = spectrum(t);
            return [sp[0], sp[1], sp[2], 1.0];
        }
        let (a, b, f) = match mid {
            _ if stops.len() > 2 => {
                let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
                let i = (x as usize).min(stops.len() - 2);
                (stops.get(i).copied().unwrap_or(lo), stops.get(i + 1).copied().unwrap_or(hi), x - i as f32)
            }
            Some(m) if t < 0.5 => (lo, m, t * 2.0),
            Some(m) => (m, hi, t * 2.0 - 1.0),
            None => (lo, hi, t),
        };
        [0, 1, 2, 3].map(|j| a[j] + (b[j] - a[j]) * f)
    };
    let glow = num("glow", 0.0, 0.0, 1000.0) / 100.0;
    // The glow's tones are the green ones when each colour has its own softness.
    let mid_channel = usize::from(soft_rgb.is_some());
    // One blurred copy, or one per colour when their widths differ.
    let halos: Vec<(Vec<f32>, usize)> = if glow > 0.0 {
        let tones: Vec<f32> = majestic_core::par::map(w * h, |i| tone_of(field[i][mid_channel]));
        let width = f64::from(num("glowWidth", 30.0, 1.0, 1000.0)) * s;
        let f = ["glowRed", "glowGreen", "glowBlue"].map(|id| f64::from(num(id, 100.0, 0.0, 1000.0)) / 100.0);
        let n = if f[0] == f[1] && f[1] == f[2] { 1 } else { 3 };
        f.iter().take(n).map(|f| glow_of(&tones, w, h, width * f)).collect()
    } else {
        Vec::new()
    };
    // The plain two-colour texture, with nothing new switched on.
    let plain = !cycled && !graded && !colorful && mid.is_none() && stops.is_empty() && halos.is_empty() && !banded && soft_rgb.is_none() && mode < 5 && under == 1.0;
    if plain && look.thick == 1.0 && look.soft == 1.0 {
        let mode = Composite::from_index(mode);
        majestic_core::par::each(frame.pixels, |i, px| {
            let t = field[i][0];
            let rgba = [0, 1, 2, 3].map(|j| lo[j] + (hi[j] - lo[j]) * t);
            *px = composite(*px, rgba, mode, opacity);
        });
        return Ok(());
    }
    let colored = |mut t: f32| {
        if cycled {
            if invert {
                t = 1.0 - t;
            }
            let at = |k: f32| fold(t + phase + k * split);
            if split == 0.0 {
                ramp(at(0.0))
            } else {
                let (r, g, b) = (ramp(at(-1.0)), ramp(at(0.0)), ramp(at(1.0)));
                [r[0], g[1], b[2], g[3]]
            }
        } else {
            ramp(t)
        }
    };
    majestic_core::par::each(frame.pixels, |i, px| {
        let mut rgba = if soft_rgb.is_some() {
            let [r, g, b] = [0, 1, 2].map(|c| colored(tone_of(field[i][c])));
            [r[0], g[1], b[2], g[3]]
        } else {
            colored(tone_of(field[i][0]))
        };
        if !halos.is_empty() {
            // Bilinear in the quarter-size copy.
            let (fx, fy) = (((i % w) as f32 - 1.0).max(0.0) / 4.0, ((i / w) as f32 - 1.0).max(0.0) / 4.0);
            let (x0, y0) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let tint = if colorful { [1.0; 4] } else { hi };
            let mut e = 0.0;
            for c in 0..3 {
                if let Some((halo, sw)) = halos.get(c) {
                    let at = |x: usize, y: usize| halo.get((y * sw + x.min(sw - 1)).min(halo.len() - 1)).copied().unwrap_or(0.0);
                    let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx;
                    let bottom = at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx;
                    e = (top * (1.0 - ty) + bottom * ty) * glow;
                }
                rgba[c] += tint[c] * e;
            }
        }
        if graded {
            let mut v = [rgba[0], rgba[1], rgba[2]];
            if let Some(m) = &turned {
                v = m.map(|r| (r[0] * v[0] + r[1] * v[1] + r[2] * v[2]).max(0.0));
            }
            for c in 0..3 {
                rgba[c] = (v[c] * gain + lift * (1.0 - v[c]).max(0.0)).max(0.0);
            }
        }
        *px = combine(*px, rgba, mode, opacity, under);
    });
    Ok(())
}

#[cfg(test)]
mod tests;
