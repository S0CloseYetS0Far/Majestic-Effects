//! # M_LightDissolve
//!
//! Dissolves through light (*Transition Completion* 0 % untouched, 100 % gone; key 100 → 0 %
//! to bring a layer in). The layer fades out over the middle of the transition
//! (`1 − smoothstep(0.35, 0.85, p)`) while light made from it peaks at the half-way point
//! (`k = sin²(πp) · Intensity`), so the cut hides in a burst of light. **Styles**:
//!
//! * **Glow**: the picture blurred at several sizes out to *Size* (the shared pyramid glow).
//! * **Glare** / **Glint** / **Rainbow Glint**: the bright parts throw 4- or 6-pointed star
//!   streaks *Size* long (rainbow-coloured along the spikes for Rainbow Glint).
//! * **Rays** / **Edge Rays**: light (or the picture's edges, Sobel) streaming out from
//!   *Center* (a radial blur gathering towards it).
//! * **Lens Flare**: a hot glow at *Center* with a chain of coloured rings along the line
//!   through the frame centre.
//! * **Light Leak**: warm coloured blooms washing over the frame.
//! * **Flashbulbs**: camera flashes popping at random places, more around the middle.
//! * **Zap**: lightning bolts crackling across the frame.
//! * **Film Burn**: the frame burns away in growing holes with glowing orange edges.
//!
//! *Dissolve On* runs it backwards. The light itself can be graded (saturation, hue, gamma),
//! softened and screened instead of added.
//!
//! Streaks, rays and flares are gathered on a quarter-size copy and scaled up. Light can spill
//! over transparent areas. The ends are exact.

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
use majestic_core::color::LUMA_709;
use majestic_core::fast::{atan2_turns, sin_turns};
use majestic_core::finish::hue_sat;
use majestic_core::glow::{Plan, glow, layer_sigmas, layer_weights, levels};
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::par;
use majestic_core::pyramid::{down_to, up2};
use majestic_core::sample::{Edge, Padded};
use majestic_core::transition::{PROGRESS, bump, keep, progress, threshold};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const STYLES: &[&str] = &[
    "Glow", "Glare", "Glint", "Rainbow Glint", "Rays", "Edge Rays", "Lens Flare", "Light Leak", "Flashbulbs", "Zap", "Film Burn",
];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 0),
    slider("intensity", "Intensity %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("size", "Size", 150.0, 1.0, 5000.0, 10.0, 600.0, 1),
    point("center", "Center", [0.3, 0.35]),
    color("tint", "Tint", [1.0, 0.85, 0.6, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("direction", "Transition Direction", &["Dissolve Off", "Dissolve On"], 0),
    slider("dissolveSpeed", "Dissolve Speed", 3.0, 1.0, 100.0, 1.0, 20.0, 1),
    slider("threshold", "Light Threshold %", 30.0, 0.0, 400.0, 0.0, 100.0, 0),
    color("thresholdAdd", "Threshold Add Color", [0.0, 0.0, 0.0, 1.0]),
    slider("fromAlpha", "Light From Alpha %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lightSat", "Light Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("lightHue", "Light Hue Shift", 0.0),
    slider("lightGamma", "Light Gamma", 1.0, 0.1, 10.0, 0.2, 4.0, 2),
    // Percent of the frame width.
    slider("soften", "Soften Light %", 0.0, 0.0, 50.0, 0.0, 10.0, 2),
    popup("combine", "Combine", &["Add", "Screen", "Darken"], 0),
    slider("sourceOpacity", "Source Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("affectAlpha", "Affect Alpha %", 100.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("travel", "Center Travel %", 0.0, -400.0, 400.0, -100.0, 100.0, 1),
    angle("travelAngle", "Travel Angle", 0.0),
    slider("shrink", "Shrink %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("widthX", "Glow Width X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthY", "Glow Width Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthRed", "Glow Width Red %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthGreen", "Glow Width Green %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("widthBlue", "Glow Width Blue %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("spikes", "Spike Count", 0.0, 0.0, 16.0, 0.0, 12.0, 0),
    angle("spikeRotation", "Spike Rotation", 0.0),
    slider("lengthRed", "Ray Length Red %", 100.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("lengthGreen", "Ray Length Green %", 100.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("lengthBlue", "Ray Length Blue %", 100.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("shimmer", "Ray Shimmer %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("shimmerFreq", "Shimmer Frequency", 40.0, 0.1, 500.0, 1.0, 100.0, 1),
    slider("bolts", "Max Bolts", 35.0, 1.0, 64.0, 1.0, 32.0, 0),
    slider("branching", "Bolt Branching %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("boltColor", "Bolt Color", [1.0, 1.0, 1.0, 1.0]),
    color("boltGlow", "Bolt Glow Color", [0.5, 0.65, 1.0, 1.0]),
    slider("flashes", "Max Flashes", 20.0, 0.0, 64.0, 0.0, 30.0, 0),
    slider("hold", "Hold Frames", 1.0, 1.0, 100.0, 1.0, 12.0, 0),
    slider("flashHeight", "Flash Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("flashVary", "Vary Brightness %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    popup("leakSizing", "Leak Size Change", &["Steady", "Grow and Shrink", "Grow", "Shrink"], 2),
    color("burnColor", "Burn Color", [1.0, 0.4375, 0.09375, 1.0]),
    slider("burnWidth", "Burn Edge Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("slowIn", "Slow In %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("slowOut", "Slow Out %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("glowFalloff", "Glow Falloff %", 0.0, -200.0, 200.0, -100.0, 100.0, 0),
    slider("reverseRays", "Reverse Rays %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("raysFade", "Rays Fade %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flashGamma", "Flash Gamma", 1.0, 0.1, 10.0, 0.3, 3.0, 2),
    slider("flashSizeVary", "Vary Flash Size %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("afterglow", "Flash Afterglow %", 0.0, 0.0, 95.0, 0.0, 90.0, 0),
    popup("boltEnds", "Bolt Ends", &["Random", "Start To End"], 0),
    point("boltStart", "Bolt Start", [0.5, 0.0]),
    point("boltEnd", "Bolt End", [0.5, 1.0]),
    slider("varyEnd", "Vary End Point %", 30.0, 0.0, 300.0, 0.0, 150.0, 0),
    // Layer pixels.
    slider("boltWidth", "Bolt Width", 1.0, 1.0, 32.0, 1.0, 16.0, 1),
    slider("zapGlow", "Bolt Glow Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("leakFlicker", "Leak Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("leakFlickerSpeed", "Leak Flicker Speed", 4.0, 0.0, 60.0, 0.0, 20.0, 1),
    slider("hotspot", "Flare Hotspot %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("flareRays", "Flare Rays %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("rings", "Flare Rings %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("ringSize", "Flare Ring Size %", 100.0, 5.0, 1000.0, 20.0, 300.0, 0),
    // Added in 1.24 (Glow): a second, wider glow under the first.
    slider("afterGlow", "After Glow %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("afterGlowWidth", "After Glow Width %", 180.0, 0.0, 1000.0, 0.0, 400.0, 0),
    color("afterGlowColor", "After Glow Color", [1.0, 1.0, 1.0, 1.0]),
    slider("afterGlowX", "After Glow Stretch X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("afterGlowY", "After Glow Stretch Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.lightdissolve",
    name: "M_LightDissolve",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Dissolves through light: glow, glare, glints, rays, edge rays, lens flare, light leak, flashbulbs, zap and film burn.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Layer opacity at progress `p`.
pub fn fade(p: f32) -> f32 {
    let t = ((p - 0.35) / 0.5).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Light strength at progress `p` (before Intensity): 0 at both ends, 1 half way.
pub fn burst(p: f32) -> f32 {
    let s = sin_turns(p.clamp(0.0, 1.0) * 0.5);
    s * s
}

fn spectrum(t: f32) -> [f32; 3] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|o| 0.5 + 0.5 * sin_turns(t * 0.8 + o + 0.25))
}

/// Upsample a quarter-size image back to `w × h`.
fn up_from_quarter(img: &Image, w: usize, h: usize) -> Image {
    up2(&up2(img, w.div_ceil(2), h.div_ceil(2)), w, h)
}

/// A jagged line from `a` to `z`: the midpoints pushed sideways `levels` times.
fn jag(a: [f32; 2], z: [f32; 2], levels: usize, mut hs: u32) -> Vec<[f32; 2]> {
    let mut pts = vec![a, z];
    for _ in 0..levels {
        let mut next = Vec::with_capacity(pts.len() * 2);
        for pair in pts.windows(2) {
            let (p0, p1) = (pair[0], pair[1]);
            hs = hash32(hs);
            let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
            let len = (dx * dx + dy * dy).sqrt().max(1e-3);
            let off = (unit(hs) - 0.5) * 0.4 * len;
            next.push(p0);
            next.push([(p0[0] + p1[0]) / 2.0 - dy / len * off, (p0[1] + p1[1]) / 2.0 + dx / len * off]);
        }
        next.push(z);
        pts = next;
    }
    pts
}

/// Lines thickened by `more` pixels: the largest value within reach, first along x, then y.
fn widen(core: &[f32], w: usize, h: usize, more: usize) -> Vec<f32> {
    let (lo, hi) = (more / 2, more - more / 2);
    let across: Vec<f32> = par::map(w * h, |i| {
        let (x, row) = (i % w, i - i % w);
        core.get(row + x.saturating_sub(lo)..row + (x + hi + 1).min(w)).unwrap_or_default().iter().fold(0.0, |m, v| v.max(m))
    });
    par::map(w * h, |i| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(lo)..(y + hi + 1).min(h)).fold(0.0, |m, j| across.get(j * w + x).map_or(m, |v| v.max(m)))
    })
}

/// Marks the pixels of the line through `pts` with `value`.
fn stroke(core: &mut [f32], w: usize, h: usize, pts: &[[f32; 2]], value: f32) {
    for pair in pts.windows(2) {
        let (p0, p1) = (pair[0], pair[1]);
        let steps = ((p1[0] - p0[0]).abs().max((p1[1] - p0[1]).abs()) * 1.5).ceil().clamp(1.0, 1e5) as usize;
        for st in 0..=steps {
            let t = st as f32 / steps as f32;
            let (x, y) = (p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t);
            if x >= 0.0
                && y >= 0.0
                && (x as usize) < w
                && (y as usize) < h
                && let Some(v) = core.get_mut(y as usize * w + x as usize)
            {
                *v = v.max(value);
            }
        }
    }
}

/// Slow start and end: progress with end speeds `1 − slow_in` and `1 − slow_out`.
pub fn ease(t: f32, slow_in: f32, slow_out: f32) -> f32 {
    let (a, b) = (1.0 - slow_in, 1.0 - slow_out);
    a * t * (t - 1.0) * (t - 1.0) + t * t * (3.0 - 2.0 * t) + b * t * t * (t - 1.0)
}

/// `exp(−k (i + ½ − c)²)` for `i` in `0..n`.
fn gauss_line(n: usize, c: f32, k: f32) -> Vec<f32> {
    (0..n).map(|i| {
        let d = i as f32 + 0.5 - c;
        majestic_core::fast::exp(-d * d * k)
    }).collect()
}

/// A sum of round (or squashed) Gaussian spots. Each is a row factor times a column factor, so
/// no pixel needs an exponential: centre, fall-off along x and y, colour.
fn spots(w: usize, h: usize, list: &[([f32; 2], [f32; 2], [f32; 3])]) -> Image {
    // Where each spot's column factor is worth adding.
    let lines: Vec<(usize, Vec<f32>, Vec<f32>, [f32; 3])> = list
        .iter()
        .map(|&(c, k, col)| {
            let across = gauss_line(w, c[0], k[0]);
            let from = across.iter().position(|v| *v > 1e-5).unwrap_or(w);
            let to = across.iter().rposition(|v| *v > 1e-5).map_or(from, |i| i + 1);
            (from, across.get(from..to).unwrap_or_default().to_vec(), gauss_line(h, c[1], k[1]), col)
        })
        .collect();
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        for (y, row) in band.chunks_exact_mut(w).enumerate() {
            for (from, across, down, col) in &lines {
                let v = down.get(y0 + y).copied().unwrap_or(0.0);
                if v < 1e-5 {
                    continue;
                }
                let c = col.map(|c| c * v);
                for (o, a) in row.iter_mut().skip(*from).zip(across) {
                    for j in 0..3 {
                        o[j] += a * c[j];
                    }
                }
            }
        }
    });
    out
}

/// The sum of copies of `src`, each shifted to read `(dx, dy)` away (bilinear, nothing past the
/// edges) and tinted: the streaks of a star.
fn streaks(src: &Image, taps: &[([f32; 2], [f32; 3])]) -> Image {
    let (w, h) = (src.width, src.height);
    // One transparent pixel all round, so that the two neighbours of a tap always exist.
    let pw = w + 2;
    let mut pad = vec![[0.0f32; 4]; pw * (h + 2)];
    for (y, row) in src.data.chunks_exact(w.max(1)).enumerate() {
        if let Some(to) = pad.get_mut((y + 1) * pw + 1..(y + 1) * pw + 1 + w) {
            to.copy_from_slice(row);
        }
    }
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w.max(1), |y0, band| {
        for (j, row) in band.chunks_exact_mut(w.max(1)).enumerate() {
            let y = (y0 + j) as isize;
            for &([dx, dy], col) in taps {
                let (ix, iy) = (dx.floor() as isize, dy.floor() as isize);
                let (fx, fy) = (dx - ix as f32, dy - iy as f32);
                let sy = y + iy;
                if sy < -1 || sy >= h as isize {
                    continue;
                }
                let from = (-1 - ix).max(0).min(w as isize) as usize;
                let to = (w as isize - ix).max(0).min(w as isize) as usize;
                if from >= to {
                    continue;
                }
                let start = (sy + 1) as usize * pw + (from as isize + ix + 1) as usize;
                let (Some(top), Some(low)) = (pad.get(start..start + to - from + 1), pad.get(start + pw..start + pw + to - from + 1)) else {
                    continue;
                };
                let weights = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
                for ((o, a), b) in row[from..to].iter_mut().zip(top.windows(2)).zip(low.windows(2)) {
                    for c in 0..3 {
                        o[c] += (a[0][c] * weights[0] + a[1][c] * weights[1] + b[0][c] * weights[2] + b[1][c] * weights[3]) * col[c];
                    }
                }
            }
        }
    });
    out
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut pr = progress(p.f("progress"));
    if p.e("direction") == 1 {
        pr = 1.0 - pr;
    }
    if w == 0 || h == 0 || pr <= 0.0 {
        return Ok(());
    }
    if pr >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let (slow_in, slow_out) = ((p.f("slowIn") / 100.0) as f32, (p.f("slowOut") / 100.0) as f32);
    if slow_in > 0.0 || slow_out > 0.0 {
        pr = ease(pr, slow_in, slow_out).clamp(0.0, 1.0);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let style = p.e("style").min(STYLES.len() - 1);
    let k = burst(pr) * (fin(p.f("intensity"), 100.0).max(0.0) / 100.0) as f32;
    let shrink = (p.f("shrink") / 100.0) as f32;
    let size = (fin(p.f("size"), 150.0).max(1.0) as f32 * s * (1.0 - shrink * pr)).max(1.0);
    let mut c = p.point("center", [w as f64, h as f64]);
    let (way, far) = (p.f("travelAngle").to_radians(), p.f("travel") / 100.0 * w as f64 * f64::from(pr));
    c = [c[0] + way.cos() * far, c[1] + way.sin() * far];
    let (ccx, ccy) = (c[0] as f32, c[1] as f32);
    let tint = p.color("tint");
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let now = fin(time, 0.0);
    let fr = (now * 24.0 / p.f("hold")).floor() as i64 as u32;
    let (wf, hf) = (w as f32, h as f32);
    let speed = p.f("dissolveSpeed") as f32;
    let op = if speed == 1.0 { fade(pr) } else { fade(0.6 + (pr - 0.6) * speed) } * (p.f("sourceOpacity") / 100.0) as f32;
    let thr = (p.f("threshold") / 100.0) as f32;
    let raise = p.color("thresholdAdd");
    let raise = [raise[0].max(0.0), raise[1].max(0.0), raise[2].max(0.0)];
    let from_alpha = (p.f("fromAlpha") / 100.0) as f32;

    // The light source: the picture's brighter parts (or its edges), premultiplied.
    let lumap = |q: &[f32; 4]| LUMA_709[0] * q[0] + LUMA_709[1] * q[1] + LUMA_709[2] * q[2];
    let base = Image {
        width: w,
        height: h,
        data: match style {
            5 => {
                let l: Vec<f32> = par::map(w * h, |i| lumap(&frame.pixels[i]));
                let at = |x: isize, y: isize| l.get(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize).copied().unwrap_or(0.0);
                par::map(w * h, |i| {
                    let (x, y) = ((i % w) as isize, (i / w) as isize);
                    // (A preview's pixels are further apart, so its slopes are steeper.)
                    let g = ((at(x + 1, y) - at(x - 1, y)).powi(2) + (at(x, y + 1) - at(x, y - 1)).powi(2)).sqrt() * 2.0 * s.min(1.0);
                    [g * tint[0], g * tint[1], g * tint[2], 0.0]
                })
            }
            _ => par::map(w * h, |i| {
                let q = &frame.pixels[i];
                let l = lumap(q);
                let m = ((l - thr) / (1.0 - thr).max(0.05)).clamp(0.0, 1.0);
                let mut out = [0.0; 4];
                for c in 0..3 {
                    let lit = (q[c] * m - raise[c] * q[3]).max(0.0);
                    out[c] = lit + (q[3] - lit) * from_alpha;
                }
                out
            }),
        },
    };
    let quarter = || down_to(&down_to(&base, 1), 2);
    let light: Image = match style {
        0 => {
            let sig = layer_sigmas(f64::from(size), 4);
            let wide = ["widthRed", "widthGreen", "widthBlue", "widthX", "widthY"].map(|id| p.f(id) / 100.0);
            let fall = 0.9 * (p.f("glowFalloff") / 100.0).exp2();
            let amount = (p.f("afterGlow") / 100.0) as f32;
            let broad = p.f("afterGlowWidth") / 100.0;
            let second = (amount > 0.0 && broad > 0.0).then(|| {
                let sig = layer_sigmas(f64::from(size) * broad, 4);
                let stretch = [p.f("afterGlowX") / 100.0, p.f("afterGlowY") / 100.0];
                Plan::new(&sig, &layer_weights(4, 0.9), [1.0; 3], stretch, w, h).glow(base.clone(), 0)
            });
            let mut g = if wide == [1.0; 5] {
                let lv = levels(&sig, w, h);
                glow(base, 0, &sig, &layer_weights(4, fall), &lv)
            } else {
                let weights: Vec<f64> = layer_weights(4, fall);
                Plan::new(&sig, &weights, [wide[0], wide[1], wide[2]], [wide[3], wide[4]], w, h).glow(base, 0)
            };
            par::each(&mut g.data, |_, q| {
                for j in 0..3 {
                    q[j] *= tint[j] * 1.5;
                }
            });
            if let Some(second) = second {
                let col = p.color("afterGlowColor").map(|v| v * amount * 1.5);
                par::each(&mut g.data, |i, q| {
                    for j in 0..3 {
                        q[j] += second.data.get(i).map_or(0.0, |a| a[j]) * col[j];
                    }
                });
            }
            g
        }
        1..=3 => {
            let small = quarter();
            let spikes = match p.f("spikes") as usize {
                0 if style == 1 => 4,
                0 => 6,
                n => n,
            };
            let rot = (p.f("spikeRotation") / 360.0).fraction() as f32;
            let len = size / 4.0;
            let n = len.ceil().clamp(4.0, 16.0) as usize;
            let lengths = ["lengthRed", "lengthGreen", "lengthBlue"].map(|id| (p.f(id) / 100.0) as f32);
            let even = lengths[0] == lengths[1] && lengths[1] == lengths[2];
            let stretch = [(p.f("widthX") / 100.0) as f32, (p.f("widthY") / 100.0) as f32];
            let mut taps = Vec::new();
            for sp in 0..spikes {
                let t = 0.125 + rot + sp as f32 / spikes as f32;
                let d = [sin_turns(t) * stretch[0], sin_turns(t + 0.25) * stretch[1]];
                for j in 1..=n {
                    let f = j as f32 / n as f32;
                    let wgt = (1.0 - f).powi(2) * 3.0 / n as f32;
                    if wgt <= 0.0 {
                        continue;
                    }
                    let col = if style == 3 { spectrum(f) } else { [tint[0], tint[1], tint[2]] };
                    let col = col.map(|v| v * wgt);
                    let at = |l: f32| [-d[0] * len * l * f, -d[1] * len * l * f];
                    if even {
                        taps.push((at(lengths[0]), col));
                    } else {
                        for c in 0..3 {
                            let mut one = [0.0; 3];
                            one[c] = col[c];
                            taps.push((at(lengths[c]), one));
                        }
                    }
                }
            }
            let out = streaks(&small, &taps);
            let mut big = up_from_quarter(&out, w, h);
            // The glints sit on a soft glow.
            par::each(&mut big.data, |i, q| {
                for c in 0..3 {
                    q[c] += base.data[i][c] * 0.5;
                }
            });
            big
        }
        4 | 5 => {
            let small = quarter();
            let (sw, sh) = (small.width, small.height);
            let (qx, qy) = (ccx / 4.0, ccy / 4.0);
            let n = 32;
            let src = Padded::new(&small, Edge::Transparent);
            let mut out = Image::new(sw, sh);
            let reach = (size / (wf.max(hf))).clamp(0.05, 1.0);
            let lengths = ["lengthRed", "lengthGreen", "lengthBlue"].map(|id| (p.f(id) / 100.0) as f32);
            let even = lengths[0] == lengths[1] && lengths[1] == lengths[2];
            let shimmer = (p.f("shimmer") / 100.0) as f32;
            let flicks = p.f("shimmerFreq") as f32 / 6.0;
            let noise = Gradient::new(seed ^ 0x51);
            let back = (p.f("reverseRays") / 100.0) as f32;
            let dying = (p.f("raysFade") / 100.0) as f32;
            let total: f32 = (0..n).map(|j| 1.0 - dying * j as f32 / n as f32).sum();
            let weights: [f32; 32] = std::array::from_fn(|j| (1.0 - dying * j as f32 / n as f32) * 2.0 / total.max(1e-3));
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 4];
                for (j, &wgt) in weights.iter().enumerate() {
                    // Gather towards the centre: light streams outwards from it.
                    let far = reach * j as f32 / n as f32;
                    let pull = |len: f32| {
                        let f = 1.0 - (far * len).min(1.0);
                        src.at(qx + (x - qx) * f, qy + (y - qy) * f)
                    };
                    if even {
                        let q = pull(lengths[0]);
                        for c in 0..3 {
                            acc[c] += q[c] * wgt;
                        }
                    } else {
                        for c in 0..3 {
                            acc[c] += pull(lengths[c])[c] * wgt;
                        }
                    }
                }
                // Reverse Rays: light streaming inwards as well.
                if back > 0.0 {
                    for (j, &wgt) in weights.iter().enumerate() {
                        let along = reach * j as f32 / n as f32 * back;
                        for c in 0..3 {
                            let f = 1.0 + (along * lengths[c]).min(back);
                            acc[c] += src.at(qx + (x - qx) * f, qy + (y - qy) * f)[c] * wgt;
                        }
                    }
                }
                if shimmer > 0.0 {
                    let a = atan2_turns(y - qy, x - qx);
                    let (ux, uy) = (sin_turns(a + 0.25) * flicks, sin_turns(a) * flicks);
                    let k = (1.0 + shimmer * 2.0 * noise.at(ux, uy, now as f32 * 3.0)).max(0.0);
                    acc = acc.map(|v| v * k);
                }
                *o = acc;
            });
            let mut big = up_from_quarter(&out, w, h);
            if style == 4 {
                par::each(&mut big.data, |_, q| {
                    for c in 0..3 {
                        q[c] *= tint[c];
                    }
                });
            }
            big
        }
        6 => {
            // Hot spot plus rings along the axis through the frame centre.
            let (fx, fy) = (wf / 2.0, hf / 2.0);
            let ring_pos = [-0.4f32, 0.3, 0.7, 1.2, 1.6];
            let ring_col = [[1.0, 0.5, 0.2], [0.3, 1.0, 0.5], [0.4, 0.6, 1.0], [1.0, 0.3, 0.8], [0.8, 0.8, 1.0]];
            let mut out = Image::new(w, h);
            let [hot_k, ray_k, ring_k, ring_size] = ["hotspot", "flareRays", "rings", "ringSize"].map(|id| (p.f(id) / 100.0) as f32);
            let noise = Gradient::new(seed ^ 0xf1a);
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let d0 = ((x - ccx).powi(2) + (y - ccy).powi(2)).sqrt() / size;
                let mut acc = [0.0f32; 3];
                let hot = majestic_core::fast::exp(-d0 * d0 * 2.0) * 2.0 + majestic_core::fast::exp(-d0 * 0.6) * 0.4;
                for c in 0..3 {
                    acc[c] += hot * hot_k * tint[c];
                }
                if ray_k > 0.0 {
                    let a = atan2_turns(y - ccy, x - ccx);
                    let v = noise.at(sin_turns(a + 0.25) * 7.0, sin_turns(a) * 7.0, 0.5).max(0.0);
                    let ray = v * v * 6.0 * majestic_core::fast::exp(-d0 * 0.8) * ray_k;
                    for c in 0..3 {
                        acc[c] += ray * tint[c];
                    }
                }
                for (r, (t, col)) in ring_pos.iter().zip(&ring_col).enumerate() {
                    let (rx, ry) = (ccx + (fx - ccx) * 2.0 * t, ccy + (fy - ccy) * 2.0 * t);
                    let rr = size * (0.15 + 0.1 * r as f32) * ring_size;
                    let d = ((x - rx).powi(2) + (y - ry).powi(2)).sqrt() / rr;
                    let ring = bump((d - 0.85) / 0.15) * 0.35 + if d < 1.0 { 0.08 } else { 0.0 };
                    for c in 0..3 {
                        acc[c] += ring * ring_k * col[c];
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            });
            out
        }
        7 => {
            let g = Gradient::new(seed);
            let t = pr * 2.0;
            let (flicker, rate) = ((p.f("leakFlicker") / 100.0) as f32, (now * p.f("leakFlickerSpeed")) as f32);
            let blobs: Vec<([f32; 2], [f32; 2], [f32; 3])> = (0..4u32)
                .map(|i| {
                    let z = i as f32 * 9.7;
                    let u = (0.5 + g.fbm(t + z, 0.3, z, 2.0, 0.5) * 1.2).clamp(-0.2, 1.2);
                    let v = (0.5 + g.fbm(t + z, 5.1, z, 2.0, 0.5) * 1.2).clamp(-0.2, 1.2);
                    let col = [[1.0, 0.45, 0.1], [1.0, 0.2, 0.35], [1.0, 0.85, 0.4], [0.9, 0.6, 0.2]][i as usize];
                    let change = match p.e("leakSizing") {
                        1 => 1.0 + 2.0 * burst(pr),
                        2 => 1.0 + 2.0 * pr,
                        3 => 3.0 - 2.0 * pr,
                        _ => 1.0,
                    };
                    let r = size * change * (1.2 + 0.6 * unit(hash2(i, 3, seed)));
                    let dim = if flicker > 0.0 { 1.0 - flicker * (0.5 + g.fbm(rate + z, 9.3, z, 2.0, 0.5)).clamp(0.0, 1.0) } else { 1.0 };
                    ([u * wf, v * hf], [1.0 / (r * r); 2], col.map(|c| c * 1.4 * dim))
                })
                .collect();
            spots(w, h, &blobs)
        }
        8 => {
            let n_flash = p.f("flashes") as u32;
            let vary = (p.f("flashVary") / 100.0) as f32;
            let sizes = (p.f("flashSizeVary") / 100.0) as f32;
            let squash = (100.0 / p.f("flashHeight")) as f32;
            let gamma = (p.f("flashGamma") as f32).clamp(0.1, 10.0);
            let after = (p.f("afterglow") / 100.0) as f32;
            let mut list = Vec::new();
            // Big soft flashes are added up on a smaller copy, where their hot core is still 6 or
            // more pixels wide; many of them on a coarser one still.
            let sigma = size * gamma.sqrt() / 2.45 * squash.recip().min(1.0);
            let groups = if after > 0.0 { 4 } else { 1 };
            let least = if n_flash * groups > 64 { 3.0 } else { 6.0 };
            let mut level = 0u32;
            while level < 3 && sigma >= least * (2u32 << level) as f32 && (w >> (level + 1)) >= 8 && (h >> (level + 1)) >= 8 {
                level += 1;
            }
            let down = 1.0 / (1u32 << level) as f32;
            // Earlier groups of flashes linger, each a step weaker.
            for back in 0..groups {
                let group = fr.wrapping_sub(back);
                let left = after.powi(back as i32);
                for i in 0..n_flash {
                    let hh = hash2(group, i, seed);
                    if unit(hh) >= 0.35 + 0.5 * burst(pr) {
                        continue;
                    }
                    let at = [unit(hash32(hh)) * wf, unit(hash32(hh ^ 5)) * hf];
                    let st = (1.0 + (unit(hash32(hh ^ 9)) - 0.5) * vary).max(0.0) * left;
                    let r = size * (1.0 - sizes * unit(hash32(hh ^ 13))).max(0.05);
                    // A hot core and a wide glow.
                    for (fall, gain) in [(3.0, 2.5), (0.3, 0.5)] {
                        let k = fall / (r * r * gamma * down * down);
                        list.push((at.map(|v| v * down), [k, k * squash * squash], [tint[0], tint[1], tint[2]].map(|c| c * st * gain)));
                    }
                }
            }
            let mut out = spots(w.div_ceil(1 << level), h.div_ceil(1 << level), &list);
            for l in (0..level).rev() {
                out = up2(&out, w.div_ceil(1 << l), h.div_ceil(1 << l));
            }
            out
        }
        9 => {
            // A few bolts across the frame, redrawn every frame.
            let mut core = vec![0.0f32; w * h];
            let bolts = 1 + (burst(pr) * (p.f("bolts") as f32 - 1.0)) as u32;
            let branches = (p.f("branching") / 100.0 * 6.0).round() as u32;
            let placed = p.e("boltEnds") == 1;
            let [from, to] = ["boltStart", "boltEnd"].map(|id| p.point(id, [w as f64, h as f64]).map(|v| (v as f32).clamp(-2.0 * wf.max(hf), 3.0 * wf.max(hf))));
            let loose = (p.f("varyEnd") / 100.0) as f32 * hf;
            for b in 0..bolts {
                let hh = hash2(fr, b, seed ^ 0x2a9);
                let (mut a, mut z) = ([unit(hh) * wf, 0.0], [unit(hash32(hh)) * wf, hf]);
                if placed {
                    a = from;
                    z = [to[0] + (unit(hash32(hh)) - 0.5) * loose, to[1] + (unit(hash32(hh ^ 17)) - 0.5) * loose];
                }
                let main = jag(a, z, 7, hh);
                stroke(&mut core, w, h, &main, 1.0);
                for i in 0..branches {
                    let hb = hash2(i, b, hh);
                    let from = main.get((unit(hb) * (main.len() - 1) as f32) as usize).copied().unwrap_or(a);
                    let to = [from[0] + (unit(hash32(hb)) - 0.5) * 0.6 * hf, from[1] + unit(hash32(hb ^ 7)) * 0.3 * hf];
                    stroke(&mut core, w, h, &jag(from, to, 5, hb), 0.6);
                }
            }
            let thick = ((p.f("boltWidth") as f32 * s).clamp(1.0, 64.0) - 1.0).round() as usize;
            if thick > 0 {
                core = widen(&core, w, h, thick);
            }
            // In a preview the thinnest line, one pixel, is wider than the bolt: it glows less.
            let thin = (p.f("boltWidth") as f32 * s).min(1.0);
            let mut base2 = Image::new(w, h);
            par::each(&mut base2.data, |i, o| {
                let v = core[i] * thin;
                *o = [v, v, v, 0.0];
            });
            let sig = layer_sigmas(f64::from(size * 0.3) * p.f("zapGlow") / 100.0, 3);
            let lv = levels(&sig, w, h);
            let mut g = glow(base2, 0, &sig, &layer_weights(3, 0.9), &lv);
            let (bolt, halo) = (p.color("boltColor"), p.color("boltGlow"));
            par::each(&mut g.data, |i, q| {
                for c in 0..3 {
                    q[c] = q[c] * 3.0 * halo[c] + core[i] * thin * bolt[c];
                }
            });
            g
        }
        _ => {
            // Film burn: holes burn open (noise reveal) with glowing edges.
            let g = Gradient::new(seed);
            let th = threshold(pr, 0.12);
            // The burn pattern is smooth noise: worked out every few pixels and interpolated.
            let field = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size / 8.0), |x, y| {
                [(0.5 + g.fbm(x / size, y / size, 0.0, 4.0, 0.55) * 0.9).clamp(0.0, 1.0), 0.0, 0.0, 0.0]
            });
            let glow_color = p.color("burnColor");
            let band = (0.12 * p.f("burnWidth") / 100.0) as f32;
            par::each(frame.pixels, |i, px| {
                let sv = field.get(i).map_or(0.5, |f| f[0]);
                let d = sv - th;
                let keep_k = keep(d, 0.02);
                let edge = if band > 0.0 { bump(d / band) } else { 0.0 };
                *px = px.map(|v| v * keep_k);
                let a = px[3].max(edge);
                // Film burn is the reveal itself: its light isn't scaled by the burst.
                let q = [0, 1, 2].map(|c| edge * 1.6 * glow_color[c] * a);
                for c in 0..3 {
                    px[c] += q[c];
                }
                px[3] = px[3].max(q[0].max(q[1]).max(q[2]).clamp(0.0, 1.0));
            });
            return Ok(());
        }
    };
    let mut light = light;
    let (sat, hue) = ((p.f("lightSat") / 100.0) as f32, p.f("lightHue"));
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(hue, sat));
    let inv_gamma = (1.0 / p.f("lightGamma")) as f32;
    if turned.is_some() || inv_gamma != 1.0 {
        par::each(&mut light.data, |_, q| {
            let mut g = [q[0], q[1], q[2]];
            if let Some(m) = &turned {
                g = m.map(|r| (r[0] * g[0] + r[1] * g[1] + r[2] * g[2]).max(0.0));
            }
            if inv_gamma != 1.0 {
                g = g.map(|v| majestic_core::fast::min(v.max(0.0).powf(inv_gamma), 65_504.0));
            }
            *q = [g[0], g[1], g[2], q[3]];
        });
    }
    let sigma = p.f("soften") / 100.0 * w as f64;
    if sigma > 0.25 {
        // Blurred on a quarter-size copy when that is fine enough.
        if sigma >= 4.0 {
            let mut small = down_to(&down_to(&light, 1), 2);
            majestic_core::blur::gaussian(&mut small, sigma / 4.0, sigma / 4.0);
            light = up_from_quarter(&small, w, h);
        } else {
            majestic_core::blur::gaussian(&mut light, sigma, sigma);
        }
    }
    let combine = p.e("combine");
    let screen = combine == 1;
    let cover = (p.f("affectAlpha") / 100.0) as f32;
    if combine == 0 && cover == 1.0 {
        par::each(frame.pixels, |i, px| {
            let q = &light.data[i];
            let l = [q[0] * k, q[1] * k, q[2] * k];
            let a = (l[0].max(l[1]).max(l[2])).clamp(0.0, 1.0);
            for c in 0..3 {
                let v = px[c] * op + l[c];
                px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
            }
            px[3] = (px[3] * op).max(a);
        });
        return Ok(());
    }
    par::each(frame.pixels, |i, px| {
        let q = &light.data[i];
        let l = [q[0] * k, q[1] * k, q[2] * k];
        let a = ((l[0].max(l[1]).max(l[2])) * cover).clamp(0.0, 1.0);
        for c in 0..3 {
            let under = px[c] * op;
            let v = match combine {
                1 => under + l[c].clamp(0.0, 1.0) * (1.0 - under).max(0.0),
                2 => under * (1.0 - l[c].clamp(0.0, 1.0)),
                _ => under + l[c],
            };
            px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        // Dark light covers nothing new.
        px[3] = if screen || combine == 0 { (px[3] * op).max(a) } else { px[3] * op };
    });
    Ok(())
}

#[cfg(test)]
mod tests;
