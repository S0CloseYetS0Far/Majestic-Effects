//! # M_WipeShapes
//!
//! Patterned wipes (a transition: *Transition Completion* 0 % untouched, 100 % gone). Each
//! pixel gets a **reveal value** `s` in 0–1, the moment it disappears, and goes when the
//! threshold passes it, with a soft edge (*Softness*) and an optional coloured edge line
//! (*Edge Width*, *Edge Color*), as in `majestic_core::transition`. The patterns:
//!
//! * **Wedge**: a clock hand sweeping from *Angle* around *Center*; **Double Wedge** opens both
//!   ways from *Angle*; **Four Wedges** opens four ways.
//! * **Rings**: concentric rings *Size* apart, each wiping from its inside out.
//! * **Dots**: a grid of dots growing in each *Size* cell until they cover it.
//! * **Cells**: irregular (Voronoi) cells, each going at its own random moment, from its
//!   centre out.
//! * **Blobs**: soft fractal-noise blobs; **Plasma**: a sum of sine waves; **Moire**: the
//!   interference of two sets of rings.
//! * **Weave**: a woven grid whose strips slide away, crossways in alternate cells.
//! * **Stripes**: parallel stripes across *Angle*, each wiping along its width.
//! * **Bubbles** / **Pointalize**: round holes (big, or small dots) opening at random moments.
//! * **Flux**: a wipe that flows like liquid (fractal noise folded by more noise).
//!
//! *Angle* also turns the grids and fields, and *Width %* stretches them. *Transition* = Wipe On
//! brings the layer in, *Order* = Reversed runs each pattern backwards, *Gradient %* adds a sweep
//! along *Gradient Angle*, *Pattern Speed* moves the pattern over time, *Grunge %* roughens the
//! edge with noise, and the edge line has *Opacity*, *Shift* and a *Glow*.
//!
//! The ends are exact: nothing changes at 0 %, nothing is left at 100 %.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Blend, blend, light_alpha};
use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::noise::{Gradient, hash2, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::transition::{PROGRESS, bump, keep, progress, threshold};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PATTERNS: &[&str] =
    &["Wedge", "Double Wedge", "Four Wedges", "Rings", "Dots", "Cells", "Blobs", "Plasma", "Moire", "Weave", "Stripes", "Bubbles", "Flux", "Pointalize"];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("pattern", "Pattern", PATTERNS, 0),
    point("center", "Center", [0.5, 0.5]),
    angle("angle", "Angle", 0.0),
    slider("size", "Size", 120.0, 2.0, 10_000.0, 10.0, 800.0, 1),
    slider("softness", "Softness %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("edgeWidth", "Edge Width %", 0.0, 0.0, 50.0, 0.0, 20.0, 1),
    color("edgeColor", "Edge Color", [0.75, 0.0, 0.0, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("transition", "Transition", &["Wipe Off", "Wipe On"], 0),
    popup("order", "Order", &["Normal", "Reversed"], 0),
    slider("aspect", "Width %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("gradient", "Gradient %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    angle("gradientAngle", "Gradient Angle", 90.0),
    slider("patternSpeed", "Pattern Speed", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    slider("grunge", "Grunge %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    slider("grungeSize", "Grunge Size", 40.0, 2.0, 2000.0, 4.0, 300.0, 1),
    slider("edgeOpacity", "Edge Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("edgeShift", "Edge Shift %", 0.0, -50.0, 50.0, -20.0, 20.0, 1),
    slider("glow", "Edge Glow %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowWidth", "Glow Width %", 10.0, 0.5, 100.0, 1.0, 50.0, 1),
    color("glowColor", "Glow Color", [1.0, 1.0, 1.0, 1.0]),
    // 1.23.0
    slider("edgeHardness", "Edge Hardness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("glowRed", "Glow Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowGreen", "Glow Width Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowBlue", "Glow Width Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowNoise", "Glow Noise %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("glowNoiseSpeed", "Glow Noise Speed", 2.0, 0.0, 100.0, 0.0, 10.0, 2),
    slider("shiftX", "Pattern Shift X %", 0.0, -1000.0, 1000.0, -100.0, 100.0, 1),
    slider("shiftY", "Pattern Shift Y %", 0.0, -1000.0, 1000.0, -100.0, 100.0, 1),
    slider("octaves", "Noise Detail", 3.0, 1.0, 8.0, 1.0, 8.0, 0),
    slider("ringBulge", "Ring Bulge %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("radialGradient", "Radial Gradient %", 0.0, -1000.0, 1000.0, -200.0, 200.0, 0),
    slider("moireSpread", "Moire Spread %", 100.0, 0.0, 1000.0, 0.0, 400.0, 0),
    // Added in 1.24.
    slider("moireFreqA", "Moire A Frequency %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("moireWidthA", "Moire A Width %", 100.0, 20.0, 1000.0, 25.0, 400.0, 0),
    angle("moireRotateA", "Moire A Rotate", 0.0),
    slider("moireFreqB", "Moire B Frequency %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("moireWidthB", "Moire B Width %", 100.0, 20.0, 1000.0, 25.0, 400.0, 0),
    angle("moireRotateB", "Moire B Rotate", 0.0),
    slider("weaveSpeedH", "Weave Speed Across", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
    slider("weaveSpeedV", "Weave Speed Down", 0.0, -20.0, 20.0, -2.0, 2.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.wipeshapes",
    name: "M_WipeShapes",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Patterned wipes: wedges, rings, dots, cells, blobs, plasma, moire, weave and stripes, with soft and coloured edges.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The settings of one frame.
pub struct Pattern {
    pub kind: usize,
    pub c: [f32; 2],
    pub turn: f32,
    pub size: f32,
    pub seed: u32,
    pub noise: Gradient,
    /// Octaves of the noise patterns.
    pub octaves: f32,
    /// How much the rings crowd towards the outside, and the distance that is measured over.
    pub bulge: f32,
    pub reach: f32,
    /// Distance between the two Moire centres (1 = as made).
    pub spread: f32,
    /// The two Moire ring sets: frequency, width, rotation (turns).
    pub rings: [[f32; 3]; 2],
    /// How far the Weave strands have run across and down (strands).
    pub weave: [f32; 2],
    /// How wide the pattern is stretched.
    pub aspect: f32,
    /// How far the pattern has moved (cells).
    pub phase: f32,
    /// Whether [`Pattern::warp`] changes anything.
    pub warped: bool,
}

impl Pattern {
    /// The offset from Center as the pattern sees it: turned, stretched and moved.
    fn warp(&self, mut dx: f32, mut dy: f32) -> (f32, f32) {
        // Grids and fields turn with Angle (the wedges and stripes use it themselves).
        if !matches!(self.kind, 0..=2 | 10) {
            let (sn, cs) = (sin_turns(self.turn), sin_turns(self.turn + 0.25));
            (dx, dy) = (dx * cs + dy * sn, dy * cs - dx * sn);
        }
        dx /= self.aspect;
        // Moving patterns drift sideways (wedges turn, rings and stripes travel).
        if !matches!(self.kind, 0..=3 | 10) {
            dx += self.phase * self.size;
        }
        (dx, dy)
    }

    /// The reveal value of point `p` (buffer pixels), 0–1.
    pub fn reveal(&self, p: [f32; 2]) -> f32 {
        let (mut dx, mut dy) = (p[0] - self.c[0], p[1] - self.c[1]);
        let s = self.size;
        if self.warped {
            (dx, dy) = self.warp(dx, dy);
        }
        // Angle from straight up, clockwise, in turns, measured from Angle.
        let ang = || (atan2_turns(dx, -dy) - self.turn - self.phase).rem_euclid(1.0);
        let v = match self.kind {
            0 => ang(),
            1 => {
                let a = ang();
                a.min(1.0 - a) * 2.0
            }
            2 => {
                let a = (ang() * 4.0).fract();
                a.min(1.0 - a) * 2.0
            }
            3 => {
                let mut r = (dx * dx + dy * dy).sqrt();
                if self.bulge != 0.0 {
                    r *= (1.0 + self.bulge * (r / self.reach - 0.5)).max(0.0);
                }
                (r / s - self.phase).rem_euclid(1.0)
            }
            4 => {
                let (fx, fy) = ((dx / s).rem_euclid(1.0) - 0.5, (dy / s).rem_euclid(1.0) - 0.5);
                (fx * fx + fy * fy).sqrt() / std::f32::consts::FRAC_1_SQRT_2
            }
            5 => {
                // Nearest of the jittered points of the 3 × 3 cells around.
                let (gx, gy) = ((dx / s).floor(), (dy / s).floor());
                let mut best = (f32::INFINITY, 0u32);
                for j in -1..=1 {
                    for i in -1..=1 {
                        let (cx, cy) = (gx + i as f32, gy + j as f32);
                        let h = hash2(cx as i32 as u32, cy as i32 as u32, self.seed);
                        let px = (cx + 0.15 + 0.7 * unit(h)) * s;
                        let py = (cy + 0.15 + 0.7 * unit(h ^ 0x9e37_79b9)) * s;
                        let d = (dx - px).powi(2) + (dy - py).powi(2);
                        if d < best.0 {
                            best = (d, h);
                        }
                    }
                }
                0.75 * unit(best.1 ^ 0x51) + 0.25 * (best.0.sqrt() / s).min(1.0)
            }
            6 => 0.5 + self.noise.fbm(dx / s, dy / s, 0.0, self.octaves, 0.5) * 0.9,
            7 => {
                let (u, w) = (dx / s, dy / s);
                let sum = sin_turns(u * 0.5) + sin_turns(w * 0.37 + 0.2) + sin_turns((u + w) * 0.29 + 0.5) + sin_turns((u * u + w * w).sqrt() * 0.4);
                0.5 + sum / 8.0
            }
            8 => {
                let off = s * 0.37 * self.spread;
                let ring = |x: f32, y: f32, [freq, wide, turn]: [f32; 3]| {
                    let (x, y) = if wide == 1.0 {
                        (x, y)
                    } else {
                        let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                        ((x * cs + y * sn) / wide, y * cs - x * sn)
                    };
                    (x * x + y * y).sqrt() * freq
                };
                let r1 = ring(dx, dy, self.rings[0]);
                let r2 = ring(dx - off, dy - off * 0.6, self.rings[1]);
                (0.5 + 0.25 * (sin_turns(r1 / s * 3.0) + sin_turns(r2 / s * 3.0))).clamp(0.0, 1.0)
            }
            9 => {
                let (cx, cy) = ((dx / s).floor(), (dy / s).floor());
                let (fx, fy) = ((dx / s).rem_euclid(1.0), (dy / s).rem_euclid(1.0));
                let across = (cx as i64 + cy as i64).rem_euclid(2) == 0;
                let run = self.weave[usize::from(!across)];
                let along = if across { fx } else { fy };
                let along = if run == 0.0 { along } else { (along - run).rem_euclid(1.0) };
                0.6 * along + 0.4 * unit(hash2(cx as i32 as u32, cy as i32 as u32, self.seed ^ 0x77))
            }
            10 => {
                let (sn, cs) = (sin_turns(self.turn), sin_turns(self.turn + 0.25));
                let across = dx * cs + dy * sn;
                (across / s - self.phase).rem_euclid(1.0)
            }
            11 | 13 => {
                // Bubbles (or small Pointalize dots): round holes opening at random moments.
                let cell = if self.kind == 13 { s * 0.25 } else { s };
                let (gx, gy) = ((dx / cell).floor(), (dy / cell).floor());
                let mut best = (f32::INFINITY, 0u32);
                for j in -1..=1 {
                    for i in -1..=1 {
                        let (cx, cy) = (gx + i as f32, gy + j as f32);
                        let h = hash2(cx as i32 as u32, cy as i32 as u32, self.seed ^ 0xb0b);
                        let px = (cx + 0.5 + 0.3 * (unit(h) - 0.5)) * cell;
                        let py = (cy + 0.5 + 0.3 * (unit(h ^ 7) - 0.5)) * cell;
                        let d = ((dx - px).powi(2) + (dy - py).powi(2)).sqrt() / cell;
                        if d < best.0 {
                            best = (d, h);
                        }
                    }
                }
                let spread = if self.kind == 13 { 0.85 } else { 0.6 };
                spread * unit(best.1 ^ 0x33) + (1.0 - spread) * (best.0 / 0.75).min(1.0)
            }
            _ => {
                // Flux: noise flowing sideways, folded by more noise.
                let a = self.noise.fbm(dx / s * 0.5, dy / s * 0.5, 2.0, 2.0, 0.5);
                0.5 + self.noise.fbm(dx / s + a * 1.5, dy / s * 0.4, 0.0, self.octaves, 0.5) * 0.9
            }
        };
        v.clamp(0.0, 1.0)
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, d: f64, lo: f64, hi: f64| fin(p.f(id), d).clamp(lo, hi) as f32;
    let mut pr = progress(p.f("progress"));
    if p.e("transition") == 1 {
        pr = 1.0 - pr;
    }
    if w == 0 || h == 0 || pr <= 0.0 {
        return Ok(());
    }
    if pr >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let c = p.point("center", [w as f64, h as f64]);
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let mut pat = Pattern {
        kind: p.e("pattern").min(PATTERNS.len() - 1),
        c: [c[0] as f32 + num("shiftX", 0.0, -1000.0, 1000.0) / 100.0 * w as f32, c[1] as f32 + num("shiftY", 0.0, -1000.0, 1000.0) / 100.0 * h as f32],
        octaves: num("octaves", 3.0, 1.0, 8.0).round(),
        bulge: num("ringBulge", 0.0, -100.0, 100.0) / 100.0,
        reach: ((w * w + h * h) as f32).sqrt() / 2.0,
        spread: num("moireSpread", 100.0, 0.0, 1000.0) / 100.0,
        rings: ["A", "B"].map(|k| {
            let get = |name: &str, d: f64| fin(p.f(&format!("moire{name}{k}")), d);
            [
                (get("Freq", 100.0).clamp(10.0, 1000.0) / 100.0) as f32,
                (get("Width", 100.0).clamp(20.0, 1000.0) / 100.0) as f32,
                (get("Rotate", 0.0) % 360.0 / 360.0) as f32,
            ]
        }),
        weave: ["weaveSpeedH", "weaveSpeedV"].map(|id| ((fin(time, 0.0) * f64::from(num(id, 0.0, -20.0, 20.0))) % 4096.0) as f32),
        turn: (fin(p.f("angle"), 0.0) / 360.0) as f32,
        size: (fin(p.f("size"), 120.0).max(2.0) as f32 * sc).max(1.0),
        seed,
        noise: Gradient::new(seed),
        aspect: num("aspect", 100.0, 10.0, 1000.0) / 100.0,
        phase: ((fin(time, 0.0) * f64::from(num("patternSpeed", 0.0, -20.0, 20.0))) % 4096.0) as f32,
        warped: false,
    };
    pat.warped = pat.aspect != 1.0 || pat.phase != 0.0 || (pat.turn != 0.0 && !matches!(pat.kind, 0..=2 | 10));
    let soft = (fin(p.f("softness"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let edge = (fin(p.f("edgeWidth"), 0.0).clamp(0.0, 50.0) / 100.0) as f32;
    let ec = p.color("edgeColor");
    let reversed = p.e("order") == 1;
    let gradient = num("gradient", 0.0, 0.0, 1000.0) / 100.0;
    let ramp = (fin(p.f("gradientAngle"), 90.0) % 360.0).to_radians();
    let ramp = [ramp.sin() as f32, -ramp.cos() as f32];
    let span = (ramp[0].abs() * w as f32 + ramp[1].abs() * h as f32).max(1.0);
    let (cx0, cy0) = (w as f32 / 2.0, h as f32 / 2.0);
    let opacity = num("edgeOpacity", 100.0, 0.0, 100.0) / 100.0;
    let shift = num("edgeShift", 0.0, -50.0, 50.0) / 100.0;
    let glow = num("glow", 0.0, 0.0, 1000.0) / 100.0;
    let halo = if glow > 0.0 { num("glowWidth", 10.0, 0.5, 100.0) / 100.0 } else { 0.0 };
    let gc = p.color("glowColor").map(|v| if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 });
    let rag = num("grunge", 0.0, 0.0, 100.0) / 100.0;
    let rough = (rag > 0.0).then(|| {
        let size = (num("grungeSize", 40.0, 2.0, 8000.0) * sc).max(2.0);
        let noise = Gradient::new(seed ^ 0x6a7);
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 4.0), |x, y| {
            [(noise.fbm(x / size, y / size, 0.0, 3.0, 0.6) * 2.0).clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
        })
    });
    let hardness = num("edgeHardness", 0.0, 0.0, 100.0) / 100.0;
    let widths = ["glowRed", "glowGreen", "glowBlue"].map(|id| num(id, 100.0, 0.0, 1000.0) / 100.0);
    let widest = widths.into_iter().fold(0.0, f32::max);
    let halo_reach = halo * widest;
    let glow_noise = num("glowNoise", 0.0, 0.0, 400.0) / 100.0;
    let sparkle = (glow > 0.0 && glow_noise > 0.0).then(|| {
        let size = (halo_reach * 200.0 * sc).max(8.0);
        let z = ((fin(time, 0.0) * f64::from(num("glowNoiseSpeed", 2.0, 0.0, 100.0))) % 4096.0) as f32;
        let noise = Gradient::new(seed ^ 0x910f);
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 4.0), |x, y| {
            [(noise.fbm(x / size, y / size, z, 2.0, 0.5) * 2.0).clamp(-1.0, 1.0), 0.0, 0.0, 0.0]
        })
    });
    // A ramp out from Center, 0 to 1 at half the frame's diagonal.
    let radial = num("radialGradient", 0.0, -1000.0, 1000.0) / 100.0;
    let (mid_x, mid_y, reach) = (c[0] as f32, c[1] as f32, pat.reach);
    // The threshold reaches past everything drawn, so both ends stay exact.
    let decor = if edge > 0.0 { edge + shift.abs() } else { 0.0 };
    let decor = if halo_reach > 0.0 { decor.max(halo_reach + shift.abs()) } else { decor };
    let extras = reversed || gradient > 0.0 || radial != 0.0 || rag > 0.0 || opacity != 1.0 || shift != 0.0 || glow > 0.0 || hardness > 0.0;
    let th = threshold(pr, soft / 2.0 + decor + rag);
    // Blobs, Plasma and Flux are smooth: their reveal values come from a coarse grid.
    let smooth = matches!(pat.kind, 6 | 7 | 12);
    let field = smooth.then(|| {
        majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(pat.size / 4.0), |x, y| [pat.reveal([x, y]), 0.0, 0.0, 0.0])
    });
    // The loop is built twice, so the plain wipe pays nothing for the extra controls.
    macro_rules! wipe_rows {
        ($extra:literal) => {
            majestic_core::par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let pt = [(i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5];
                    let sv = match &field {
                        Some(f) => f.get(y0 * w + i).map_or(0.0, |v| v[0]),
                        None => pat.reveal(pt),
                    };
                    let mut sv = if $extra && reversed { 1.0 - sv } else { sv };
                    if $extra && gradient > 0.0 {
                        let along = ((pt[0] - cx0) * ramp[0] + (pt[1] - cy0) * ramp[1]) / span + 0.5;
                        sv = (sv + gradient * along) / (1.0 + gradient);
                    }
                    if $extra && radial != 0.0 {
                        let r = ((pt[0] - mid_x).powi(2) + (pt[1] - mid_y).powi(2)).sqrt() / reach;
                        // Negative: the ramp runs inwards.
                        let ramp = if radial > 0.0 { r.min(1.0) } else { 1.0 - r.min(1.0) };
                        sv = (sv + radial.abs() * ramp) / (1.0 + radial.abs());
                    }
                    if let (true, Some(f)) = ($extra, &rough) {
                        sv += rag * f.get(y0 * w + i).map_or(0.0, |v| v[0]);
                    }
                    let d = sv - th;
                    let k = keep(d, soft);
                    let mut o = px.map(|v| v * k);
                    if edge > 0.0 {
                        // A line of Edge Color just inside the edge (or Edge Shift away from it).
                        let across = (d - shift - edge * 0.5) / (edge * 0.5).max(1e-4);
                        let mut line = bump(across);
                        if $extra && hardness > 0.0 {
                            line += (f32::from(u8::from(across.abs() < 1.0)) - line) * hardness;
                        }
                        let g = line * if $extra { opacity * 1.0 } else { k };
                        if !$extra {
                            for c in 0..3 {
                                o[c] += (ec[c] * o[3] - o[c]) * g;
                            }
                        } else if g > 0.0 {
                            let a = px[3] * keep(d - shift, soft);
                            for c in 0..3 {
                                o[c] += (ec[c] * a - o[c]) * g;
                            }
                            o[3] += (a - o[3]) * g;
                        }
                    }
                    if $extra && halo > 0.0 {
                        let mut g = glow * px[3];
                        if let Some(f) = &sparkle {
                            g *= (1.0 + glow_noise * f.get(y0 * w + i).map_or(0.0, |v| v[0])).max(0.0);
                        }
                        // Each colour has its own width.
                        let l = [0, 1, 2].map(|c| if widths[c] > 0.0 { gc[c] * g * bump((d - shift) / (halo * widths[c])) } else { 0.0 });
                        if l[0] + l[1] + l[2] > 0.0 {
                            o = blend(o, [l[0], l[1], l[2], light_alpha(l)], Blend::Add);
                        }
                    }
                    *px = o;
                }
            });
        };
    }
    if extras {
        wipe_rows!(true);
    } else {
        wipe_rows!(false);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
