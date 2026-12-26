//! # M_Glint
//!
//! Star glints and streaks from the bright points of the picture, like the spikes a camera's
//! aperture blades or a star filter put on highlights.
//!
//! 1. **Bright pass**: the light above *Threshold* (soft knee, `majestic_core::color::
//!    soft_threshold`, on the brightest channel, so coloured lights glint too).
//! 2. **Spikes**: every output point gathers the light lying behind it along each of the
//!    *Spikes* directions (*Angle* + k · 360° / Spikes), weighted `(1 − d / Length)^Falloff`:
//!    a light then throws a line that fades out at *Length*. Two spikes at *Angle* 90° make a
//!    horizontal anamorphic **streak**. The default is eight spikes: horizontal, vertical and
//!    two diagonals at 75 % size. *Size* and *Brightness* X / Y / Diagonal 1 / Diagonal 2 set
//!    each direction (other spike counts interpolate by angle), *Red / Green / Blue Length*
//!    stretch each colour (50 / 100 / 150 %: white at the core, blue at the tips).
//!    *Threshold Blur* softens what glints, *Glint Blur* softens the spikes. *Rainbow* colours each spike by distance (a spectrum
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
//! *Red / Blue Shift* move those colours out along the spikes (negative: in), *Rainbow Shift
//! Out* moves the spectrum out, and *Glare Rays* adds a fan of fine, uneven rays.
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
use majestic_core::fast::{self, sin_turns};
use majestic_core::finish::{LIGHT, SCREEN_FIRST};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider, join};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, par};

const OWN: &[ParamDef] = &[
    slider("threshold", "Threshold %", 70.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("spikes", "Spikes", 8.0, 1.0, 16.0, 1.0, 16.0, 0),
    angle("angle", "Angle", 0.0),
    slider("length", "Length", 150.0, 1.0, 5000.0, 5.0, 800.0, 1),
    slider("falloff", "Falloff", 2.0, 0.25, 8.0, 0.5, 6.0, 2),
    slider("strength", "Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    color("tint", "Tint", [1.0, 0.95, 0.85, 1.0]),
    checkbox("rainbow", "Rainbow", false),
    popup("blend", "Blend Mode", SCREEN_FIRST, 0),
    popup("output", "Output", &["Composite", "Glints Only"], 0),
    // 1.20.0
    slider("halo", "Halo %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("haloSize", "Halo Size %", 40.0, 5.0, 200.0, 10.0, 100.0, 0),
    // 1.22.0: size and brightness by direction (at Angle 0: X horizontal, Y vertical),
    // length by colour, and two blurs.
    slider("sizeX", "Size X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeY", "Size Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeDiag1", "Size Diagonal 1 %", 75.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeDiag2", "Size Diagonal 2 %", 75.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightX", "Brightness X %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightY", "Brightness Y %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightDiag1", "Brightness Diagonal 1 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("brightDiag2", "Brightness Diagonal 2 %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("sizeRed", "Red Length %", 50.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeGreen", "Green Length %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("sizeBlue", "Blue Length %", 150.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("thresholdBlur", "Threshold Blur", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("glintBlur", "Glint Blur", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    // Colours moved along the spikes, and a fan of fine glare rays.
    slider("shiftOut", "Rainbow Shift Out %", 0.0, -200.0, 200.0, -100.0, 100.0, 0),
    slider("shiftRed", "Red Shift %", 0.0, -100.0, 200.0, -100.0, 100.0, 0),
    slider("shiftBlue", "Blue Shift %", 0.0, -100.0, 200.0, -100.0, 100.0, 0),
    slider("glareRays", "Glare Rays", 0.0, 0.0, 48.0, 0.0, 48.0, 0),
    slider("glareLength", "Glare Ray Length %", 80.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("glareBright", "Glare Ray Brightness %", 50.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("glareSeed", "Glare Ray Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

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

/// Most spike samples per frame pixel.
pub const SAMPLES_PER_PIXEL: usize = 12;

/// How much light a spike carries in all: its weights add up to this.
pub const SPIKE_GAIN: f32 = 2.0;

/// How much of a light lands `dx`, `dy` pixels from it, per colour.
struct Mark {
    dx: i32,
    dy: i32,
    c: [f32; 3],
}

/// The spikes' samples, each shared out over the four pixels around it, by row and column.
fn kernel(lines: &[Spike]) -> Vec<Mark> {
    let mut all: Vec<Mark> = Vec::with_capacity(lines.iter().map(|l| 4 * l.taps.len()).sum());
    for l in lines {
        for (j, t) in l.taps.iter().enumerate() {
            let dist = (j + 1) as f32 * l.step;
            let (x, y) = (l.dir[0] * dist, l.dir[1] * dist);
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (x - x0, y - y0);
            for (ox, oy, k) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                // (Upright and level spikes miss the pixel beside them by a rounding error.)
                if k > 1e-6 {
                    all.push(Mark { dx: x0 as i32 + ox, dy: y0 as i32 + oy, c: t.map(|v| v * k) });
                }
            }
        }
    }
    all.sort_by_key(|m| (m.dy, m.dx));
    all.dedup_by(|b, a| {
        let same = (a.dx, a.dy) == (b.dx, b.dy);
        if same {
            for ch in 0..3 {
                a.c[ch] += b.c[ch];
            }
        }
        same
    });
    all
}

/// The value for a spike `turn` turns clockwise from the first one, from the four directions'
/// values `[Y, Diagonal 1, X, Diagonal 2]` (0°, 45°, 90°, 135°), interpolating between them.
pub fn by_direction(v: [f32; 4], turn: f32) -> f32 {
    let u = turn.rem_euclid(0.5) * 8.0;
    let (i, f) = (u as usize % 4, u.fract());
    v[i] * (1.0 - f) + v[(i + 1) % 4] * f
}

/// One spike: its direction, the distance between samples and each sample's colour weight.
struct Spike {
    dir: [f32; 2],
    step: f32,
    taps: Vec<[f32; 3]>,
}

/// The pyramid level the spikes are gathered on: about 48 samples per spike at most.
pub fn level_for(length_px: f32, w: usize, h: usize) -> u32 {
    let mut l = 0u32;
    while l < 5 && length_px / (1u32 << l) as f32 > 48.0 && (w >> (l + 1)) >= 8 && (h >> (l + 1)) >= 8 {
        l += 1;
    }
    l
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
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
    let thr = (fin(p.f("threshold"), 70.0).clamp(0.0, 100.0) / 100.0) as f32;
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
    let pct = |id: &str, d: f64, hi: f64| (fin(p.f(id), d).clamp(0.0, hi) / 100.0) as f32;
    let dir4 = |ids: [&str; 4], d: [f64; 4]| [0, 1, 2, 3].map(|i| pct(ids[i], d[i], 1000.0));
    let sizes = dir4(["sizeY", "sizeDiag1", "sizeX", "sizeDiag2"], [100.0, 75.0, 100.0, 75.0]);
    let brights = dir4(["brightY", "brightDiag1", "brightX", "brightDiag2"], [100.0; 4]);
    // A rainbow already colours by distance, so it has one length for all colours.
    let rgb_len = if rainbow { [1.0; 3] } else { [pct("sizeRed", 50.0, 400.0), pct("sizeGreen", 100.0, 400.0), pct("sizeBlue", 150.0, 400.0)] };
    let cmax = rgb_len[0].max(rgb_len[1]).max(rgb_len[2]);
    let shift = |id: &str, lo: f64| (fin(p.f(id), 0.0).clamp(lo, 200.0) / 100.0) as f32;
    let shifts = [shift("shiftRed", -100.0), 0.0, shift("shiftBlue", -100.0)];
    let out = shift("shiftOut", -200.0);
    let shift_max = shifts[0].max(shifts[2]).max(0.0);
    // (turn, size, brightness) of each spike that shows at all.
    let mut arms: Vec<(f32, f32, f32)> = (0..spikes)
        .map(|k| {
            let rel = k as f32 / spikes as f32;
            (turn0 + rel, by_direction(sizes, rel), by_direction(brights, rel))
        })
        .filter(|a| a.1 * cmax > 0.0 && a.2 > 0.0)
        .collect();
    let rays = fin(p.f("glareRays"), 0.0).clamp(0.0, 48.0).round() as u32;
    let (ray_len, ray_bright) = (pct("glareLength", 80.0, 400.0), pct("glareBright", 50.0, 1000.0));
    let seed = fin(p.f("glareSeed"), 0.0).clamp(0.0, 1e9) as u32;
    for k in 0..rays {
        let r = |n: u32| majestic_core::noise::unit(majestic_core::noise::hash2(k, n, seed));
        // Spread round the circle, unevenly, with unequal lengths and brightness.
        let turn = turn0 + (k as f32 + r(0)) / rays as f32;
        let arm = (turn, ray_len * (0.35 + 0.65 * r(1)), ray_bright * (0.2 + 0.8 * r(2)));
        if arm.1 * cmax > 0.0 && arm.2 > 0.0 {
            arms.push(arm);
        }
    }
    let longest = arms.iter().fold(0.0f32, |m, a| m.max(a.1)) * (cmax + shift_max) * length;
    // 2. Down to the gathering level. A rainbow's single length gathers on the same copy as the
    //    colour lengths would (up to 1.5 times as long), or it costs four times as much.
    let mut level = level_for(if rainbow { longest * 1.5 } else { longest }, w, h);
    // The host stops a render past its instruction budget, which is per frame pixel: on a small
    // preview the spikes are as many samples per pixel as they are long, so they are gathered on
    // a smaller copy until the samples fit.
    let budget = SAMPLES_PER_PIXEL * w * h;
    // Pixels that take work: all of a copy when gathering, only the lit ones when splatting.
    let lit = light.data.iter().filter(|q| q[0].max(q[1]).max(q[2]) > 1e-6).count();
    let cells = |l: u32| (w.div_ceil(1 << l) * h.div_ceil(1 << l)).min(lit.saturating_mul(4));
    let samples = |l: u32| {
        let k = length * (cmax + shift_max) / (1u32 << l) as f32;
        arms.iter().map(|a| (a.1 * k).ceil().clamp(1.0, 128.0) as usize).sum::<usize>()
    };
    while level < 5 && (w >> (level + 1)) >= 8 && (h >> (level + 1)) >= 8 && cells(level).saturating_mul(samples(level)) > budget {
        level += 1;
    }
    // Where no smaller copy is left, the samples along a spike go further apart.
    let most = (budget / cells(level).saturating_mul(arms.len()).max(1)).clamp(4, 128) as f32;
    let mut small = light;
    for l in 1..=level {
        small = majestic_core::pyramid::down_to(&small, l);
    }
    let shrink = 1.0 / (1u32 << level) as f32;
    let blur_px = |id: &str| f64::from(s * shrink) * fin(p.f(id), 0.0).clamp(0.0, 500.0);
    let soften = blur_px("thresholdBlur");
    if soften > 0.0 {
        majestic_core::blur::gaussian(&mut small, soften, soften);
    }
    // Weight and colour of each sample along each spike. At equal brightness every spike is as
    // bright near the light as any other: a spike's weights add up to SPIKE_GAIN at 100 % size.
    let shape = |t: f32| (1.0 - t).max(0.0).powf(falloff);
    let lines: Vec<Spike> = arms
        .iter()
        .map(|&(turn, size, bright)| {
            let len = length * shrink * size;
            let reach = len * (cmax + shift_max);
            let n = reach.ceil().clamp(1.0, most) as usize;
            let step = reach / n as f32;
            let m = len / step;
            let sum: f32 = (1..=n).map(|i| shape(i as f32 / m)).sum();
            let norm = SPIKE_GAIN * size * bright / sum.max(0.5 * m / (falloff + 1.0)).max(0.5);
            let taps = (1..=n)
                .map(|i| {
                    let c = if rainbow { spectrum(i as f32 / n as f32 - out) } else { [tint[0], tint[1], tint[2]] };
                    [0, 1, 2].map(|k| {
                        if rgb_len[k] <= 0.0 {
                            return 0.0;
                        }
                        // A shifted colour starts further out (or, negative, further in).
                        let t = i as f32 / (m * rgb_len[k]) - shifts[k] / rgb_len[k];
                        if t < 0.0 && shifts[k] > 0.0 { 0.0 } else { shape(t.max(0.0)) * norm * c[k] }
                    })
                })
                .collect();
            // 0° points up, angles turn clockwise.
            Spike { dir: [sin_turns(turn), -sin_turns(turn + 0.25)], step, taps }
        })
        .collect();
    let (sw, sh) = (small.width, small.height);
    let mut streak = Image::new(sw, sh);
    let lit = small.data.iter().filter(|q| q[0].max(q[1]).max(q[2]) > 1e-6).count();
    // Every sample of every spike as whole-pixel steps and weights: a sample sits at the same
    // place between pixels wherever it is read, so its bilinear weights are worked out once, and
    // samples that share a pixel are added up.
    let marks = kernel(&lines);
    if lit * 4 < sw * sh {
        // Few lights (the usual case): each lit pixel spreads its light along the spikes. Cost
        // follows the number of lights, not the frame size. Each band of rows draws its own rows.
        let lights: Vec<usize> = (0..sw * sh).filter(|&i| small.data[i][0].max(small.data[i][1]).max(small.data[i][2]) > 1e-6).collect();
        par::rows(&mut streak.data, sw, |b0, band| {
            let b1 = (b0 + band.len() / sw) as i32;
            for &i in &lights {
                let q = &small.data[i];
                let (sx, sy) = ((i % sw) as i32, (i / sw) as i32);
                // The marks go from top to bottom.
                let from = marks.partition_point(|m| sy + m.dy < b0 as i32);
                for m in marks[from..].iter().take_while(|m| sy + m.dy < b1) {
                    let x = sx + m.dx;
                    if x < 0 || x >= sw as i32 {
                        continue;
                    }
                    if let Some(o) = band.get_mut((sy + m.dy) as usize * sw - b0 * sw + x as usize) {
                        for ch in 0..3 {
                            o[ch] += q[ch] * m.c[ch];
                        }
                    }
                }
            }
        });
    } else {
        // The same sums from the other side, a row at a time.
        par::rows(&mut streak.data, sw, |y0, band| {
            for (r, row) in band.chunks_exact_mut(sw).enumerate() {
                let y = (y0 + r) as i32;
                for m in &marks {
                    let from = y - m.dy;
                    if from < 0 || from >= sh as i32 || m.dx.unsigned_abs() as usize >= sw {
                        continue;
                    }
                    let src = &small.data[from as usize * sw..][..sw];
                    let (to, src) = if m.dx >= 0 { (&mut row[m.dx as usize..], src) } else { (&mut row[..], &src[m.dx.unsigned_abs() as usize..]) };
                    let c = m.c;
                    for (o, q) in to.iter_mut().zip(src) {
                        o[0] += q[0] * c[0];
                        o[1] += q[1] * c[1];
                        o[2] += q[2] * c[2];
                    }
                }
            }
        });
    }
    let soft = blur_px("glintBlur");
    if soft > 0.0 {
        majestic_core::blur::gaussian(&mut streak, soft, soft);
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
    par::rows(frame.pixels, 1, |i0, band| {
        for (px, g) in band.iter_mut().zip(&big.data[i0..]) {
            let gl = [g[0] * strength, g[1] * strength, g[2] * strength];
            let lit = fast::clamp(fast::max(fast::max(gl[0], gl[1]), gl[2]), 0.0, 1.0);
            if only {
                *px = [gl[0], gl[1], gl[2], lit];
                continue;
            }
            for k in 0..3 {
                let v = if add { px[k] + gl[k] } else { px[k] + gl[k] - px[k] * fast::min(gl[k], 1.0) };
                px[k] = if v.is_finite() { fast::max(v, 0.0) } else { 0.0 };
            }
            // Glints can light up transparent areas.
            px[3] = fast::max(px[3], lit);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
