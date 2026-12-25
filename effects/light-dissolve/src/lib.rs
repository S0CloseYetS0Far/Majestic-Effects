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
    slider("dissolveSpeed", "Dissolve Speed", 1.0, 1.0, 100.0, 1.0, 20.0, 1),
    slider("threshold", "Light Threshold %", 30.0, 0.0, 400.0, 0.0, 100.0, 0),
    color("thresholdAdd", "Threshold Add Color", [0.0, 0.0, 0.0, 1.0]),
    slider("fromAlpha", "Light From Alpha %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lightSat", "Light Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("lightHue", "Light Hue Shift", 0.0),
    slider("lightGamma", "Light Gamma", 1.0, 0.1, 10.0, 0.2, 4.0, 2),
    // Percent of the frame width.
    slider("soften", "Soften Light %", 0.0, 0.0, 50.0, 0.0, 10.0, 2),
    popup("combine", "Combine", &["Add", "Screen"], 0),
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
    slider("bolts", "Max Bolts", 4.0, 1.0, 64.0, 1.0, 32.0, 0),
    slider("branching", "Bolt Branching %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    color("boltColor", "Bolt Color", [1.0, 1.0, 1.0, 1.0]),
    color("boltGlow", "Bolt Glow Color", [0.5, 0.65, 1.0, 1.0]),
    slider("flashes", "Max Flashes", 3.0, 0.0, 64.0, 0.0, 30.0, 0),
    slider("hold", "Hold Frames", 1.0, 1.0, 100.0, 1.0, 12.0, 0),
    slider("flashHeight", "Flash Height %", 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
    slider("flashVary", "Vary Brightness %", 100.0, 0.0, 200.0, 0.0, 100.0, 0),
    popup("leakSizing", "Leak Size Change", &["Steady", "Grow and Shrink", "Grow", "Shrink"], 0),
    color("burnColor", "Burn Color", [1.0, 0.4375, 0.09375, 1.0]),
    slider("burnWidth", "Burn Edge Width %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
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
                    let g = ((at(x + 1, y) - at(x - 1, y)).powi(2) + (at(x, y + 1) - at(x, y - 1)).powi(2)).sqrt() * 2.0;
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
            let mut g = if wide == [1.0; 5] {
                let lv = levels(&sig, w, h);
                glow(base, 0, &sig, &layer_weights(4, 0.9), &lv)
            } else {
                let weights: Vec<f64> = layer_weights(4, 0.9);
                Plan::new(&sig, &weights, [wide[0], wide[1], wide[2]], [wide[3], wide[4]], w, h).glow(base, 0)
            };
            par::each(&mut g.data, |_, q| {
                for j in 0..3 {
                    q[j] *= tint[j] * 1.5;
                }
            });
            g
        }
        1..=3 => {
            let small = quarter();
            let (sw, sh) = (small.width, small.height);
            let spikes = match p.f("spikes") as usize {
                0 if style == 1 => 4,
                0 => 6,
                n => n,
            };
            let rot = (p.f("spikeRotation") / 360.0).rem_euclid(1.0) as f32;
            let len = size / 4.0;
            let n = len.ceil().clamp(4.0, 16.0) as usize;
            let src = Padded::new(&small, Edge::Transparent);
            let mut out = Image::new(sw, sh);
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 3];
                for sp in 0..spikes {
                    let t = 0.125 + rot + sp as f32 / spikes as f32;
                    let d = [sin_turns(t), sin_turns(t + 0.25)];
                    for j in 1..=n {
                        let f = j as f32 / n as f32;
                        let wgt = (1.0 - f).powi(2) * 3.0 / n as f32;
                        let q = src.at(x - d[0] * len * f, y - d[1] * len * f);
                        let col = if style == 3 { spectrum(f) } else { [tint[0], tint[1], tint[2]] };
                        for c in 0..3 {
                            acc[c] += q[c] * wgt * col[c];
                        }
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            });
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
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % sw) as f32 + 0.5, (i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 4];
                for j in 0..n {
                    // Gather towards the centre: light streams outwards from it.
                    let far = reach * j as f32 / n as f32;
                    let pull = |len: f32| {
                        let f = 1.0 - (far * len).min(1.0);
                        src.at(qx + (x - qx) * f, qy + (y - qy) * f)
                    };
                    if even {
                        let q = pull(lengths[0]);
                        for c in 0..3 {
                            acc[c] += q[c] / n as f32 * 2.0;
                        }
                    } else {
                        for c in 0..3 {
                            acc[c] += pull(lengths[c])[c] / n as f32 * 2.0;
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
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let d0 = ((x - ccx).powi(2) + (y - ccy).powi(2)).sqrt() / size;
                let mut acc = [0.0f32; 3];
                let hot = (-d0 * d0 * 2.0).exp() * 2.0 + (-d0 * 0.6).exp() * 0.4;
                for c in 0..3 {
                    acc[c] += hot * tint[c];
                }
                for (r, (t, col)) in ring_pos.iter().zip(&ring_col).enumerate() {
                    let (rx, ry) = (ccx + (fx - ccx) * 2.0 * t, ccy + (fy - ccy) * 2.0 * t);
                    let rr = size * (0.15 + 0.1 * r as f32);
                    let d = ((x - rx).powi(2) + (y - ry).powi(2)).sqrt() / rr;
                    let ring = bump((d - 0.85) / 0.15) * 0.35 + if d < 1.0 { 0.08 } else { 0.0 };
                    for c in 0..3 {
                        acc[c] += ring * col[c];
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            });
            out
        }
        7 => {
            let g = Gradient::new(seed);
            let t = pr * 2.0;
            let blobs: Vec<([f32; 2], f32, [f32; 3])> = (0..4u32)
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
                    ([u * wf, v * hf], size * change * (1.2 + 0.6 * unit(hash2(i, 3, seed))), col)
                })
                .collect();
            let mut out = Image::new(w, h);
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut acc = [0.0f32; 3];
                for (bc, r, col) in &blobs {
                    let d2 = ((x - bc[0]).powi(2) + (y - bc[1]).powi(2)) / (r * r);
                    let f = (-d2).exp() * 1.4;
                    for c in 0..3 {
                        acc[c] += f * col[c];
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            });
            out
        }
        8 => {
            let n_flash = p.f("flashes") as u32;
            let vary = (p.f("flashVary") / 100.0) as f32;
            let squash = (100.0 / p.f("flashHeight")) as f32;
            let mut out = Image::new(w, h);
            let flashes: Vec<([f32; 2], f32)> = (0..n_flash)
                .filter_map(|i| {
                    let hh = hash2(fr, i, seed);
                    (unit(hh) < 0.35 + 0.5 * burst(pr)).then(|| ([unit(hash32(hh)) * wf, unit(hash32(hh ^ 5)) * hf], (1.0 + (unit(hash32(hh ^ 9)) - 0.5) * vary).max(0.0)))
                })
                .collect();
            par::each(&mut out.data, |i, o| {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let mut v = 0.0f32;
                for (fc, st) in &flashes {
                    let d2 = ((x - fc[0]).powi(2) + ((y - fc[1]) * squash).powi(2)) / (size * size);
                    v += st * ((-d2 * 3.0).exp() * 2.5 + (-d2 * 0.3).exp() * 0.5);
                }
                *o = [v * tint[0], v * tint[1], v * tint[2], 0.0];
            });
            out
        }
        9 => {
            // A few bolts across the frame, redrawn every frame.
            let mut core = vec![0.0f32; w * h];
            let bolts = 1 + (burst(pr) * (p.f("bolts") as f32 - 1.0)) as u32;
            let branches = (p.f("branching") / 100.0 * 6.0).round() as u32;
            for b in 0..bolts {
                let hh = hash2(fr, b, seed ^ 0x2a9);
                let a = [unit(hh) * wf, 0.0];
                let z = [unit(hash32(hh)) * wf, hf];
                let main = jag(a, z, 7, hh);
                stroke(&mut core, w, h, &main, 1.0);
                for i in 0..branches {
                    let hb = hash2(i, b, hh);
                    let from = main.get((unit(hb) * (main.len() - 1) as f32) as usize).copied().unwrap_or(a);
                    let to = [from[0] + (unit(hash32(hb)) - 0.5) * 0.6 * hf, from[1] + unit(hash32(hb ^ 7)) * 0.3 * hf];
                    stroke(&mut core, w, h, &jag(from, to, 5, hb), 0.6);
                }
            }
            let mut base2 = Image::new(w, h);
            par::each(&mut base2.data, |i, o| {
                let v = core[i];
                *o = [v, v, v, 0.0];
            });
            let sig = layer_sigmas(f64::from(size * 0.3), 3);
            let lv = levels(&sig, w, h);
            let mut g = glow(base2, 0, &sig, &layer_weights(3, 0.9), &lv);
            let (bolt, halo) = (p.color("boltColor"), p.color("boltGlow"));
            par::each(&mut g.data, |i, q| {
                for c in 0..3 {
                    q[c] = q[c] * 3.0 * halo[c] + core[i] * bolt[c];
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
                g = g.map(|v| v.max(0.0).powf(inv_gamma));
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
    let screen = p.e("combine") == 1;
    let cover = (p.f("affectAlpha") / 100.0) as f32;
    if !screen && cover == 1.0 {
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
            let v = if screen { under + l[c].clamp(0.0, 1.0) * (1.0 - under).max(0.0) } else { under + l[c] };
            px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        px[3] = (px[3] * op).max(a);
    });
    Ok(())
}

#[cfg(test)]
mod tests;
