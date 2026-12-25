//! # M_DepthFX
//!
//! Effects driven by a depth map: a *Depth Layer* whose brightness is the distance (white near,
//! black far; *Near Is Black* flips it), read from EffectCraft at the same time
//! (`layer_input`), such as a depth pass from a 3D render or a depth-estimation tool. Native
//! helper only: a WebAssembly plug-in can't read other layers. Below, `z` is the distance,
//! 0 % near to 100 % far.
//!
//! * **Depth Blur**: blurred by how far `z` is outside the in-focus band (*Focus Distance* ±
//!   *Focus Range*), up to *Max Blur* px. The picture is blurred to six sizes (a cascade: each
//!   blurs the previous by the variance still missing) and each pixel blends the two sizes
//!   either side of its own.
//! * **Depth Defocus**: the same with the highlights (above *Highlight Threshold*) boosted by
//!   *Highlight Boost* in the blurred sizes, so out-of-focus lights bloom into bright discs.
//! * **Fog Linear**: *Fog Color* mixed in from nothing at *Fog Start* to *Fog Opacity* at *Fog
//!   End*. **Fog Exponential**: `1 − exp(−Density · (z − Fog Start))`, thick in the distance.
//! * **Depth Glow**: the bright parts within the focus band glow (*Glow Radius*, *Glow
//!   Strength*): glows that stay at one depth.
//! * **Depth Composite**: this layer and a *Second Layer* (with its own *Second Depth*)
//!   combined pixel by pixel: whichever is nearer is in front (*Depth Softness* blends
//!   where they are close).
//!
//! *Bokeh Shape* (Depth Blur and Defocus): Gaussian, or a real lens shape: **Disc**,
//! **Polygon** (*Blades*, *Bokeh Rotate*) or **Kernel Layer** (any picture: its visible part is
//! the shape, so each pixel is convolved with it at its own size: depth-scaled convolution).
//! Shaped blurs gather taps of the shape scaled to each blur size, on a smaller copy of the
//! picture for large sizes (at most 13 × 13 taps), then scaled back up.
//!
//! *Near Size* / *Far Size* scale the blur in front of and behind the focus, *Near Fog* / *Far
//! Fog* lay *Fog Color* over the out-of-focus parts of Depth Blur and Defocus, *Rel Height*
//! squeezes the lens shape and *Roundness* rounds its corners. *Glow Color* tints Depth Glow.
//! *Depth From* reads the map's brightness or its alpha.
//!
//! *Show Depth* shows the distance as grey (near white) to check the map.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Brightness, luma, soft_threshold};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, layer, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, blur, par, pyramid};

pub const MODES: &[&str] = &["Depth Blur", "Depth Defocus", "Fog Linear", "Fog Exponential", "Depth Glow", "Depth Composite"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Mode", MODES, 0),
    layer("depth", "Depth Layer"),
    checkbox("nearBlack", "Near Is Black", false),
    slider("focus", "Focus Distance %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("range", "Focus Range %", 10.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("maxBlur", "Max Blur", 30.0, 0.0, 1000.0, 0.0, 200.0, 1),
    slider("hiThreshold", "Highlight Threshold %", 75.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("boost", "Highlight Boost %", 300.0, 0.0, 5000.0, 0.0, 1000.0, 0),
    color("fogColor", "Fog Color", [0.72, 0.76, 0.82, 1.0]),
    slider("fogStart", "Fog Start %", 20.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("fogEnd", "Fog End %", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("density", "Density", 2.0, 0.0, 100.0, 0.0, 10.0, 2),
    slider("fogOpacity", "Fog Opacity %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("glowRadius", "Glow Radius", 40.0, 0.0, 2000.0, 0.0, 300.0, 1),
    slider("glowStrength", "Glow Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    layer("other", "Second Layer"),
    layer("otherDepth", "Second Depth"),
    slider("softness", "Depth Softness %", 1.0, 0.0, 50.0, 0.0, 10.0, 2),
    checkbox("showDepth", "Show Depth", false),
    // 1.19.0: lens shapes.
    popup("bokeh", "Bokeh Shape", &["Gaussian", "Disc", "Polygon", "Kernel Layer"], 0),
    slider("blades", "Blades", 6.0, 3.0, 16.0, 3.0, 12.0, 0),
    angle("bokehRotate", "Bokeh Rotate", 0.0),
    layer("kernel", "Kernel Layer"),
    slider("nearSize", "Near Size %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("farSize", "Far Size %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("nearFog", "Near Fog %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("farFog", "Far Fog %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("relHeight", "Rel Height %", 100.0, 10.0, 400.0, 25.0, 200.0, 0),
    slider("roundness", "Roundness %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    color("glowColor", "Glow Color", [1.0, 1.0, 1.0, 1.0]),
    popup("depthFrom", "Depth From", &["Brightness", "Alpha"], 0),
    // Added in 1.24.
    slider("glowNearWidth", "Glow Width Near %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glowFarWidth", "Glow Width Far %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("glowNearColor", "Glow Color Near", [1.0, 1.0, 1.0, 1.0]),
    color("glowFarColor", "Glow Color Far", [1.0, 1.0, 1.0, 1.0]),
    slider("catsEye", "Bokeh Cat's Eye %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lensNoise", "Bokeh Lens Noise %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.depthfx",
    name: "M_DepthFX",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Depth-map effects from a Depth Layer: depth blur, defocus, linear and exponential fog, depth glow, depth composite. Native helper only.",
    params: PARAMS,
};

const NO_DEPTH: &str = "pick a Depth Layer (a depth map: white near, black far)";

/// Distance 0 (near) … 1 (far) of each pixel of a depth map.
pub fn distances(depth: &[Px], near_black: bool) -> Vec<f32> {
    par::map(depth.len(), |i| {
        let q = depth[i];
        let v = if q[3] > 1e-6 { luma([q[0] / q[3], q[1] / q[3], q[2] / q[3]]).clamp(0.0, 1.0) * q[3] } else { 0.0 };
        if near_black { v } else { 1.0 - v }
    })
}

/// A bokeh shape: weights on a `KN × KN` grid over −1…1 each way.
pub struct Kernel(Vec<f32>);

/// The shape grid's side.
pub const KN: usize = 33;

impl Kernel {
    /// From a function of the unit-square point (−1…1) giving 0–1 (supersampled 3 × 3).
    pub fn from_fn(f: impl Fn(f32, f32) -> f32) -> Kernel {
        let mut g = vec![0.0f32; KN * KN];
        for (i, v) in g.iter_mut().enumerate() {
            let (x, y) = ((i % KN) as f32, (i / KN) as f32);
            let mut acc = 0.0;
            for sy in 0..3 {
                for sx in 0..3 {
                    let u = (x + (sx as f32 + 0.5) / 3.0) / KN as f32 * 2.0 - 1.0;
                    let w = (y + (sy as f32 + 0.5) / 3.0) / KN as f32 * 2.0 - 1.0;
                    acc += f(u, w);
                }
            }
            *v = acc / 9.0;
        }
        Kernel(g)
    }

    /// A round disc, or a polygon of `blades` sides turned by `turn` radians.
    pub fn shape(blades: Option<u32>, turn: f32) -> Kernel {
        Kernel::lens(blades, turn, 0.0, 1.0)
    }

    /// [`Kernel::shape`] with a polygon's sides bent towards the circle by `round` (0–1) and the
    /// whole shape `tall` times as high as wide (at most as large as the grid).
    pub fn lens(blades: Option<u32>, turn: f32, round: f32, tall: f32) -> Kernel {
        let (wide, high) = if tall > 1.0 { (1.0 / tall, 1.0) } else { (1.0, tall) };
        Kernel::from_fn(move |u, v| {
            let (u, v) = (u / wide, v / high);
            let r = (u * u + v * v).sqrt();
            let edge = match blades {
                Some(n) if n >= 3 => {
                    let seg = std::f32::consts::TAU / n as f32;
                    let t = (v.atan2(u) - turn).rem_euclid(seg) - seg / 2.0;
                    let flat = (seg / 2.0).cos() / t.cos();
                    flat + (1.0 - flat) * round
                }
                _ => 1.0,
            };
            if r <= edge { 1.0 } else { 0.0 }
        })
    }

    /// The shape pinched to an almond (`eye` 0–1) and mottled by `noise` (0–2), as a lens
    /// does towards its rim and with dirt in it.
    pub fn textured(mut self, eye: f32, noise: f32) -> Kernel {
        let grain = majestic_core::noise::Gradient::new(0x1e45);
        for (i, v) in self.0.iter_mut().enumerate() {
            let at = |k: usize| (k as f32 + 0.5) / KN as f32 * 2.0 - 1.0;
            let (x, y) = (at(i % KN), at(i / KN));
            if eye > 0.0 && (x.abs() + eye * 0.6).powi(2) + y * y > 1.0 {
                *v = 0.0;
            }
            if noise > 0.0 {
                *v *= (1.0 + noise * 2.0 * grain.fbm(x * 5.0, y * 5.0, 0.0, 2.0, 0.5)).max(0.0);
            }
        }
        self
    }

    /// The visible part of `img` (`w` wide), fitted into the grid (aspect kept), by luminance.
    pub fn from_image(img: &[Px], w: usize, h: usize) -> Option<Kernel> {
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for (i, q) in img.iter().enumerate() {
            if q[3] > 0.01 && q[0].max(q[1]).max(q[2]) > 0.01 {
                let (x, y) = (i % w, i / w);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
        let half = ((x1 - x0).max(y1 - y0) as f32 / 2.0).max(0.5);
        Some(Kernel::from_fn(|u, v| {
            let (x, y) = (cx + u * half, cy + v * half);
            if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
                return 0.0;
            }
            let q = img[y as usize * w + x as usize];
            luma([q[0], q[1], q[2]]).max(0.0)
        }))
    }

    /// The shape's weight at unit point (`u`, `v`) (−1…1), nearest grid cell.
    pub fn at(&self, u: f32, v: f32) -> f32 {
        let i = (((u + 1.0) / 2.0 * KN as f32) as isize).clamp(0, KN as isize - 1) as usize;
        let j = (((v + 1.0) / 2.0 * KN as f32) as isize).clamp(0, KN as isize - 1) as usize;
        self.0.get(j * KN + i).copied().unwrap_or(0.0)
    }
}

/// The largest tap radius gathered; bigger blurs run on a smaller copy.
const MAX_TAP_RADIUS: f32 = 6.0;

/// `img` blurred by `kernel` scaled to radius `r` px (edges repeat).
pub fn shaped(img: &Image, r: f32, kernel: &Kernel) -> Image {
    let (conv, level) = shaped_small(img, r, kernel);
    if level == 0 {
        return conv;
    }
    let (conv, f) = (Padded::new(&conv, Edge::Repeat), (1u32 << level) as f32);
    let (w, h) = (img.width, img.height);
    let mut out = Image::new(w, h);
    par::rows(&mut out.data, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            *o = conv.at(((i % w) as f32 + 0.5) / f, ((y0 + i / w) as f32 + 0.5) / f);
        }
    });
    out
}

/// [`shaped`] before it is enlarged again: the blurred copy at half size `level` times.
fn shaped_small(img: &Image, r: f32, kernel: &Kernel) -> (Image, u32) {
    let mut level = 0u32;
    while r / (1u32 << level) as f32 > MAX_TAP_RADIUS && level < 8 {
        level += 1;
    }
    let rr = r / (1u32 << level) as f32;
    let n = rr.ceil() as isize;
    let mut taps = vec![];
    let mut sum = 0.0f32;
    for dy in -n..=n {
        for dx in -n..=n {
            let k = kernel.at(dx as f32 / rr.max(0.5), dy as f32 / rr.max(0.5));
            if k > 1e-4 {
                taps.push((dx, dy, k));
                sum += k;
            }
        }
    }
    if taps.is_empty() || sum <= 0.0 {
        return (img.clone(), 0);
    }
    let small = pyramid::down_levels(img, level);
    let (sw, sh) = (small.width, small.height);
    // With a margin of `n` repeated edge pixels the taps need no clamping.
    let n = n.max(0) as usize;
    let big = extended_edges(&small, n);
    let bw = sw + 2 * n;
    let taps: Vec<(usize, f32)> = taps.iter().map(|&(dx, dy, k)| (((dy + n as isize) * bw as isize + dx + n as isize) as usize, k / sum)).collect();
    let mut conv = vec![[0.0f32; 4]; sw * sh];
    par::rows(&mut conv, sw, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let at = (y0 + i / sw) * bw + i % sw;
            let mut acc = [0.0f32; 4];
            for &(d, k) in &taps {
                let q = big[at + d];
                for c in 0..4 {
                    acc[c] += q[c] * k;
                }
            }
            *o = acc;
        }
    });
    (Image { width: sw, height: sh, data: conv }, level)
}

/// `img` with `n` more pixels on each side, its edge pixels repeated.
fn extended_edges(img: &Image, n: usize) -> Vec<Px> {
    let (w, h) = (img.width, img.height);
    let (bw, bh) = (w + 2 * n, h + 2 * n);
    (0..bw * bh).map(|i| img.data[(i / bw).saturating_sub(n).min(h - 1) * w + (i % bw).saturating_sub(n).min(w - 1)]).collect()
}

/// The number of blur sizes in the stack.
pub const LEVELS: usize = 6;

/// `src` blurred by `amount[i]` (0 sharp … 1 = σ_max) at each pixel, from a stack of
/// [`LEVELS`] blur sizes; `boosted` (if any) is blurred instead of `src` for the blurred sizes.
pub fn depth_blur(src: &[Px], boosted: Option<&[Px]>, w: usize, h: usize, amount: &[f32], sigma_max: f64) -> Vec<Px> {
    depth_blur_shaped(src, boosted, w, h, amount, sigma_max, None)
}

/// [`depth_blur`] with a lens shape (`kernel`, radius = 2σ) instead of Gaussians.
pub fn depth_blur_shaped(
    src: &[Px],
    boosted: Option<&[Px]>,
    w: usize,
    h: usize,
    amount: &[f32],
    sigma_max: f64,
    kernel: Option<&Kernel>,
) -> Vec<Px> {
    let last = LEVELS - 1;
    // A pixel lies between two sizes: the smaller one, and its share of the larger.
    let place = |a: f32| {
        let at = majestic_core::fast::clamp(a, 0.0, 1.0) * last as f32;
        let k = (at as usize).min(last - 1);
        (k, at - k as f32)
    };
    // Bit k: some pixel takes from blur size k. Sizes nobody uses aren't blurred.
    let part = amount.len().div_ceil(par::threads()).max(1);
    let used = par::jobs(amount.len().div_ceil(part), |j| {
        amount[j * part..].iter().take(part).fold(0u32, |m, &a| {
            let (k, t) = place(a);
            m | (u32::from(t < 1.0) << k) | (u32::from(t > 0.0) << (k + 1))
        })
    })
    .into_iter()
    .fold(0, |a, b| a | b);
    if used <= 1 {
        return par::to_vec(src);
    }
    let base = Image::from_pixels(w, h, boosted.unwrap_or(src));
    // The blur sizes and how many times smaller than the frame each is kept.
    let mut stack: Vec<Option<(Padded, f32)>> = (0..LEVELS).map(|_| None).collect();
    // The Gaussian so far, its pyramid level and its variance in that level's pixels.
    let (mut img, mut level, mut have): (Option<Image>, u32, f64) = (None, 0, 0.0);
    // Gaussians build on each other, so every size up to the last used one is made.
    for k in 1..=used.ilog2() as usize {
        let sigma = sigma_max * k as f64 / last as f64;
        if let Some(kern) = kernel {
            // Each size from the picture itself (shapes don't compose like Gaussians).
            if used & (1 << k) != 0 {
                let (conv, level) = shaped_small(&base, (sigma * 2.0) as f32, kern);
                stack[k] = Some((Padded::new(&conv, Edge::Repeat), (1u32 << level) as f32));
            }
            continue;
        }
        // A blur this wide has nothing left that a smaller copy can't hold (while its border
        // pixels, cut off by the frame, stay a small part of it).
        while sigma / f64::from(2u32 << level) >= 2.5 && w.min(h) >> (level + 1) >= 32 {
            level += 1;
            img = Some(pyramid::down_to(img.as_ref().unwrap_or(&base), level));
            have = (have + if level == 1 { 0.25 } else { 0.75 }) / 4.0;
        }
        // Reading a smaller copy between its pixels blurs by another 1/6.
        let need = (sigma / f64::from(1u32 << level)).powi(2) - have - if level > 0 { 1.0 / 6.0 } else { 0.0 };
        // Edges repeat: footage that fills the frame doesn't darken at its border.
        if need > 0.0025 {
            img = Some(blur::gaussian_edges(img.as_ref().unwrap_or(&base), need.sqrt(), need.sqrt(), Edge::Repeat));
            have += need;
        }
        if used & (1 << k) != 0 {
            stack[k] = Some((Padded::new(img.as_ref().unwrap_or(&base), Edge::Repeat), (1u32 << level) as f32));
        }
    }
    par::map(w * h, |i| {
        let (k, t) = place(amount[i]);
        let read = |k: usize| match stack.get(k) {
            Some(Some((conv, f))) => conv.at(((i % w) as f32 + 0.5) / f, ((i / w) as f32 + 0.5) / f),
            _ => src[i],
        };
        if t <= 0.0 {
            return read(k);
        }
        let (a, b) = (if t < 1.0 { read(k) } else { [0.0; 4] }, read(k + 1));
        [0, 1, 2, 3].map(|c| a[c] * (1.0 - t) + b[c] * t)
    })
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    if p.layer("depth").is_none() {
        return Err(Error::Message(NO_DEPTH));
    }
    let Some(depth) = host.layer_at("depth", time).filter(|d| d.len() == w * h) else {
        return Ok(());
    };
    let near_black = p.b("nearBlack");
    let z = if p.e("depthFrom") == 1 {
        par::map(depth.len(), |i| {
            let a = depth[i][3].clamp(0.0, 1.0);
            if near_black { a } else { 1.0 - a }
        })
    } else {
        distances(&depth, near_black)
    };
    if p.b("showDepth") {
        par::each(frame.pixels, |i, px| {
            let v = 1.0 - z[i];
            *px = [v, v, v, 1.0];
        });
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pct = |id: &str, fb: f64| (fin(p.f(id), fb).clamp(0.0, 100.0) / 100.0) as f32;
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let (focus, range) = (pct("focus", 0.0), pct("range", 10.0));
    // How far outside the focus band, 0..1.
    let band = |d: f32| ((d - focus).abs() - range).max(0.0) / (1.0 - range).max(0.05);
    let mode = p.e("mode").min(MODES.len() - 1);
    match mode {
        0 | 1 => {
            let sigma = fin(p.f("maxBlur"), 30.0).clamp(0.0, 1000.0) * s / 2.0;
            if sigma <= 0.05 {
                return Ok(());
            }
            let big = |id: &str| (fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
            let (near, far) = (big("nearSize"), big("farSize"));
            // The stack reaches the larger of the two; each side takes its share of it.
            let most = near.max(far);
            if most <= 0.0 {
                return Ok(());
            }
            let sigma = sigma * f64::from(most);
            let amount: Vec<f32> = par::map(z.len(), |i| band(z[i]).min(1.0) * if z[i] < focus { near } else { far } / most);
            let boosted = (mode == 1).then(|| {
                let thr = pct("hiThreshold", 75.0);
                let boost = (fin(p.f("boost"), 300.0).clamp(0.0, 5000.0) / 100.0) as f32;
                let src: &[Px] = frame.pixels;
                par::map(src.len(), |i| {
                    let q = src[i];
                    let a = q[3];
                    let b = if a > 1e-6 { Brightness::MaxChannel.of([q[0] / a, q[1] / a, q[2] / a]) } else { 0.0 };
                    let g = 1.0 + soft_threshold(b, thr, 0.05) * boost;
                    [q[0] * g, q[1] * g, q[2] * g, q[3]]
                })
            });
            let tall = (fin(p.f("relHeight"), 100.0).clamp(10.0, 400.0) / 100.0) as f32;
            let kernel = match p.e("bokeh") {
                1 => Some(Kernel::lens(None, 0.0, 0.0, tall)),
                2 => Some(Kernel::lens(Some(fin(p.f("blades"), 6.0).clamp(3.0, 16.0) as u32), fin(p.f("bokehRotate"), 0.0).to_radians() as f32, pct("roundness", 0.0), tall)),
                3 => {
                    if p.layer("kernel").is_none() {
                        return Err(Error::Message("pick a Kernel Layer (Bokeh Shape: Kernel Layer)"));
                    }
                    let k = host.layer_at("kernel", time).filter(|k| k.len() == w * h);
                    match k.as_deref().and_then(|k| Kernel::from_image(k, w, h)) {
                        Some(k) => Some(k),
                        None => return Err(Error::Message("the Kernel Layer is empty here: it is the bokeh shape (a bright shape on black)")),
                    }
                }
                _ => None,
            };
            let eye = pct("catsEye", 0.0);
            let noise = (fin(p.f("lensNoise"), 0.0).clamp(0.0, 200.0) / 100.0) as f32;
            let kernel = if eye > 0.0 || noise > 0.0 { kernel.map(|k| k.textured(eye, noise)) } else { kernel };
            let out = depth_blur_shaped(frame.pixels, boosted.as_deref(), w, h, &amount, sigma, kernel.as_ref());
            par::copy(frame.pixels, &out);
            // Haze over what is out of focus, by side.
            let (near_fog, far_fog) = (pct("nearFog", 0.0), pct("farFog", 0.0));
            if near_fog > 0.0 || far_fog > 0.0 {
                let c = p.color("fogColor");
                par::each(frame.pixels, |i, px| {
                    let f = band(z[i]).min(1.0) * if z[i] < focus { near_fog } else { far_fog } * c[3];
                    for ch in 0..3 {
                        px[ch] += (c[ch] * px[3] - px[ch]) * f;
                    }
                });
            }
        }
        2 | 3 => {
            let c = p.color("fogColor");
            let op = pct("fogOpacity", 100.0) * c[3];
            let (start, end) = (pct("fogStart", 20.0), pct("fogEnd", 100.0));
            let density = fin(p.f("density"), 2.0).clamp(0.0, 100.0) as f32;
            par::each(frame.pixels, |i, px| {
                let d = z[i];
                let f = if mode == 2 {
                    ((d - start) / (end - start).max(1e-4)).clamp(0.0, 1.0)
                } else {
                    1.0 - (-density * (d - start).max(0.0)).exp()
                } * op;
                // Fog fills the pixel, also where the layer is transparent.
                for ch in 0..3 {
                    px[ch] += (c[ch] - px[ch]) * f;
                }
                px[3] += (1.0 - px[3]) * f;
            });
        }
        4 => {
            let thr = pct("hiThreshold", 75.0);
            let k = (fin(p.f("glowStrength"), 100.0).clamp(0.0, 2000.0) / 100.0) as f32;
            let sigma = fin(p.f("glowRadius"), 40.0).clamp(0.0, 2000.0) * s / 2.0;
            let tint = p.color("glowColor").map(|v| v.clamp(0.0, 100.0));
            let width = |id: &str| (fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
            let (near_w, far_w) = (width("glowNearWidth"), width("glowFarWidth"));
            let colour = |id: &str| p.color(id).map(|v| if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 });
            let (near_c, far_c) = (colour("glowNearColor"), colour("glowFarColor"));
            let src = par::to_vec(frame.pixels);
            // The light of one side (`far`: 1 for the distant light, 0 for the near, `None` for all).
            let layer = |far: Option<bool>, sigma: f64| {
                let side = match far {
                    None => [1.0; 4],
                    Some(true) => far_c,
                    Some(false) => near_c,
                };
                let mut light = Image::new(w, h);
                par::each(&mut light.data, |i, o| {
                    let q = src[i];
                    let a = q[3];
                    if a <= 1e-6 {
                        return;
                    }
                    let inside = (1.0 - band(z[i]) * 10.0).clamp(0.0, 1.0);
                    let b = Brightness::MaxChannel.of([q[0] / a, q[1] / a, q[2] / a]);
                    let share = match far {
                        None => 1.0,
                        Some(true) => z[i],
                        Some(false) => 1.0 - z[i],
                    };
                    let g = soft_threshold(b, thr, 0.05) * inside * k * share;
                    *o = [q[0] * g * tint[0] * side[0], q[1] * g * tint[1] * side[1], q[2] * g * tint[2] * side[2], 0.0];
                });
                if sigma > 0.05 {
                    blur::gaussian(&mut light, sigma, sigma);
                }
                light
            };
            // One layer unless near and far are told apart.
            let light = if near_w == 1.0 && far_w == 1.0 && near_c == [1.0; 4] && far_c == [1.0; 4] {
                layer(None, sigma)
            } else {
                let mut near = layer(Some(false), (sigma * f64::from(near_w)).min(1000.0));
                let far = layer(Some(true), (sigma * f64::from(far_w)).min(1000.0));
                par::each(&mut near.data, |i, o| {
                    for ch in 0..3 {
                        o[ch] += far.data[i][ch];
                    }
                });
                near
            };
            par::each(frame.pixels, |i, px| {
                let g = light.data[i];
                for ch in 0..3 {
                    px[ch] += g[ch].clamp(0.0, 1.0) * (1.0 - px[ch]).max(0.0);
                }
                px[3] = px[3].max(g[0].max(g[1]).max(g[2]).clamp(0.0, 1.0));
            });
        }
        _ => {
            if p.layer("other").is_none() || p.layer("otherDepth").is_none() {
                return Err(Error::Message("pick a Second Layer and its Second Depth (Depth Composite)"));
            }
            let other = host.layer_at("other", time).filter(|o| o.len() == w * h);
            let other_z = host.layer_at("otherDepth", time).filter(|o| o.len() == w * h).map(|d| distances(&d, near_black));
            let (Some(other), Some(oz)) = (other, other_z) else { return Ok(()) };
            let soft = pct("softness", 1.0).max(1e-4);
            par::each(frame.pixels, |i, px| {
                let (q, za, zb) = (&other[i], z[i], oz[i]);
                // 1 = this layer in front.
                let t = (0.5 + (zb - za) / (2.0 * soft)).clamp(0.0, 1.0);
                let a_over_b = over(*px, *q);
                let b_over_a = over(*q, *px);
                for c in 0..4 {
                    px[c] = b_over_a[c] + (a_over_b[c] - b_over_a[c]) * t;
                }
            });
        }
    }
    Ok(())
}

fn over(a: Px, b: Px) -> Px {
    let k = 1.0 - a[3];
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k, a[3] + b[3] * k]
}

#[cfg(test)]
mod tests;
