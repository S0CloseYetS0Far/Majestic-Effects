//! # M_LayerMix
//!
//! Effects that combine this layer (**A**) with a *Second Layer* (**B**), read from EffectCraft
//! at the same time (`layer_input`). Native helper only: a WebAssembly plug-in can't read
//! other layers. *Swap Layers* exchanges A and B.
//!
//! * **Blend**: A laid over B with a blend mode (the W3C compositing formulas, premultiplied:
//!   `co = cs·(1 − ab) + cb·(1 − as) + as·ab·B(Cs, Cb)`), at *Layer Opacity*.
//! * **Math**: a per-channel operation on the straight colours: add, subtract, multiply,
//!   divide, min, max, average, difference, screen, modulo (wraps past 1), bounce (folds back
//!   past 1), xor (of the 8-bit values).
//! * **Light Wrap**: B's light, blurred by *Wrap Width*, bleeds over A's edges (where A's
//!   blurred coverage falls off), and *Flash Onto Second* % of A's light spills onto B around
//!   A; then A over B, or A alone.
//! * **Lens Blur**: B is a lens. Its brightness, smoothed by *Lens Smoothness*, has a slope;
//!   A is blurred along that slope by up to *Lens Blur* px and pushed along it by *Lens Warp*
//!   px (*Blur Direction* turns it). Simple shapes in B make glassy distortions. *Lens Chroma
//!   Spread* pushes red further and blue less than green, splitting colour at the lens edges.
//! * **Matte**: A takes its matte from B (alpha or luminance, optionally inverted), shrunk or
//!   grown, softened and roughened by *Matte Edge Noise* (`majestic_core::matte`).
//! * **Rack Focus**: A over B, with A blurred by *Rack* % of *Rack Blur* and B by the rest:
//!   animate *Rack* from 0 to 100 to pull focus from A to B.
//! * **Convolve**: A is convolved with B as the kernel (B's visible part, fitted into *Kernel
//!   Size* px): every bright point of A is stamped with B's shape (bokeh, glare, starbursts).
//!   *Highlight Threshold* / *Highlight Boost* make the bright parts count more; *Color Kernel*
//!   uses B's colours. Large kernels run on a smaller copy (at most 15 × 15 taps).
//!
//! *Mix* blends the result with the untouched layer.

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
use majestic_core::color::{Brightness, luma, soft_threshold};
use majestic_core::finish::hue_sat;
use majestic_core::matte::{Refine, refine};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, layer, popup, slider};
use majestic_core::sample::{Edge, Padded, bilinear_edge};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, blur, bokeh, par, pyramid};

pub const MODES: &[&str] = &["Blend", "Math", "Light Wrap", "Lens Blur", "Matte", "Rack Focus", "Convolve"];
pub const BLENDS: &[&str] = &[
    "Normal", "Add", "Multiply", "Screen", "Overlay", "Soft Light", "Hard Light", "Difference", "Exclusion", "Lighten",
    "Darken", "Color Dodge", "Color Burn", "Hue", "Saturation", "Color", "Luminosity", "Dissolve", "Subtract",
    "Linear Burn", "Linear Light", "Vivid Light", "Pin Light",
];
pub const OPS: &[&str] =
    &["Add", "Subtract", "Multiply", "Divide", "Min", "Max", "Average", "Difference", "Screen", "Modulo", "Bounce", "Xor", "Overlay", "And", "Or", "Round"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Mode", MODES, 0),
    layer("other", "Second Layer"),
    checkbox("swap", "Swap Layers", false),
    popup("blend", "Blend Mode", BLENDS, 0),
    slider("fgOpacity", "Layer Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("op", "Math Operation", OPS, 0),
    slider("wrapWidth", "Wrap Width", 30.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("wrapAmount", "Wrap Amount %", 80.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("flashBack", "Flash Onto Second %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    popup("wrapOut", "Wrap Output", &["Composite", "Layer Only"], 0),
    slider("lensBlur", "Lens Blur", 30.0, 0.0, 2000.0, 0.0, 200.0, 1),
    slider("lensWarp", "Lens Warp", 0.0, -2000.0, 2000.0, -200.0, 200.0, 1),
    slider("lensSmooth", "Lens Smoothness", 8.0, 0.5, 500.0, 0.5, 60.0, 1),
    angle("lensAngle", "Blur Direction", 0.0),
    popup("matteFrom", "Matte From", &["Alpha", "Luminance", "Inverted Alpha", "Inverted Luminance"], 0),
    slider("matteGrow", "Matte Shrink / Grow", 0.0, -500.0, 500.0, -50.0, 50.0, 1),
    slider("matteSoft", "Matte Softness", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("rack", "Rack %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("rackBlur", "Rack Blur", 20.0, 0.0, 1000.0, 0.0, 100.0, 1),
    slider("kernelSize", "Kernel Size", 40.0, 1.0, 1000.0, 3.0, 200.0, 1),
    slider("hiThreshold", "Highlight Threshold %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("boost", "Highlight Boost %", 200.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    checkbox("colorKernel", "Color Kernel", false),
    popup("convCombine", "Convolve Combine", &["Convolve Only", "Screen", "Add", "Difference"], 0),
    slider("mix", "Mix %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // 1.19.0: Matte mode edge noise.
    slider("matteNoise", "Matte Edge Noise", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("matteNoiseSize", "Matte Noise Size", 40.0, 2.0, 5000.0, 5.0, 300.0, 1),
    slider("matteNoiseSpeed", "Matte Noise Speed", 1.0, 0.0, 50.0, 0.0, 5.0, 2),
    // 1.20.0: Lens Blur's warp per colour channel.
    slider("lensChroma", "Lens Chroma Spread %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    // Each input and the result can be graded; the inputs can be softened first.
    slider("aLights", "A Lights %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("aDarks", "A Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("aSat", "A Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("aHue", "A Hue Shift", 0.0),
    slider("aBlur", "A Blur", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("bLights", "B Lights %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("bDarks", "B Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("bSat", "B Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("bHue", "B Hue Shift", 0.0),
    slider("bBlur", "B Blur", 0.0, 0.0, 2000.0, 0.0, 100.0, 1),
    slider("resLights", "Result Lights %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("resDarks", "Result Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("resSat", "Result Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("resHue", "Result Hue Shift", 0.0),
    popup("rackShape", "Rack Blur Shape", &["Soft", "Circle", "3 Sides", "4 Sides", "5 Sides", "6 Sides", "7 Sides"], 0),
    // Added in 1.24. Convolve:
    slider("kernelWide", "Kernel Width %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("kernelTall", "Kernel Height %", 100.0, 10.0, 1000.0, 25.0, 400.0, 0),
    slider("convBright", "Convolve Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.layermix",
    name: "M_LayerMix",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Combines the layer with a Second Layer: blend modes, math, light wrap, lens blur, matte, rack focus, convolve. Native helper only.",
    params: PARAMS,
};

const NO_LAYER: &str = "pick a Second Layer (M_LayerMix combines this layer with another one)";

fn straight(p: Px) -> [f32; 3] {
    if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn clip_color(c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let mut c = c;
    if n < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - n).max(1e-6));
    }
    if x > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (x - l).max(1e-6));
    }
    c
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color(c.map(|v| v + d))
}

fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if mx - mn <= 1e-6 {
        return [0.0; 3];
    }
    c.map(|v| (v - mn) / (mx - mn) * s)
}

/// The blend of straight source colour `s` over backdrop `b` (W3C compositing, `B(Cb, Cs)`).
pub fn blend_fn(mode: usize, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let sep = |f: &dyn Fn(f32, f32) -> f32| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])];
    let hard = |b: f32, s: f32| if s <= 0.5 { b * 2.0 * s } else { b + (2.0 * s - 1.0) - b * (2.0 * s - 1.0) };
    match mode {
        1 => sep(&|b, s| b + s),
        2 => sep(&|b, s| b * s),
        3 => sep(&|b, s| b + s - b * s),
        4 => sep(&|b, s| hard(s, b)),
        5 => sep(&|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.max(0.0).sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        6 => sep(&|b, s| hard(b, s)),
        7 => sep(&|b, s| (b - s).abs()),
        8 => sep(&|b, s| b + s - 2.0 * b * s),
        9 => sep(&|b, s| b.max(s)),
        10 => sep(&|b, s| b.min(s)),
        11 => sep(&|b, s| if b <= 0.0 { 0.0 } else if s >= 1.0 { 1.0 } else { (b / (1.0 - s)).min(1.0) }),
        12 => sep(&|b, s| if b >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - b) / s).min(1.0) }),
        13 => set_lum(set_sat(s, sat(b)), lum(b)),
        14 => set_lum(set_sat(b, sat(s)), lum(b)),
        15 => set_lum(s, lum(b)),
        16 => set_lum(b, lum(s)),
        18 => sep(&|b, s| (b - s).max(0.0)),
        19 => sep(&|b, s| (b + s - 1.0).max(0.0)),
        20 => sep(&|b, s| (b + 2.0 * s - 1.0).clamp(0.0, 1.0)),
        21 => sep(&|b, s| {
            if s <= 0.5 {
                if b >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - b) / (2.0 * s)).min(1.0) }
            } else if b <= 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (2.0 - 2.0 * s)).min(1.0)
            }
        }),
        22 => sep(&|b, s| if s <= 0.5 { b.min(2.0 * s) } else { b.max(2.0 * s - 1.0) }),
        _ => s,
    }
}

/// `src` (premultiplied) over `dst` with blend mode `mode`.
pub fn over(src: Px, dst: Px, mode: usize) -> Px {
    let (sa, da) = (src[3], dst[3]);
    let m = blend_fn(mode, straight(dst), straight(src));
    let mut o = [0.0f32; 4];
    for c in 0..3 {
        o[c] = src[c] * (1.0 - da) + dst[c] * (1.0 - sa) + sa * da * m[c];
    }
    o[3] = sa + da - sa * da;
    o
}

/// Math operation `op` on straight channel values.
pub fn math(op: usize, a: f32, b: f32) -> f32 {
    match op {
        1 => a - b,
        2 => a * b,
        3 => (a / b.max(1e-3)).min(1000.0),
        4 => a.min(b),
        5 => a.max(b),
        6 => (a + b) / 2.0,
        7 => (a - b).abs(),
        8 => a + b - a * b,
        9 => (a + b).fraction(),
        10 => 1.0 - (1.0 - (a + b).rem_euclid(2.0)).abs(),
        11 => {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            f32::from(q(a) ^ q(b)) / 255.0
        }
        12 => {
            if a <= 0.5 { 2.0 * a * b } else { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) }
        }
        13 | 14 => {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            f32::from(if op == 13 { q(a) & q(b) } else { q(a) | q(b) }) / 255.0
        }
        // `a` in steps of `b`.
        15 => {
            if b > 1e-3 { (a / b).round() * b } else { a }
        }
        _ => a + b,
    }
}

fn blurred(px: &[Px], w: usize, h: usize, sigma: f64) -> Image {
    let mut img = Image::from_pixels(w, h, px);
    if sigma > 0.05 {
        blur::gaussian(&mut img, sigma, sigma);
    }
    img
}

/// The dissolve pattern: which pixels of a half-transparent layer show.
const DISSOLVE_SEED: u32 = 0x1d55_01ae;

/// `pixels` blurred by `<id>Blur` and graded by `<id>Lights`, `Darks`, `Sat` and `Hue`; `None`
/// when those are all neutral.
fn graded(pixels: &[Px], w: usize, h: usize, p: &Params, id: [&str; 5], scale: f64) -> Option<Vec<Px>> {
    let num = |id: &str, fb: f64| {
        let v = if id.is_empty() { fb } else { p.f(id) };
        if v.is_finite() { v } else { fb }
    };
    let gain = (num(id[0], 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let lift = (num(id[1], 0.0).clamp(-800.0, 200.0) / 100.0) as f32;
    let sat = (num(id[2], 100.0).clamp(0.0, 800.0) / 100.0) as f32;
    let hue = num(id[3], 0.0) % 360.0;
    let sigma = num(id[4], 0.0).clamp(0.0, 2000.0) * scale / 2.0;
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(hue, sat));
    if gain == 1.0 && lift == 0.0 && turned.is_none() && sigma <= 0.05 {
        return None;
    }
    let mut out = blurred(pixels, w, h, sigma).data;
    par::each(&mut out, |_, px| {
        let a = px[3];
        let mut c = [px[0], px[1], px[2]];
        if let Some(m) = &turned {
            c = m.map(|r| (r[0] * c[0] + r[1] * c[1] + r[2] * c[2]).max(0.0));
        }
        for i in 0..3 {
            px[i] = (c[i] * gain + lift * (a - c[i]).max(0.0)).max(0.0);
        }
    });
    Some(out)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let mix = (p.f("mix").clamp(0.0, 100.0) / 100.0) as f32;
    if !(mix > 0.0) {
        return Ok(());
    }
    if p.layer("other").is_none() {
        return Err(Error::Message(NO_LAYER));
    }
    let Some(other) = host.layer_at("other", time).filter(|o| o.len() == w * h) else {
        // The layer has nothing at this time (outside its in and out points).
        return Ok(());
    };
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let px_of = |id: &str, fb: f64| fin(p.f(id), fb) * s;
    let pct = |id: &str, fb: f64| (fin(p.f(id), fb) / 100.0) as f32;
    let orig: &[Px] = frame.pixels;
    let (a, b): (&[Px], &[Px]) = if p.b("swap") { (&other, orig) } else { (orig, &other) };
    let ga = graded(a, w, h, p, ["aLights", "aDarks", "aSat", "aHue", "aBlur"], s);
    let gb = graded(b, w, h, p, ["bLights", "bDarks", "bSat", "bHue", "bBlur"], s);
    let a = ga.as_deref().unwrap_or(a);
    let b = gb.as_deref().unwrap_or(b);
    let mode = p.e("mode").min(MODES.len() - 1);
    let out: Vec<Px> = match mode {
        0 => {
            let (bm, op) = (p.e("blend").min(BLENDS.len() - 1), pct("fgOpacity", 100.0).clamp(0.0, 1.0));
            if bm == 17 {
                // Dissolve: each pixel shows A entirely or not at all, A's alpha the chance.
                par::map(a.len(), |i| {
                    let q = a[i];
                    let white = majestic_core::noise::white((i % w) as u32, (i / w) as u32, DISSOLVE_SEED);
                    let shows = q[3] > 0.0 && white < q[3] * op;
                    if shows { over(q.map(|v| v / q[3]), b[i], 0) } else { b[i] }
                })
            } else {
                par::map(a.len(), |i| over(a[i].map(|v| v * op), b[i], bm))
            }
        }
        1 => {
            let op = p.e("op").min(OPS.len() - 1);
            par::map(a.len(), |i| {
                let (x, y) = (&a[i], &b[i]);
                let (sx, sy) = (straight(*x), straight(*y));
                let al = x[3].max(y[3]);
                let c = [0, 1, 2].map(|c| math(op, sx[c], sy[c]).max(0.0) * al);
                [c[0], c[1], c[2], al]
            })
        }
        2 => {
            let sigma = px_of("wrapWidth", 30.0).max(0.0) / 2.0;
            let (amt, back) = (pct("wrapAmount", 80.0).max(0.0), pct("flashBack", 0.0).max(0.0));
            let bl = blurred(b, w, h, sigma);
            let al = blurred(a, w, h, sigma);
            let only = p.e("wrapOut") == 1;
            par::map(a.len(), |i| {
                let (fa, fb, lb, la) = (&a[i], &b[i], &bl.data[i], &al.data[i]);
                // B's light over A's edge: where A is solid but its blurred coverage dips.
                let k = (1.0 - la[3]).clamp(0.0, 1.0) * fa[3] * amt;
                let mut fg = *fa;
                for c in 0..3 {
                    fg[c] += lb[c] * k * (1.0 - fg[c] / fa[3].max(1e-6)).clamp(0.0, 1.0);
                }
                if only {
                    return fg;
                }
                // A's light onto B around A.
                let mut bg = *fb;
                let kb = (1.0 - fa[3]) * back;
                for c in 0..3 {
                    bg[c] += la[c] * kb;
                }
                over(fg, bg, 0)
            })
        }
        3 => {
            let smooth = px_of("lensSmooth", 8.0).max(0.5);
            let lens = blurred(&par::map(b.len(), |i| { let l = luma(straight(b[i])) * b[i][3]; [l, l, l, 1.0] }), w, h, smooth);
            let (len_max, warp) = (px_of("lensBlur", 30.0).max(0.0) as f32, px_of("lensWarp", 0.0) as f32);
            let (sn, cs) = fin(p.f("lensAngle"), 0.0).to_radians().sin_cos();
            let (sn, cs) = (sn as f32, cs as f32);
            let gain = (smooth * 2.5) as f32;
            let chroma = (fin(p.f("lensChroma"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
            let src = Padded::of(w, h, a, Edge::Repeat);
            let mut out = vec![[0.0f32; 4]; w * h];
            par::rows(&mut out, w, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = (i % w, y0 + i / w);
                    let l = |dx: isize, dy: isize| lens.get(x as isize + dx, y as isize + dy)[0];
                    let mut gx = (l(1, 0) - l(-1, 0)) * 0.5 * gain;
                    let mut gy = (l(0, 1) - l(0, -1)) * 0.5 * gain;
                    if x == 0 || x + 1 == w {
                        gx = 0.0;
                    }
                    if y == 0 || y + 1 == h {
                        gy = 0.0;
                    }
                    let (dx, dy) = (gx * cs - gy * sn, gx * sn + gy * cs);
                    let (fx, fy) = (x as f32 + 0.5 + dx * warp, y as f32 + 0.5 + dy * warp);
                    if chroma > 0.0 && len_max <= 0.0 {
                        // Warp only, per channel.
                        let at = |k: f32| src.at(x as f32 + 0.5 + dx * warp * k, y as f32 + 0.5 + dy * warp * k);
                        let (r, g, b) = (at(1.0 + chroma), at(1.0), at(1.0 - chroma));
                        *o = [r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0];
                        continue;
                    }
                    let len = (dx * dx + dy * dy).sqrt().min(2.0) * len_max;
                    let n = ((len / 2.0).ceil() as usize).clamp(1, 32);
                    let (ux, uy) = if len > 1e-3 { (dx / (dx * dx + dy * dy).sqrt(), dy / (dx * dx + dy * dy).sqrt()) } else { (0.0, 0.0) };
                    let mut acc = [0.0f32; 4];
                    for k in 0..n {
                        let t = if n == 1 { 0.0 } else { (k as f32 / (n - 1) as f32 - 0.5) * len };
                        let q = src.at(fx + ux * t, fy + uy * t);
                        for c in 0..4 {
                            acc[c] += q[c];
                        }
                    }
                    *o = acc.map(|v| v / n as f32);
                }
            });
            out
        }
        4 => {
            let from = p.e("matteFrom").min(3);
            let mut m = Image::new(w, h);
            par::each(&mut m.data, |i, o| {
                let q = b[i];
                let v = if from % 2 == 1 { luma(straight(q)).clamp(0.0, 1.0) * q[3] } else { q[3] };
                *o = [0.0, 0.0, 0.0, if from >= 2 { 1.0 - v } else { v }];
            });
            let r = Refine {
                grow: px_of("matteGrow", 0.0) as f32,
                softness: px_of("matteSoft", 0.0).max(0.0) as f32,
                noise: px_of("matteNoise", 0.0).clamp(0.0, 500.0) as f32,
                noise_size: px_of("matteNoiseSize", 40.0).max(2.0) as f32,
                noise_z: (fin(time, 0.0) * fin(p.f("matteNoiseSpeed"), 1.0)) as f32,
                ..Refine::default()
            };
            let (mm, _) = refine(&m, &r);
            par::map(a.len(), |i| a[i].map(|v| v * mm[i]))
        }
        5 => {
            let r = pct("rack", 0.0).clamp(0.0, 1.0) as f64;
            let sigma = px_of("rackBlur", 20.0).max(0.0) / 2.0;
            let shape = p.e("rackShape").min(6);
            let lens = |px: &[Px], k: f64| {
                if shape == 0 {
                    return blurred(px, w, h, sigma * k);
                }
                // A real aperture: a disc (or polygon) of radius Rack Blur.
                let radius = (sigma * 2.0 * k).min(1000.0) as f32;
                let blades = if shape < 2 { 0 } else { shape as u32 + 1 };
                let img = Image::from_pixels(w, h, px);
                if radius < 0.5 { img } else { bokeh::iris(&img, radius, blades, 0.0, 0.0, 1.0) }
            };
            let fa = lens(a, r);
            let fb = lens(b, 1.0 - r);
            par::map(a.len(), |i| over(fa.data[i], fb.data[i], 0))
        }
        _ => convolve(a, b, w, h, p, s)?,
    };
    let out = graded(&out, w, h, p, ["resLights", "resDarks", "resSat", "resHue", ""], s).unwrap_or(out);
    par::each(frame.pixels, |i, px| {
        let (o, q) = (out[i], *px);
        for c in 0..4 {
            let v = q[c] + (o[c] - q[c]) * mix;
            px[c] = if v.is_finite() { v } else { 0.0 };
        }
    });
    Ok(())
}

/// The largest kernel side convolved directly; bigger ones run on a smaller copy of A.
const MAX_TAPS: usize = 15;

/// A convolved with B's visible part as the kernel.
fn convolve(a: &[Px], b: &[Px], w: usize, h: usize, p: &Params, s: f64) -> Result<Vec<Px>, Error> {
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    // B's visible part.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (i, q) in b.iter().enumerate() {
        if q[3] > 0.01 && q[0].max(q[1]).max(q[2]) > 0.01 {
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Err(Error::Message("the Second Layer is empty: it is the kernel (a bright shape on black)"));
    }
    let size = (fin(p.f("kernelSize"), 40.0).clamp(1.0, 1000.0) * s).max(1.0);
    let [wide, tall] = ["kernelWide", "kernelTall"].map(|id| fin(p.f(id), 100.0).clamp(10.0, 1000.0) / 100.0);
    let largest = size * wide.max(tall).max(1.0);
    let mut level = 0u32;
    while largest / f64::from(1u32 << level) > MAX_TAPS as f64 && level < 6 {
        level += 1;
    }
    let k = ((size / f64::from(1u32 << level)).round() as usize).clamp(1, MAX_TAPS) | 1;
    // Fit B's box into k × k (its aspect kept), averaging each cell.
    let (bw, bh) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let fit = bw.max(bh) / k as f64;
    // The shape stretched to its own width and height.
    let side = |r: f64| if r == 1.0 { k } else { ((k as f64 * r).round() as usize).clamp(1, MAX_TAPS) | 1 };
    let (kw, kh) = (side(wide), side(tall));
    let ideal = |r: f64| if r == 1.0 { fit } else { fit * k as f64 / (k as f64 * r).max(1e-3) };
    let (fit_x, fit_y) = (ideal(wide), ideal(tall));
    let colour = p.b("colorKernel");
    let mut kernel = vec![[0.0f32; 3]; kw * kh];
    for (j, kv) in kernel.iter_mut().enumerate() {
        let (kx, ky) = ((j % kw) as f64, (j / kw) as f64);
        // Cell centre in B, centred on B's box.
        let cx = x0 as f64 + bw / 2.0 + (kx + 0.5 - kw as f64 / 2.0) * fit_x;
        let cy = y0 as f64 + bh / 2.0 + (ky + 0.5 - kh as f64 / 2.0) * fit_y;
        let mut acc = [0.0f32; 3];
        let n = (fit_x.max(fit_y).ceil() as usize).clamp(1, 8);
        for sy in 0..n {
            for sx in 0..n {
                let fx = cx + ((sx as f64 + 0.5) / n as f64 - 0.5) * fit_x;
                let fy = cy + ((sy as f64 + 0.5) / n as f64 - 0.5) * fit_y;
                if fx < 0.0 || fy < 0.0 || fx >= w as f64 || fy >= h as f64 {
                    continue;
                }
                let q = b[fy as usize * w + fx as usize];
                for c in 0..3 {
                    acc[c] += q[c];
                }
            }
        }
        *kv = if colour { acc } else { [luma(acc); 3] };
    }
    let mut sum = [0.0f32; 3];
    for kv in &kernel {
        for c in 0..3 {
            sum[c] += kv[c];
        }
    }
    let bright = (fin(p.f("convBright"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    for kv in &mut kernel {
        for c in 0..3 {
            kv[c] /= sum[c].max(1e-6);
        }
    }
    // A with its highlights boosted.
    let thr = (fin(p.f("hiThreshold"), 80.0).clamp(0.0, 100.0) / 100.0) as f32;
    let boost = (fin(p.f("boost"), 200.0).clamp(0.0, 5000.0) / 100.0) as f32;
    let mut lit = Image::from_pixels(w, h, a);
    par::each(&mut lit.data, |_, q| {
        let bri = Brightness::MaxChannel.of(straight(*q));
        let g = 1.0 + soft_threshold(bri, thr, 0.05) * boost;
        for c in 0..3 {
            q[c] *= g;
        }
    });
    let small = pyramid::down_levels(&lit, level);
    let (sw, sh) = (small.width, small.height);
    let (rx, ry) = ((kw / 2) as isize, (kh / 2) as isize);
    let mut conv = vec![[0.0f32; 4]; sw * sh];
    par::rows(&mut conv, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % sw) as isize, (y0 + i / sw) as isize);
            let mut acc = [0.0f32; 4];
            for ky in 0..kh as isize {
                for kx in 0..kw as isize {
                    // Gather: the kernel flipped, so a point stamps B's shape the right way up.
                    let q = small.get(x + rx - kx, y + ry - ky);
                    let kv = kernel[(ky as usize) * kw + kx as usize];
                    for c in 0..3 {
                        acc[c] += q[c] * kv[c];
                    }
                    acc[3] += q[3] * (kv[0] + kv[1] + kv[2]) / 3.0;
                }
            }
            if bright != 1.0 {
                for v in acc.iter_mut().take(3) {
                    *v *= bright;
                }
            }
            *o = acc;
        }
    });
    let conv = Image { width: sw, height: sh, data: conv };
    let f = f64::from(1u32 << level);
    let combine = p.e("convCombine").min(3);
    let mut out = par::to_vec(a);
    par::rows(&mut out, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f64 + 0.5, (y0 + i / w) as f64 + 0.5);
            let g = if level > 0 { bilinear_edge(&conv, x / f, y / f, Edge::Repeat) } else { conv.data[(y0 * w) + i] };
            *o = match combine {
                1 => {
                    let mut q = *o;
                    for c in 0..3 {
                        q[c] += g[c].clamp(0.0, 1.0) * (1.0 - q[c]).max(0.0);
                    }
                    q
                }
                2 => [o[0] + g[0], o[1] + g[1], o[2] + g[2], o[3].max(g[3].min(1.0))],
                3 => [(o[0] - g[0]).abs(), (o[1] - g[1]).abs(), (o[2] - g[2]).abs(), o[3].max(g[3].min(1.0))],
                _ => [g[0], g[1], g[2], g[3].clamp(0.0, 1.0)],
            };
        }
    });
    Ok(out)
}

#[cfg(test)]
mod tests;
