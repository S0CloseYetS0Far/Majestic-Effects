//! # M_Glint
//!
//! Star glints and streaks from the bright points of the picture, like the spikes a camera's
//! aperture blades or a star filter put on highlights.
//!
//! 1. **Bright pass**: the light above *Threshold* (soft knee, `majestic_core::color::
//!    soft_threshold`, on the brightest channel, so coloured lights glint too).
//! 2. **Spikes**: every output point gathers the light lying behind it along each of the
//!    *Spikes* directions (*Angle* + k · 360° / Spikes), weighted `(1 − d / Length)^Falloff`:
//!    a light then throws a line that fades out at *Length*. Two spikes at 0° and 180° is a
//!    horizontal anamorphic **streak**. *Rainbow* colours each spike by distance (a spectrum
//!    from the centre out), otherwise *Tint* colours it.
//!    Where few pixels are lit (the usual case) the lights instead spread their light along the
//!    spikes (the same sums, worked from the lights' side), so the cost follows the number of
//!    lights rather than the frame size.
//! 3. The spikes are gathered on a smaller copy of the bright pass when they are long (each
//!    halving keeps at most about 48 samples per spike) and scaled back up. Each spike's weights
//!    add up to 2 (`SPIKE_GAIN`): a large bright area adds at most twice its light along a spike
//!    (no blow-out), and a small light's spike keeps the same total light at any copy size
//!    (the copy dims the light 4× per halving, the spike gets 2× wider, the weights 2× larger).
//!
//! 4. **Glare halo** (1.20.0): *Halo* % adds a rainbow ring around each light at *Halo Size* %
//!    of *Length*: the difference of two blurs of the bright pass (a band around each light),
//!    coloured along the spectrum from its inner to its outer edge, as halos on a lens.
//!
//! Laid over the picture with Screen or Add (or shown alone), times *Strength*.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::color::{Brightness, soft_threshold};
use majestic_core::fast::sin_turns;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const PARAMS: &[ParamDef] = &[
    slider("threshold", "Threshold %", 75.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("spikes", "Spikes", 4.0, 1.0, 16.0, 1.0, 16.0, 0),
    angle("angle", "Angle", 45.0),
    slider("length", "Length", 150.0, 1.0, 5000.0, 5.0, 800.0, 1),
    slider("falloff", "Falloff", 2.0, 0.25, 8.0, 0.5, 6.0, 2),
    slider("strength", "Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    color("tint", "Tint", [1.0, 0.95, 0.85, 1.0]),
    checkbox("rainbow", "Rainbow", false),
    popup("blend", "Blend Mode", &["Screen", "Add"], 0),
    popup("output", "Output", &["Composite", "Glints Only"], 0),
    // 1.20.0
    slider("halo", "Halo %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("haloSize", "Halo Size %", 40.0, 5.0, 200.0, 10.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.glint",
    name: "M_Glint",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Star glints and anamorphic streaks from highlights: any number of spikes, length, falloff, tint or rainbow.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// A spectrum colour, red at 0 through yellow, green, cyan, blue to violet at 1.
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

/// How much light a spike carries in all: its weights add up to this.
pub const SPIKE_GAIN: f32 = 2.0;

/// The pyramid level the spikes are gathered on: about 48 samples per spike at most.
pub fn level_for(length_px: f32, w: usize, h: usize) -> u32 {
    let mut l = 0u32;
    while l < 5 && length_px / (1u32 << l) as f32 > 48.0 && (w >> (l + 1)) >= 8 && (h >> (l + 1)) >= 8 {
        l += 1;
    }
    l
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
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
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let thr = (fin(p.f("threshold"), 75.0).clamp(0.0, 100.0) / 100.0) as f32;
    let length = (fin(p.f("length"), 150.0).max(1.0) as f32) * s;
    let spikes = fin(p.f("spikes"), 4.0).clamp(1.0, 16.0).round() as usize;
    let falloff = fin(p.f("falloff"), 2.0).clamp(0.25, 8.0) as f32;
    let turn0 = (fin(p.f("angle"), 45.0) / 360.0) as f32;
    let tint = p.color("tint");
    let rainbow = p.b("rainbow");

    // 1. Bright pass (premultiplied light).
    let mut light = Image::new(w, h);
    par::rows(&mut light.data, w, |y0, band| {
        for (o, px) in band.iter_mut().zip(&frame.pixels[y0 * w..]) {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let rgb = [px[0] / a, px[1] / a, px[2] / a];
            let b = Brightness::MaxChannel.of(rgb);
            let k = if b > 0.0 { soft_threshold(b, thr, 0.1) / b } else { 0.0 };
            *o = [px[0] * k, px[1] * k, px[2] * k, 0.0];
        }
    });
    // The glare halo, from the full bright pass (before it is shrunk below).
    let halo = (fin(p.f("halo"), 0.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let halo_img = (halo > 0.0).then(|| {
        let r = f64::from(length) * fin(p.f("haloSize"), 40.0).clamp(5.0, 200.0) / 100.0;
        let blur = |sg: f64| {
            let sg = [sg.max(0.5)];
            let lv = majestic_core::glow::levels(&sg, w, h);
            let copy = Image { width: w, height: h, data: par::to_vec(&light.data) };
            majestic_core::glow::glow(copy, 0, &sg, &[1.0], &lv)
        };
        let (outer, inner) = (blur(r / 2.0), blur(r / 3.2));
        let mut out = Image::new(w, h);
        par::each(&mut out.data, |i, o| {
            let (a, b) = (&outer.data[i], &inner.data[i]);
            let (la, lb) = ((a[0] + a[1] + a[2]) / 3.0, (b[0] + b[1] + b[2]) / 3.0);
            let band = (la * 1.6 - lb).max(0.0);
            if band <= 0.0 {
                return;
            }
            // Hue by how far out: near the light (inner strong) red, outer edge violet.
            let t = (1.0 - lb / (la * 1.6).max(1e-6)).clamp(0.0, 1.0);
            let c = spectrum(t);
            for ch in 0..3 {
                o[ch] = band * c[ch] * halo * 4.0;
            }
        });
        out
    });
    // 2. Down to the gathering level.
    let level = level_for(length, w, h);
    let mut small = light;
    for l in 1..=level {
        small = majestic_core::pyramid::down_to(&small, l);
    }
    let len_l = length / (1u32 << level) as f32;
    let n = len_l.ceil().clamp(1.0, 64.0) as usize;
    let step = len_l / n as f32;
    let dirs: Vec<[f32; 2]> = (0..spikes)
        .map(|k| {
            let t = turn0 + k as f32 / spikes as f32;
            // 0° points up, angles turn clockwise.
            [sin_turns(t), -sin_turns(t + 0.25)]
        })
        .collect();
    // Weight and colour of each sample along a spike.
    // The weights add up to SPIKE_GAIN per spike: a large bright area adds at most that many
    // times its light along each spike, however long the spike or small the copy.
    let shape: Vec<f32> = (1..=n).map(|i| (1.0 - i as f32 / n as f32).max(0.0).powf(falloff)).collect();
    let norm = SPIKE_GAIN / shape.iter().sum::<f32>().max(1e-6);
    let taps: Vec<(f32, [f32; 3])> = shape
        .iter()
        .enumerate()
        .map(|(i, sh)| {
            let t = (i + 1) as f32 / n as f32;
            let c = if rainbow { spectrum(t) } else { [tint[0], tint[1], tint[2]] };
            (sh * norm, c)
        })
        .collect();
    let (sw, sh) = (small.width, small.height);
    let mut streak = Image::new(sw, sh);
    let lit = small.data.iter().filter(|q| q[0].max(q[1]).max(q[2]) > 1e-6).count();
    if lit * 4 < sw * sh {
        // Few lights (the usual case): each lit pixel spreads its light along the spikes,
        // splatting with bilinear weights, which is exactly the transpose of gathering with
        // bilinear reads. Cost follows the number of lights, not the frame size.
        // Each band of rows draws its own rows of every splat, in the same order.
        let lights: Vec<usize> = (0..sw * sh).filter(|&i| small.data[i][0].max(small.data[i][1]).max(small.data[i][2]) > 1e-6).collect();
        let reach = len_l + 2.0;
        par::rows(&mut streak.data, sw, |b0, band| {
            let b1 = b0 + band.len() / sw;
            for &i in &lights {
                let q = &small.data[i];
                let (sx, sy) = ((i % sw) as f32, (i / sw) as f32);
                if sy + reach < b0 as f32 || sy - reach > b1 as f32 {
                    continue;
                }
                for d in &dirs {
                    for (j, (wt, c)) in taps.iter().enumerate() {
                        let dist = (j + 1) as f32 * step;
                        let ty = sy + d[1] * dist;
                        let y0 = ty.floor();
                        let yi = y0 as isize;
                        if yi + 1 < b0 as isize || yi >= b1 as isize {
                            continue;
                        }
                        let tx = sx + d[0] * dist;
                        let x0 = tx.floor();
                        let (fx, fy) = (tx - x0, ty - y0);
                        let add = [q[0] * wt * c[0], q[1] * wt * c[1], q[2] * wt * c[2]];
                        for (ox, oy, k) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                            let (xx, yy) = (x0 as isize + ox, yi + oy);
                            if xx < 0 || yy < b0 as isize || xx as usize >= sw || yy as usize >= b1 || k <= 0.0 {
                                continue;
                            }
                            if let Some(o) = band.get_mut((yy as usize - b0) * sw + xx as usize) {
                                for ch in 0..3 {
                                    o[ch] += add[ch] * k;
                                }
                            }
                        }
                    }
                }
            }
        });
    } else {
        let src = Padded::new(&small, Edge::Transparent);
        par::rows(&mut streak.data, sw, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (x, y) = ((i % sw) as f32 + 0.5, (y0 + i / sw) as f32 + 0.5);
                let mut acc = [0.0f32; 3];
                for d in &dirs {
                    for (j, (wt, c)) in taps.iter().enumerate() {
                        let dist = (j + 1) as f32 * step;
                        let q = src.at(x - d[0] * dist, y - d[1] * dist);
                        for k in 0..3 {
                            acc[k] += q[k] * wt * c[k];
                        }
                    }
                }
                *o = [acc[0], acc[1], acc[2], 0.0];
            }
        });
    }
    // 3. Back up to full size.
    let mut big = streak;
    for l in (0..level).rev() {
        let (tw, th) = (w.div_ceil(1 << l), h.div_ceil(1 << l));
        big = majestic_core::pyramid::up2(&big, tw, th);
    }
    if let Some(hi) = &halo_img {
        par::each(&mut big.data, |i, g| {
            for ch in 0..3 {
                g[ch] += hi.data[i][ch];
            }
        });
    }
    let add = p.e("blend") == 1;
    par::each(frame.pixels, |i, px| {
        let g = &big.data[i];
        let gl: Px = [g[0] * strength, g[1] * strength, g[2] * strength, 0.0];
        if only {
            let a = (gl[0].max(gl[1]).max(gl[2])).clamp(0.0, 1.0);
            *px = [gl[0], gl[1], gl[2], a];
            return;
        }
        for k in 0..3 {
            let v = if add { px[k] + gl[k] } else { px[k] + gl[k] - px[k] * gl[k].min(1.0) };
            px[k] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
        // Glints can light up transparent areas.
        let lit = gl[0].max(gl[1]).max(gl[2]).clamp(0.0, 1.0);
        px[3] = px[3].max(lit);
    });
    Ok(())
}

#[cfg(test)]
mod tests;
