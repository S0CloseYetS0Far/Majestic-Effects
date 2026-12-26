//! # M_GlowFX
//!
//! Glows with a character, built on the same multi-size pyramid glow as M_BloomGlow
//! (`majestic_core::glow`: blur layers whose σ doubles, the widest reaching *Radius*):
//!
//! * **Rainbow**: the glow coloured by its own strength `l`: hue `1 − l/(l + 0.15·max l)` along a
//!   spectrum, red where it is strong (next to a light) through yellow, green and blue to violet
//!   where it fades out: rainbow halos, as if the light were split by a lens.
//! * **Rings**: the difference of a wide and a slightly tighter blur, a bright ring around each
//!   light at about *Radius* (*Ring Width* sets how far apart the two blurs are).
//! * **Darks**: the darkness spreads instead of the light: the dark parts (darker than
//!   1 − *Threshold*) are blurred and darken their surroundings, a smoky, moody halo.
//! * **Noise**: the glow broken up by drifting fractal noise (*Noise Size*, *Noise Speed*),
//!   for flickering, smoky or magical light.
//! * **Orthicon**: a tight glow inside a dark halo, like the image-orthicon TV tubes of the
//!   1950s (the halo can darken below the picture).
//! * **Distance**: light spills only into the darker side of each bright edge (the blur minus
//!   the light itself), red, green and blue spreading different distances (*Color Fringe*:
//!   green 1.2×, blue 1.4× as far at 100 %), for coloured edge glows on dark backgrounds.
//!
//! * **Aura** (1.20.0): the glow shades from *Tint* near the light to *Aura Color* at its
//!   fringes (by how strong it is), a two-colour halo.
//! * **Ultra** (1.20.0): the glow stretched by *Stretch X* / *Stretch Y* % (0 on one axis gives
//!   a one-way glow), with a wider, fainter *After Glow* and thin horizontal and vertical
//!   *Streaks* through the lights.
//! * **Halation** (1.20.0): film halation: a tight *Halation Color* (red-orange) glow that
//!   spills only past the edges of the highlights, as light scattered back through film.
//!
//! *Edges* set to Reflect mirrors the light past the frame, so glows don't thin out at the
//! borders.
//!
//! Light: the brightest channel above *Threshold* with a soft knee. Laid over with Screen or
//! Add (Darks multiplies), times *Strength*, tinted by *Tint* (except Rainbow).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::Fraction as _;
use majestic_core::color::{Brightness, soft_threshold};
use majestic_core::glow::{Plan, WIDTHS, layer_sigmas};
use majestic_core::fast;
use majestic_core::noise::Gradient;
use majestic_core::finish::{LIGHT, SCREEN_FIRST};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, join, popup, slider};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const MODES: &[&str] = &["Rainbow", "Rings", "Darks", "Noise", "Orthicon", "Distance", "Aura", "Ultra", "Halation"];

const OWN: &[ParamDef] = &[
    popup("mode", "Glow", MODES, 0),
    slider("threshold", "Threshold %", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("radius", "Radius", 200.0, 1.0, 5000.0, 5.0, 500.0, 1),
    slider("strength", "Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    color("tint", "Tint", [1.0, 0.85, 0.6, 1.0]),
    slider("ringWidth", "Ring Width %", 30.0, 5.0, 90.0, 5.0, 90.0, 0),
    slider("noiseSize", "Noise Size", 48.0, 2.0, 5000.0, 10.0, 600.0, 1),
    slider("noiseSpeed", "Noise Speed", 0.5, 0.0, 50.0, 0.0, 5.0, 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("blend", "Blend Mode", SCREEN_FIRST, 0),
    popup("output", "Output", &["Composite", "Glow Only"], 0),
    slider("fringe", "Color Fringe %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    // 1.20.0
    color("auraColor", "Aura Color", [0.35, 0.45, 1.0, 1.0]),
    slider("stretchX", "Stretch X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("stretchY", "Stretch Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("afterGlow", "After Glow %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("streaks", "Streaks %", 25.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("halColor", "Halation Color", [1.0, 0.3, 0.1, 1.0]),
    // 1.22.0: Rainbow and Aura colours in rings, per-colour widths, noise and halo details.
    slider("rings", "Color Rings", 3.0, 0.0, 100.0, 0.0, 12.0, 2),
    slider("ringPhase", "Ring Phase", 0.0, -1000.0, 1000.0, -1.0, 1.0, 2),
    slider("ringSpeed", "Ring Phase Speed", 1.0, -100.0, 100.0, -2.0, 2.0, 2),
    slider("ringTwist", "Ring Twist", 0.0, -20.0, 20.0, -3.0, 3.0, 2),
    slider("phaseRed", "Phase Red", 0.2, -10.0, 10.0, -1.0, 1.0, 2),
    slider("phaseGreen", "Phase Green", 0.1, -10.0, 10.0, -1.0, 1.0, 2),
    slider("phaseBlue", "Phase Blue", 0.0, -10.0, 10.0, -1.0, 1.0, 2),
    slider("noiseAmp", "Noise Amount %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("noiseOctaves", "Noise Octaves", 1.0, 1.0, 10.0, 1.0, 10.0, 0),
    slider("glowFalloff", "Falloff", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("darkness", "Halo Darkness %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("edgeMode", "Edges", &["Fade Out", "Reflect"], 0),
    slider("ringFreqRed", "Ring Count Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("ringFreqGreen", "Ring Count Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("ringFreqBlue", "Ring Count Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("outerBright", "Aura Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("thickRed", "Ring Thickness Red %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("thickGreen", "Ring Thickness Green %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("thickBlue", "Ring Thickness Blue %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("darkColor", "Darks Color %", 0.0, -200.0, 800.0, 0.0, 200.0, 0),
    color("haloColor", "Dark Halo Color", [0.0, 0.0, 0.0, 1.0]),
    slider("darkWidth", "Dark Halo Width %", 100.0, 5.0, 1000.0, 10.0, 300.0, 0),
    slider("protect", "Protect Lights %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("noiseRelY", "Noise Height %", 100.0, 2.0, 5000.0, 10.0, 500.0, 0),
    slider("spreadX", "Noise Drift X", 0.0, -10000.0, 10000.0, -200.0, 200.0, 1),
    slider("spreadY", "Noise Drift Y", 0.0, -10000.0, 10000.0, -200.0, 200.0, 1),
    slider("jitterRate", "Noise Jumps / Second", 0.0, 0.0, 1000.0, 0.0, 30.0, 1),
    slider("halSpread", "Halation Color Spread %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("halInside", "Halation Inside %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("halEdge", "Halation Edge Band", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    color("afterColor", "After Glow Color", [1.0, 1.0, 1.0, 1.0]),
    slider("afterWidth", "After Glow Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("streaksV", "Vertical Streaks %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    popup("edgeDetect", "Glow From Edges", &["Off", "Screen", "Add", "Edges Only"], 0),
    slider("texture", "Light Texture %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    // Added in 1.24 (Glow From Edges).
    slider("edgeSmooth", "Edge Smooth", 0.0, 0.0, 100.0, 0.0, 10.0, 1),
    slider("edgeThin", "Edge Thin %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + WIDTHS.len() }>(&[OWN, LIGHT, WIDTHS]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.glowfx",
    name: "M_GlowFX",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Character glows: rainbow-split, ring halos, glowing darks and noisy flickering light.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A spectrum colour, red at 0 through yellow, green, cyan and blue to violet at 1.
pub fn spectrum(t: f32) -> [f32; 3] {
    let h = t.clamp(0.0, 1.0) * 0.8 * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    match h as u32 {
        0 => [1.0, x, 0.0],
        1 => [x, 1.0, 0.0],
        2 => [0.0, 1.0, x],
        3 => [0.0, x, 1.0],
        _ => [x, 0.0, 1.0],
    }
}

fn blurred(base: &Image, sigmas: &[f64], p: &Params) -> Image {
    wide(base, sigmas, &vec![1.0; sigmas.len()], p)
}

/// [`blurred`] with a weight for each size.
fn wide(base: &Image, sigmas: &[f64], weights: &[f64], p: &Params) -> Image {
    let (w, h) = (base.width, base.height);
    glow_by(&Plan::with_widths(sigmas, weights, p, w, h), base)
}

/// The full-size glow of `base` by `plan`.
fn glow_by(plan: &Plan, base: &Image) -> Image {
    let (w, h) = (base.width, base.height);
    if plan.base_level() == 0 {
        let copy = Image { width: w, height: h, data: par::to_vec(&base.data) };
        return plan.glow(copy, 0);
    }
    // Every size is worked out at half resolution or less: so is the sum, and then enlarged.
    let half = plan.glow(majestic_core::pyramid::down2(base), 1);
    majestic_core::pyramid::up2(&half, w, h)
}

/// The colour rings of a glow: how far out a pixel is, told from how faint the glow is there
/// (a Gaussian's `√(2 ln(peak / level))` is the distance in σ), turned into a wave per colour.
struct Rings {
    count: f32,
    /// Where the rings start, in turns (Ring Phase and its speed).
    turn: f32,
    /// Phase Red / Green / Blue (Aura).
    phase: [f32; 3],
    /// Ring count of each colour, times the shared count.
    freq: [f32; 3],
    twist: f32,
    per_top: f32,
    /// How far out (in thirds of σ) each level of the glow lies, from [`FAINT`] up to the peak.
    far: Vec<f32>,
}

/// The faintest level (of the strongest glow) that rings are still told apart at.
const FAINT: f32 = 1.0 / 65536.0;

impl Rings {
    fn new(p: &Params, time: f64, top: f32) -> Option<Rings> {
        let count = p.f("rings") as f32;
        let turn = p.f("ringPhase") + time * p.f("ringSpeed");
        (count > 0.0).then(|| Rings {
            count,
            turn: turn.fraction() as f32,
            phase: ["phaseRed", "phaseGreen", "phaseBlue"].map(|id| p.f(id).fraction() as f32),
            freq: ["ringFreqRed", "ringFreqGreen", "ringFreqBlue"].map(|id| (p.f(id) / 100.0) as f32),
            twist: p.f("ringTwist") as f32,
            per_top: 1.0 / top,
            far: (0..=(16u32 << 5))
                .map(|i| {
                    let x = f32::from_bits(FAINT.to_bits() + (i << 18) + (1 << 17)).min(1.0);
                    (2.0 * (1.0 / x).ln()).sqrt() / 3.0
                })
                .collect(),
        })
    }

    /// Which table entry the mean light `l` falls in: the leading bits of the level (32 steps
    /// per doubling). A logarithm and a square root at every pixel cost more than the glow.
    #[inline(always)]
    fn step(&self, l: f32) -> usize {
        ((fast::clamp(l * self.per_top, FAINT, 1.0).to_bits() - FAINT.to_bits()) >> 18) as usize
    }

    /// `paint` of each table entry (how many rings out it is): without a twist the colour
    /// depends on the level only, so it is looked up.
    fn table(&self, paint: impl Fn(f32) -> [f32; 3]) -> Vec<[f32; 3]> {
        self.far.iter().map(|far| paint(far * self.count)).collect()
    }

    /// How many rings out pixel `i` of `sum` is (mean light `l`), with the twist's share.
    fn position(&self, sum: &[Px], w: usize, i: usize, l: f32) -> f32 {
        let far = self.far.get(self.step(l)).copied().unwrap_or(0.0);
        // Which way the light lies: up the slope of the glow.
        let level = |j: usize| sum.get(j).map_or(l, |q| (q[0] + q[1] + q[2]) / 3.0);
        let (gx, gy) = (level(i + 1) - level(i.saturating_sub(1)), level(i + w) - level(i.saturating_sub(w)));
        far * self.count + majestic_core::fast::atan2_turns(gy, gx) * self.twist.round()
    }

    /// The colour wheel going round once per ring, red next to the light.
    fn wheel(&self, at: f32) -> [f32; 3] {
        let h = |f: f32| {
            let t = at * f + self.turn;
            (t - t.floor()) * 6.0
        };
        let ramp = |h: f32| fast::clamp((if h >= 6.0 { h - 6.0 } else { h } - 3.0).abs() - 1.0, 0.0, 1.0);
        [ramp(h(self.freq[0])), ramp(h(self.freq[1]) + 4.0), ramp(h(self.freq[2]) + 2.0)]
    }

    /// A wave of light per colour, 0–1, shifted by its own phase.
    fn wave(&self, at: f32) -> [f32; 3] {
        std::array::from_fn(|c| 0.5 - 0.5 * fast::sin_turns(at * self.freq[c] + self.turn - self.phase[c] + 0.25))
    }
}

/// The strongest glow (mean of red, green, blue) in the frame, at least 1e-6.
fn strongest(img: &Image) -> f32 {
    let top = |band: &[Px]| band.iter().map(|o| (o[0] + o[1] + o[2]) / 3.0).fold(0.0f32, f32::max);
    let chunks: Vec<&[Px]> = img.data.chunks(64 * 1024).collect();
    par::jobs(chunks.len(), |i| top(chunks[i])).into_iter().fold(0.0f32, f32::max).max(1e-6)
}

/// `img` with a margin of `mx` / `my` pixels all round, the picture mirrored into it.
fn mirrored(img: &Image, mx: usize, my: usize) -> Image {
    let (w, h) = (img.width, img.height);
    let fold = |i: usize, m: usize, n: usize| {
        let u = (i as isize - m as isize).rem_euclid(2 * n as isize) as usize;
        if u >= n { 2 * n - 1 - u } else { u }
    };
    let mut out = Image::new(w + 2 * mx, h + 2 * my);
    let ow = out.width;
    par::rows(&mut out.data, ow, |y0, band| {
        for (j, o) in band.iter_mut().enumerate() {
            *o = img.data[fold(y0 + j / ow, my, h) * w + fold(j % ow, mx, w)];
        }
    });
    out
}

/// `img` times drifting fractal noise, `amount` of it. `origin` is the frame's corner in `img`.
fn noisy(img: &mut Image, p: &Params, time: f64, s: f64, origin: (usize, usize), amount: f32) {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let size = fin(p.f("noiseSize"), 48.0).max(2.0) * s;
    let tall = size * (fin(p.f("noiseRelY"), 100.0).max(2.0) / 100.0);
    let time = fin(time, 0.0);
    let jump = (time * p.f("jitterRate")).floor();
    let z = time * fin(p.f("noiseSpeed"), 0.5) + jump * 7.31;
    let drift = (p.f("spreadX") * s * time / size, p.f("spreadY") * s * time / tall);
    let noise = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    // Octaves finer than 2 px, or past the 8th (under 1/256 of the weight), are not worth their cost.
    let octaves = (p.f("noiseOctaves") as f32).min(fast::clamp(size.log2() as f32, 1.0, 8.0));
    let w = img.width.max(1);
    par::rows(&mut img.data, w, |y0, band| {
        let (mut line, mut scratch) = (vec![0.0f32; w], Vec::new());
        for (j, row) in band.chunks_exact_mut(w).enumerate() {
            // A row without light needs no noise.
            if row.iter().all(|o| o[0] <= 0.0 && o[1] <= 0.0 && o[2] <= 0.0) {
                continue;
            }
            let y = ((y0 + j) as f64 - origin.1 as f64) / tall - drift.1;
            let x = -(origin.0 as f64) / size - drift.0;
            noise.fbm_row(x, 1.0 / size, y, z, octaves, 0.5, &mut scratch, &mut line);
            for (o, n) in row.iter_mut().zip(&line) {
                let n = (0.5 + n * 1.4 - 1.0) * amount;
                let n = fast::clamp(1.0 + n, 0.0, 1.0 + 0.5 * amount.max(1.0));
                for v in o.iter_mut().take(3) {
                    *v *= n;
                }
            }
        }
    });
}

/// The outlines of the light (Sobel on its mean), mixed with it as *Glow From Edges* says.
fn outlines(base: &Image, how: usize, thin: f32) -> Image {
    let (w, h) = (base.width, base.height);
    let mut out = Image::new(w, h);
    let mean = |x: usize, y: usize| {
        let q = &base.data[y.min(h - 1) * w + x.min(w - 1)];
        (q[0] + q[1] + q[2]) / 3.0
    };
    let slope = |x: usize, y: usize| {
        let (l, r, u, d) = (x.saturating_sub(1), x + 1, y.saturating_sub(1), y + 1);
        let gx = mean(r, u) + 2.0 * mean(r, y) + mean(r, d) - mean(l, u) - 2.0 * mean(l, y) - mean(l, d);
        let gy = mean(l, d) + 2.0 * mean(x, d) + mean(r, d) - mean(l, u) - 2.0 * mean(x, u) - mean(r, u);
        (gx, gy)
    };
    let strength = |(gx, gy): (f32, f32)| fast::min((gx * gx + gy * gy).sqrt() * 0.5, 1.0);
    par::each(&mut out.data, |i, o| {
        let (x, y) = (i % w, i / w);
        let g = slope(x, y);
        let mut e = strength(g);
        // Thinning: a pixel that is not the crest across its edge is taken down.
        if thin > 0.0 && e > 0.0 {
            let (sx, sy) = if g.0.abs() >= g.1.abs() { (1usize, 0usize) } else { (0, 1) };
            let before = strength(slope(x.saturating_sub(sx), y.saturating_sub(sy)));
            let after = strength(slope((x + sx).min(w - 1), (y + sy).min(h - 1)));
            if e < before || e <= after {
                e *= 1.0 - thin;
            }
        }
        let q = base.data[i];
        for c in 0..3 {
            let edge = e * if mean(x, y) > 0.0 { q[c] / mean(x, y) } else { 1.0 };
            o[c] = match how {
                1 => q[c] + edge - q[c] * edge.min(1.0),
                2 => q[c] + edge,
                _ => edge,
            };
        }
    });
    out
}

/// Darks: spread darkness, with the light controls that make sense for it.
fn finish_darks(frame: &mut Frame, p: &Params, time: f64, g: &Image, strength: f32, only: bool) {
    let w = frame.width.max(1);
    let pc = |id: &str| (p.f(id) / 100.0) as f32;
    let (under, bright, colored, haze) = (pc("under"), pc("sourceBright"), pc("darkColor"), pc("atmosphere"));
    let drift = (haze > 0.0).then(|| {
        let freq = p.f("atmosFreq") as f32 / w as f32;
        let detail = pc("atmosDetail");
        let octaves = 1.0 + 4.0 * detail;
        let n = Gradient::new(0xa705 ^ p.f("atmosSeed") as u32);
        let t = (time * p.f("atmosSpeed")) as f32;
        let step = majestic_core::fill::grid_step(1.0 / (freq * octaves.ceil().exp2() * 0.5));
        majestic_core::fill::coarse_field(w, frame.height, step, |x, y| {
            let v = n.fbm(x * freq + t * 0.15, y * freq - t * 0.05, t * 0.25, octaves, 0.35 + 0.4 * detail);
            [fast::max(1.0 + haze * 2.0 * v, 0.0), 0.0, 0.0, 0.0]
        })
    });
    par::rows(frame.pixels, w, |y0, band| {
        for (j, px) in band.iter_mut().enumerate() {
            let i = y0 * w + j;
            let q = g.data[i];
            let mut k = strength * (1.0 - under * px[3]);
            if let Some(d) = &drift {
                k *= d[i][0];
            }
            let d: [f32; 3] = std::array::from_fn(|c| {
                // Grey darkness is the same in every channel (red's width).
                let v = if colored == 0.0 { q[0] } else { q[0] + colored * (q[c] - q[0]) };
                fast::clamp(v * k, 0.0, 1.0)
            });
            if only {
                *px = [0.0, 0.0, 0.0, d[0].max(d[1]).max(d[2])];
                continue;
            }
            for c in 0..3 {
                px[c] *= bright * (1.0 - d[c]);
            }
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    if p.e("mode") == 2 {
        return draw(frame, p, time); // a glow of darkness isn't light to combine
    }
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let strength = (fin(p.f("strength"), 100.0).max(0.0) / 100.0) as f32;
    let only = p.e("output") == 1;
    if w == 0 || h == 0 || (strength <= 0.0 && !only) {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let mode = p.e("mode").min(MODES.len() - 1);
    let thr = (fin(p.f("threshold"), 60.0).clamp(0.0, 100.0) / 100.0) as f32;
    let radius = fin(p.f("radius"), 80.0).max(1.0) * s;
    let tint = p.color("tint");

    // The light (or, for Darks, the darkness) to spread.
    let from_alpha = (p.f("fromAlpha") / 100.0) as f32;
    let colored = p.f("darkColor") != 0.0;
    let mut base = Image::new(w, h);
    par::rows(&mut base.data, w, |y0, band| {
        for (o, px) in band.iter_mut().zip(&frame.pixels[y0 * w..]) {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let rgb = [px[0] / a, px[1] / a, px[2] / a];
            let b = Brightness::MaxChannel.of(rgb);
            if mode == 2 {
                let d = (1.0 - b).max(0.0);
                let mut k = soft_threshold(d, thr, 0.1) * a;
                k += (a - k) * from_alpha;
                *o = [k, k, k, 0.0];
                if colored && d > 0.0 {
                    // Each channel as dark as it is: the shadow takes the dark area's colour.
                    for c in 0..3 {
                        o[c] = k * fast::clamp((1.0 - rgb[c]) / d, 0.0, 4.0);
                    }
                }
            } else {
                let k = if b > 0.0 { soft_threshold(b, thr, 0.1) / b } else { 0.0 };
                *o = [px[0] * k, px[1] * k, px[2] * k, 0.0];
            }
        }
    });

    // Reflected edges: work on a larger picture with the light mirrored past the frame.
    let margin = |axis: &str, len: usize| {
        if p.e("edgeMode") != 1 {
            return 0;
        }
        let reach = radius * p.f(axis) / 100.0 * p.f("widthGreen").max(p.f("widthBlue")) / 100.0;
        // An eighth of the frame at most: the padded copies must fit the host's memory.
        (fast::clamp(reach as f32, 0.0, 1e6).ceil() as usize).min(len / 8)
    };
    let (mx, my) = (margin("widthX", w), margin("widthY", h));
    let padded = mx > 0 || my > 0;
    if padded {
        base = mirrored(&base, mx, my);
    }
    let frame_size = (w, h);
    let (w, h) = (base.width, base.height);
    let sig = layer_sigmas(radius, 4);
    let mut g = match mode {
        0 => {
            // The glow coloured by its own strength: strong (near a light) red, fading through
            // the spectrum to violet where it is faint (the edge of the haze).
            let mut sum = blurred(&base, &sig, p);
            // Relative to the strongest glow in the frame, so the colours don't depend on how
            // bright the lights are.
            let top = strongest(&sum);
            let k = 0.15 * top;
            let rings = Rings::new(p, time, top).filter(|r| r.count > 1.0);
            let slope = rings.as_ref().filter(|r| r.twist != 0.0).map(|_| par::to_vec(&sum.data));
            let table = rings.as_ref().filter(|r| r.twist == 0.0).map(|r| r.table(|at| r.wheel(at)));
            par::each(&mut sum.data, |i, o| {
                let l = (o[0] + o[1] + o[2]) / 3.0;
                let c = match &rings {
                    // Several rings: the spectrum round and round.
                    Some(r) => match &table {
                        Some(t) => t.get(r.step(l)).copied().unwrap_or([0.0; 3]),
                        None => r.wheel(r.position(slope.as_deref().unwrap_or(&[]), w, i, l)),
                    },
                    None => spectrum(1.0 - l / (l + k)),
                };
                for ch in 0..3 {
                    o[ch] = l * c[ch] * 1.5;
                }
            });
            sum
        }
        1 => {
            let outer = radius / 3.0;
            let width = fin(p.f("ringWidth"), 30.0).clamp(5.0, 90.0) / 100.0;
            let a = blurred(&base, &[outer], p);
            // Thickness: how much tighter each colour's inner blur is than the outer one.
            let v = |id: &str| p.f(id) / 100.0;
            let tight = |w_id: &str, t_id: &str| v(w_id) * (1.0 - (width * v(t_id)).clamp(0.02, 0.98));
            let rgb = [tight("widthRed", "thickRed"), tight("widthGreen", "thickGreen"), tight("widthBlue", "thickBlue")];
            let plan = Plan::new(&[outer], &[1.0], rgb, [v("widthX"), v("widthY")], w, h);
            let b = glow_by(&plan, &base);
            let mut r = a;
            par::each(&mut r.data, |i, o| {
                let q = &b.data[i];
                for ch in 0..3 {
                    o[ch] = (o[ch] - q[ch]).max(0.0) * 4.0 * tint[ch];
                }
            });
            r
        }
        6 => {
            // Aura: tint near the light, aura colour at the fringe.
            let mut sum = blurred(&base, &sig, p);
            let top = strongest(&sum);
            let k = 0.15 * top;
            let bright = (p.f("outerBright") / 100.0) as f32;
            let outer = p.color("auraColor").map(|v| v * bright);
            let rings = Rings::new(p, time, top);
            let slope = rings.as_ref().filter(|r| r.twist != 0.0).map(|_| par::to_vec(&sum.data));
            let table = rings.as_ref().filter(|r| r.twist == 0.0).map(|r| r.table(|at| r.wave(at)));
            par::each(&mut sum.data, |i, o| {
                let l = (o[0] + o[1] + o[2]) / 3.0;
                let t = l / (l + k);
                let wave = rings.as_ref().map_or([1.0; 3], |r| match &table {
                    Some(t) => t.get(r.step(l)).copied().unwrap_or([0.0; 3]),
                    None => r.wave(r.position(slope.as_deref().unwrap_or(&[]), w, i, l)),
                });
                for ch in 0..3 {
                    o[ch] = l * 1.4 * wave[ch] * (outer[ch] + (tint[ch] - outer[ch]) * t);
                }
            });
            sum
        }
        7 => {
            let pc = |id: &str, fb: f64, hi: f64| fin(p.f(id), fb).clamp(0.0, hi) / 100.0;
            let (sx, sy) = (pc("stretchX", 100.0, 1000.0), pc("stretchY", 100.0, 1000.0));
            let (after, streaks) = (pc("afterGlow", 50.0, 400.0) as f32, pc("streaks", 25.0, 400.0) as f32);
            let how = p.e("edgeDetect");
            if how > 0 {
                let smooth = fin(p.f("edgeSmooth"), 0.0).clamp(0.0, 100.0) * s as f64;
                if smooth > 0.1 {
                    majestic_core::blur::gaussian(&mut base, smooth, smooth);
                }
                base = outlines(&base, how, pc("edgeThin", 0.0, 100.0) as f32);
            }
            let texture = (p.f("texture") / 100.0) as f32;
            if texture > 0.0 {
                noisy(&mut base, p, time, s, (mx, my), texture);
            }
            let r = radius / 3.0;
            // Wide blurs on a smaller copy (the level where the narrower σ is still ≥ 2 px),
            // scaled back up.
            let soft_blur = |sxx: f64, syy: f64| -> Image {
                // Down while the narrow side stays ≥ 1 px there, or the wide side ≥ 24 px (thin
                // streaks then get a little softer across, which glow streaks are anyway).
                let (lo, hi) = (sxx.min(syy).max(0.0), sxx.max(syy).max(0.0));
                let mut level = 0u32;
                while level < 3 && (lo / f64::from(2u32 << level) >= 1.0 || hi / f64::from(2u32 << level) >= 24.0) {
                    level += 1;
                }
                let mut small = majestic_core::pyramid::down_levels(&base, level);
                let f = f64::from(1u32 << level);
                majestic_core::blur::gaussian(&mut small, sxx / f, syy / f);
                if level == 0 {
                    return small;
                }
                let pad = majestic_core::sample::Padded::new(&small, majestic_core::sample::Edge::Transparent);
                let inv = 1.0 / f as f32;
                let mut out = Image::new(w, h);
                par::rows(&mut out.data, w, |y0, band| {
                    for (i, o) in band.iter_mut().enumerate() {
                        let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                        *o = pad.at(x * inv, y * inv);
                    }
                });
                out
            };
            // The glow itself: tight and bright to wide and faint, as Falloff says (at 0 all its
            // sizes glow alike, towards 100 the light stays close).
            let fall = p.f("glowFalloff").clamp(0.0, 100.0) / 100.0;
            let sizes = layer_sigmas(radius, 4);
            let share: Vec<f64> = (0..sizes.len()).map(|i| (1.0 - fall).powi(i as i32).max(1e-4)).collect();
            let all: f64 = share.iter().sum();
            let share: Vec<f64> = share.iter().map(|v| v / all).collect();
            let v = |id: &str| p.f(id) / 100.0;
            let plan = Plan::new(&sizes, &share, [v("widthRed"), v("widthGreen"), v("widthBlue")], [sx * v("widthX"), sy * v("widthY")], w, h);
            let mut g = plan.glow(Image { width: w, height: h, data: par::to_vec(&base.data) }, 0);
            let add = |g: &mut Image, sxx: f64, syy: f64, rgb: [f32; 3]| {
                if rgb == [0.0; 3] {
                    return;
                }
                let b = soft_blur(sxx, syy);
                par::each(&mut g.data, |i, o| {
                    let q = &b.data[i];
                    for ch in 0..3 {
                        o[ch] += q[ch] * rgb[ch];
                    }
                });
            };
            let ac = p.color("afterColor");
            let aw = pc("afterWidth", 100.0, 1000.0);
            add(&mut g, r * sx * 2.5 * aw, r * sy * 2.5 * aw, [ac[0] * after, ac[1] * after, ac[2] * after]);
            add(&mut g, radius * 2.0, 0.6, [streaks * 3.0; 3]);
            add(&mut g, 0.6, radius * 2.0, [streaks * 3.0 * pc("streaksV", 100.0, 1000.0) as f32; 3]);
            par::each(&mut g.data, |_, o| {
                for ch in 0..3 {
                    o[ch] *= tint[ch] * 1.3;
                }
            });
            g
        }
        8 => {
            // Halation: a tight glow, only past the highlights' edges.
            let hc = p.color("halColor");
            let v = |id: &str| p.f(id) / 100.0;
            let spread = 1.0 + v("halSpread");
            let rgb = [v("widthRed") * spread, v("widthGreen"), v("widthBlue") / spread];
            // Edge Band: only the rim of each highlight scatters.
            let band = p.f("halEdge") * s / 3.0;
            let mut emit = base;
            if band > 0.0 {
                let inner = blurred(&emit, &[band], p);
                par::each(&mut emit.data, |i, o| {
                    for ch in 0..3 {
                        o[ch] = fast::max(o[ch] - inner.data[i][ch], 0.0) * 2.0;
                    }
                });
            }
            let plan = Plan::new(&[radius / 6.0], &[1.0], rgb, [v("widthX"), v("widthY")], w, h);
            let b = glow_by(&plan, &emit);
            let keep = 1.0 - v("halInside") as f32;
            let mut out = Image::new(w, h);
            par::each(&mut out.data, |i, o| {
                let (q, l) = (&b.data[i], &emit.data[i]);
                let v = ((q[0] + q[1] + q[2]) - (l[0] + l[1] + l[2]) * keep).max(0.0) / 3.0 * 3.0;
                // With no spread the three blurs are alike and the halo takes its colour only.
                let mean = (q[0] + q[1] + q[2]) / 3.0;
                let tilt: [f32; 3] = std::array::from_fn(|c| if spread > 1.0 && mean > 0.0 { q[c] / mean } else { 1.0 });
                *o = [v * hc[0] * tilt[0], v * hc[1] * tilt[1], v * hc[2] * tilt[2], 0.0];
            });
            out
        }
        5 => {
            // Distance: the glow (each colour as wide as its Width) minus the light itself, so it
            // spills only outward (into the darker side of each edge).
            let fringe = fin(p.f("fringe"), 100.0).clamp(0.0, 400.0) / 100.0;
            let v = |id: &str| 1.0 + (p.f(id) / 100.0 - 1.0) * fringe;
            let stretch = [p.f("widthX") / 100.0, p.f("widthY") / 100.0];
            let plan = Plan::new(&[radius / 3.0], &[1.0], [v("widthRed"), v("widthGreen"), v("widthBlue")], stretch, w, h);
            let mut out = plan.glow(Image { width: w, height: h, data: par::to_vec(&base.data) }, 0);
            par::each(&mut out.data, |i, o| {
                for ch in 0..3 {
                    o[ch] = (o[ch] - base.data[i][ch]).max(0.0) * 2.5 * tint[ch];
                }
            });
            out
        }
        4 => {
            // Orthicon: a tight glow inside a dark halo (the old image-orthicon tube look):
            // the wide blur minus the tight one, where it exceeds it, darkens.
            let dark = (p.f("darkness") / 100.0) as f32;
            let tight = blurred(&base, &sig[..2], p);
            let stretch = p.f("darkWidth") / 100.0;
            let far: Vec<f64> = sig[2..].iter().map(|v| v * stretch).collect();
            let wide = blurred(&base, &far, p);
            let halo = p.color("haloColor");
            let protect = (p.f("protect") / 100.0) as f32;
            let mut o = tight;
            par::each(&mut o.data, |i, q| {
                let wd = &wide.data[i];
                for ch in 0..3 {
                    let spared = 1.0 - protect * fast::clamp(q[ch] * 2.0, 0.0, 1.0);
                    q[ch] = q[ch] * 1.3 * tint[ch] - (wd[ch] * 1.6).min(0.6) * dark * spared * (1.0 - halo[ch]);
                }
            });
            o
        }
        _ => {
            let mut g = blurred(&base, &sig, p);
            if mode == 3 {
                let amp = (p.f("noiseAmp") / 100.0) as f32;
                noisy(&mut g, p, time, s, (mx, my), amp);
            }
            if mode != 2 {
                par::each(&mut g.data, |_, o| {
                    for ch in 0..3 {
                        o[ch] *= tint[ch];
                    }
                });
            }
            g
        }
    };
    if padded {
        let (fw, fh) = frame_size;
        let mut cut = Image::new(fw, fh);
        par::rows(&mut cut.data, fw, |y0, band| {
            for (j, o) in band.iter_mut().enumerate() {
                *o = g.data[(my + y0 + j / fw) * w + mx + j % fw];
            }
        });
        g = cut;
    }
    let (w, _) = frame_size;
    if mode == 2 {
        finish_darks(frame, p, time, &g, strength, only);
        return Ok(());
    }
    let add = p.e("blend") == 1;
    par::rows(frame.pixels, w, |y0, band| {
        for (px, q) in band.iter_mut().zip(&g.data[y0 * w..]) {
            let q = [q[0] * strength, q[1] * strength, q[2] * strength];
            if only {
                let a = q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0);
                *px = [q[0], q[1], q[2], a];
                continue;
            }
            for c in 0..3 {
                let v = if add { px[c] + q[c] } else { px[c] + q[c] - px[c] * q[c].min(1.0) };
                px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
            }
            px[3] = px[3].max(q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
