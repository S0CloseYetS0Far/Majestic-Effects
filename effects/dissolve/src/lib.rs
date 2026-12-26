//! # M_Dissolve
//!
//! A transition: *Transition Completion* 0 % leaves the layer untouched, 100 % makes it fully
//! transparent (key 100 → 0 % to bring a layer in). In between the layer dissolves in one of
//! these **Styles**:
//!
//! * **Crossfade**: opacity `1 − p`.
//! * **Blur**, **Pixelate**, **Static**, **Waves**, **Vortex**, **Puddle**, **Distort**,
//!   **Shake**: the picture is blurred, cut into growing blocks, covered in noise, waved,
//!   twisted around *Center*, rippled, pushed around by fractal noise or shaken, more and more as
//!   the transition goes on (strength `e = p^0.7` times *Amount*), while it fades out over the
//!   second part (`1 − smoothstep(0.25, 1, p)`).
//! * **Luma**: the darks (or the lights, *Luma Order*) go first: each pixel disappears when the
//!   transition passes its brightness, with a soft edge of *Softness* (threshold reveal, see
//!   `majestic_core::transition`).
//! * **Speckle**: each pixel disappears at its own random moment (seeded noise), in clumps of
//!   *Amount* px.
//!
//! * **Bubble**, **Digital Damage**, **Pixel Mosh**, **Pixel Sort**, **Paint**: cells swelling
//!   like lenses, blocks jumping and tearing (more each frame), blocks smearing along their own
//!   directions (the datamosh look), rows sorting over a widening brightness range, and a
//!   Kuwahara paint filter with growing strokes, each fading out like the other effect styles.
//! * **Diffuse**: every pixel is scattered to a random spot up to *Amount* px away (further as
//!   it goes), so the picture breaks into sand while it fades.
//! * **Film**: an optical-printer dissolve: the fade runs in film density (exposure falls off
//!   faster in the shadows), the picture dips darker and warmer through the middle, and grain
//!   and a little flicker rise there (*Amount* scales the grain), as two exposures overlap on
//!   film stock.
//!
//! **Controls for every style**: *Direction* (dissolve the layer off, or on), *Slow In* / *Slow
//! Out* (ease the start and end), *Fade Speed* (the fade takes a shorter part of the middle).
//! **For some styles**: *Wrap* (what moved pixels read past the frame), *Height %* (vertical size
//! of blur, blocks, cells and waves), *Frequency*, *Angle*, *Motion Speed*, and the settings at
//! the end of the list named for their style. *Pixelate Wipe Width* turns Pixelate into a wipe
//! along *Angle* with a band of growing blocks.
//!
//! The ends are exact: nothing changes at the start, the transition is complete at the end.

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
use majestic_core::blur::{Past, boxes, gaussian_edges};
use majestic_core::color::LUMA_709;
use majestic_core::fast::sin_turns;
use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, point, popup, slider};
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::transition::{PROGRESS, keep, progress, threshold};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const STYLES: &[&str] = &[
    "Crossfade", "Blur", "Luma", "Speckle", "Static", "Pixelate", "Waves", "Vortex", "Puddle", "Distort", "Shake", "Bubble",
    "Pixel Sort", "Digital Damage", "Pixel Mosh", "Paint", "Diffuse", "Film",
];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Style", STYLES, 1),
    slider("amount", "Amount", 60.0, 0.0, 2000.0, 0.0, 300.0, 1),
    point("center", "Center", [0.5, 0.5]),
    popup("lumaOrder", "Luma Order", &["Darks First", "Lights First"], 0),
    slider("softness", "Softness %", 10.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("direction", "Direction", &["Dissolve Off", "Dissolve On"], 0),
    slider("slowIn", "Slow In %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("slowOut", "Slow Out %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("fadeSpeed", "Fade Speed", 1.0, 1.0, 100.0, 1.0, 10.0, 2),
    popup("wrap", "Wrap", &["No", "Tile", "Reflect", "Repeat Edge Pixels"], 2),
    slider("height", "Height %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("frequency", "Frequency", 1.0, 0.05, 20.0, 0.2, 5.0, 2),
    slider("angle", "Angle", 0.0, -36000.0, 36000.0, -180.0, 180.0, 1),
    slider("motionSpeed", "Motion Speed", 1.0, 0.0, 50.0, 0.0, 4.0, 2),
    slider("filmGamma", "Film Gamma", 1.8, 0.1, 10.0, 0.5, 4.0, 2),
    slider("lumaSmooth", "Luma Smoothing", 0.0, 0.0, 500.0, 0.0, 50.0, 1),
    slider("damageExtras", "Damage Color Glitches %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup("sortShape", "Sort Shape", &["Lines", "Rays", "Circles"], 0),
    popup("sortBy", "Sort By", &["Brightness", "Hue", "Saturation", "Red", "Green", "Blue", "Darkest Channel", "Brightest Channel"], 0),
    popup("sortOrder", "Sort Order", &["Forward", "Reverse"], 0),
    slider("shakeBlur", "Shake Motion Blur %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("shakeSplit", "Shake RGB Split %", 0.0, 0.0, 400.0, 0.0, 100.0, 0),
    slider("pixelWipe", "Pixelate Wipe Width %", 0.0, 0.0, 400.0, 0.0, 150.0, 0),
    // 1.23.0
    popup("blurFilter", "Blur Filter", &["Gauss", "Triangle", "Box"], 0),
    angle("waveDisplace", "Wave Displace Angle", 90.0),
    angle("vortexRotate", "Vortex Rotate", 0.0),
    slider("puddleInner", "Puddle Inner Radius %", 0.0, 0.0, 500.0, 0.0, 100.0, 1),
    slider("puddleOuter", "Puddle Outer Radius % (0 = all)", 0.0, 0.0, 500.0, 0.0, 200.0, 1),
    slider("shakeZoom", "Shake Zoom %", 0.0, 0.0, 100.0, 0.0, 50.0, 1),
    angle("shakeTilt", "Shake Tilt", 0.0),
    slider("sortLength", "Sort Max Length (0 = all)", 0.0, 0.0, 10_000.0, 0.0, 800.0, 0),
    slider("sortInner", "Sort Inner Radius %", 0.0, 0.0, 500.0, 0.0, 100.0, 1),
    slider("sortSweep", "Sort Degrees", 360.0, 0.0, 360.0, 0.0, 360.0, 0),
    // Added in 1.24.
    slider("damageShift", "Damage Shift Amount %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    checkbox("damageInvert", "Damage Invert", true),
    checkbox("damagePixelate", "Damage Pixelate", true),
    checkbox("damageSplit", "Damage Color Split", true),
    checkbox("damageNoise", "Damage Noise Flare", true),
    slider("damageFlow", "Damage Flow %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.dissolve",
    name: "M_Dissolve",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Dissolve transitions: crossfade, blur, luma, speckle, static, pixelate, waves, vortex, puddle, distort and shake.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

fn luma(p: &Px) -> f32 {
    if p[3] <= 1e-6 {
        return 0.0;
    }
    (LUMA_709[0] * p[0] + LUMA_709[1] * p[1] + LUMA_709[2] * p[2]) / p[3]
}

/// Opacity of the effect styles at progress `p`: full for the first quarter, then a smooth fade.
pub fn fade(p: f32) -> f32 {
    let t = ((p - 0.25) / 0.75).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Speed curve: `t` (0–1) with its start and end slowed by `slow_in` / `slow_out` (0–1), a
/// cubic with end slopes `1 − slow`. Both 0 is `t` itself.
pub fn timing(t: f32, slow_in: f32, slow_out: f32) -> f32 {
    if slow_in <= 0.0 && slow_out <= 0.0 {
        return t;
    }
    let (t2, t3) = (t * t, t * t * t);
    ((t3 - 2.0 * t2 + t) * (1.0 - slow_in) + (3.0 * t2 - 2.0 * t3) + (t3 - t2) * (1.0 - slow_out)).clamp(0.0, 1.0)
}

/// Which pixels [`sort_shaped`] sorts together.
struct Lines {
    /// 0 straight lines at `angle`, 1 rays from `c`, 2 circles about it.
    shape: usize,
    angle: f32,
    c: (f32, f32),
    /// Rays and circles: nothing nearer than `inner` px, and only `sweep` turns from `angle`.
    inner: f32,
    sweep: f32,
}

/// Sorts pixels along straight lines, along rays or around circles. Every pixel is on at most
/// one line, so the lines are sorted on every core.
fn sort_shaped(o: &mut [Px], w: usize, h: usize, l: &Lines, sort: &(dyn Fn(&mut [Px]) + Sync)) {
    const OUT: u32 = u32::MAX;
    let (sn, cs) = l.angle.to_radians().sin_cos();
    // Lines walk along the longer axis, stepping across it by the slope.
    let flat = cs.abs() >= sn.abs();
    let major = if flat { w } else { h };
    let slope = if flat { sn / cs } else { cs / sn };
    let reach = ((major as f32 * slope.abs()).ceil() as isize) + 1;
    let turns = std::f32::consts::PI * (w + h) as f32;
    let start_turn = l.angle / 360.0 + 0.25;
    // (line, place on it) of every pixel.
    let keys: Vec<(u32, f32)> = par::map(w * h, |i| {
        if l.shape == 0 {
            let (m, n) = if flat { (i % w, i / w) } else { (i / w, i % w) };
            return ((n as isize - (m as f32 * slope).round() as isize + reach) as u32, m as f32);
        }
        let (dx, dy) = ((i % w) as f32 + 0.5 - l.c.0, (i / w) as f32 + 0.5 - l.c.1);
        let r = (dx * dx + dy * dy).sqrt();
        let a = majestic_core::fast::atan2_turns(dy, dx) + 0.5;
        let a = a - a.floor();
        if r < l.inner || (l.sweep < 1.0 && (a - start_turn).fraction() > l.sweep) {
            return (OUT, 0.0);
        }
        if l.shape == 1 { ((a * turns) as u32, r) } else { (r.min(1e6) as u32, a) }
    });
    // Counting sort of the pixels by line.
    let lines = keys.iter().filter(|k| k.0 != OUT).map(|k| k.0 as usize + 1).max().unwrap_or(0);
    let mut start = vec![0usize; lines + 1];
    for k in keys.iter().filter(|k| k.0 != OUT) {
        start[k.0 as usize + 1] += 1;
    }
    for i in 0..lines {
        start[i + 1] += start[i];
    }
    let mut next = start.clone();
    let mut order = vec![0u32; start[lines]];
    for (i, k) in keys.iter().enumerate().filter(|(_, k)| k.0 != OUT) {
        order[next[k.0 as usize]] = i as u32;
        next[k.0 as usize] += 1;
    }
    let jobs = (par::threads() * 8).max(1);
    let src: &[Px] = o;
    let done: Vec<Vec<(u32, Px)>> = par::jobs(jobs, |j| {
        let mut out = Vec::new();
        let mut line: Vec<Px> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        // Lines `j`, `j + jobs`, …: long and short ones are shared out evenly.
        for l in (j..lines).step_by(jobs) {
            idx.clear();
            idx.extend_from_slice(&order[start[l]..start[l + 1]]);
            if idx.len() < 2 {
                continue;
            }
            idx.sort_unstable_by(|&a, &b| keys[a as usize].1.total_cmp(&keys[b as usize].1).then(a.cmp(&b)));
            line.clear();
            line.extend(idx.iter().map(|&i| src[i as usize]));
            sort(&mut line);
            out.extend(idx.iter().copied().zip(line.iter().copied()));
        }
        out
    });
    for (i, v) in done.into_iter().flatten() {
        o[i as usize] = v;
    }
}

/// [`majestic_core::stylize::sort_line`] by one colour channel: 3 red, 4 green, 5 blue,
/// 6 the darkest, 7 the brightest.
fn sort_channel(line: &mut [Px], lo: f32, hi: f32, which: usize, max_len: usize, descending: bool) {
    let value = |p: &Px| {
        let a = if p[3] > 1e-6 { p[3] } else { 1.0 };
        let [r, g, b] = [p[0] / a, p[1] / a, p[2] / a];
        match which {
            3 => r,
            4 => g,
            5 => b,
            6 => r.min(g).min(b),
            _ => r.max(g).max(b),
        }
    };
    let inside = |p: &Px| (lo..=hi).contains(&majestic_core::stylize::brightness(p));
    let mut i = 0;
    while i < line.len() {
        let mut j = i;
        while j < line.len() && (max_len == 0 || j - i < max_len) && inside(&line[j]) {
            j += 1;
        }
        line[i..j].sort_by(|a, b| if descending { value(b).total_cmp(&value(a)) } else { value(a).total_cmp(&value(b)) });
        i = j.max(i + 1);
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let num = |id: &str, d: f64, lo: f64, hi: f64| fin(p.f(id), d).clamp(lo, hi) as f32;
    let raw = progress(p.f("progress"));
    let mut pr = timing(raw, num("slowIn", 20.0, 0.0, 100.0) / 100.0, num("slowOut", 20.0, 0.0, 100.0) / 100.0);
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
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let amount = fin(p.f("amount"), 60.0).max(0.0) as f32 * s;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let style = p.e("style").min(STYLES.len() - 1);
    let e = pr.powf(0.7);
    let speed = num("fadeSpeed", 1.0, 1.0, 100.0);
    let op = fade(((pr - 0.625) * speed + 0.625).clamp(0.0, 1.0));
    // Repeat Edge Pixels reads unfolded positions from a picture whose edge pixels go on.
    let smear = p.e("wrap") == 3;
    let wrap = if smear { Wrap::No } else { Wrap::from_index(p.e("wrap")) };
    let hr = num("height", 100.0, 0.0, 1000.0) / 100.0;
    let freq = num("frequency", 1.0, 0.05, 20.0);
    let angle = num("angle", 0.0, -36000.0, 36000.0);
    let (asn, acs) = angle.to_radians().sin_cos();
    let rate = num("motionSpeed", 1.0, 0.0, 50.0);
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let soft = (fin(p.f("softness"), 10.0).clamp(0.0, 100.0) / 100.0) as f32;
    // Noise that changes: every frame at Motion Speed 1, held for longer below it.
    let fr = if rate == 1.0 {
        (fin(time, 0.0) * 1000.0).round() as i64 as u32
    } else {
        (fin(time, 0.0) * 24.0 * f64::from(rate)).floor() as i64 as u32
    };

    match style {
        5 if num("pixelWipe", 0.0, 0.0, 400.0) > 0.0 => {
            // A pixelating wipe: a band travelling along Angle in which the blocks grow, with
            // nothing left behind it. Whole blocks go at once.
            let band = num("pixelWipe", 0.0, 0.0, 400.0) / 100.0;
            let th = pr * (1.0 + band) - band;
            let src = Padded::of(w, h, frame.pixels, Edge::Repeat);
            let dir = [asn, -acs];
            let span = (dir[0].abs() * w as f32 + dir[1].abs() * h as f32).max(1.0);
            let block = (amount * 0.5).max(2.0);
            let tall = (block * hr).max(1.0);
            let (mx, my) = (w as f32 / 2.0, h as f32 / 2.0);
            let along = |x: f32, y: f32| ((x - mx) * dir[0] + (y - my) * dir[1]) / span + 0.5;
            par::rows(frame.pixels, w, |y0, rows| {
                for (i, px) in rows.iter_mut().enumerate() {
                    let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                    let bx = (((x - cx) / block).floor() + 0.5) * block + cx;
                    let by = (((y - cy) / tall).floor() + 0.5) * tall + cy;
                    let d = along(bx, by).clamp(0.0, 1.0) - th;
                    if d <= 0.0 {
                        *px = [0.0; 4];
                    } else if d < band {
                        // Small blocks far from the edge, full size near it.
                        let near = 1.0 - d / band;
                        let k = (near * 3.0).ceil() / 3.0;
                        let (bw, bh) = ((block * k).max(1.0), (tall * k).max(1.0));
                        *px = src.at((((x - cx) / bw).floor() + 0.5) * bw + cx, (((y - cy) / bh).floor() + 0.5) * bh + cy);
                    }
                }
            });
        }
        0 => {
            let k = 1.0 - ((pr - 0.5) * speed + 0.5).clamp(0.0, 1.0);
            par::each(frame.pixels, |_, px| *px = px.map(|v| v * k));
        }
        17 => {
            // Film: exposure falls off in density (gamma), a mid-transition dip, warm cast,
            // grain and flicker peaking half way.
            let mid = 1.0 - (2.0 * pr - 1.0).abs();
            let flick = 1.0 + (unit(hash2(fr, 0xf11, seed)) - 0.5) * 0.12 * mid;
            let dip = (1.0 - 0.3 * mid) * flick;
            let gamma = 1.0 + (num("filmGamma", 1.8, 0.1, 10.0) - 1.0) * mid;
            let grain = (amount / 60.0).min(4.0) * 0.12 * mid;
            let warm = [1.0 + 0.06 * mid, 1.0, 1.0 - 0.1 * mid];
            par::rows(frame.pixels, w, |y0, band| {
                for (i, px) in band.iter_mut().enumerate() {
                    let a = px[3];
                    if a <= 1e-6 {
                        continue;
                    }
                    let n = if grain > 0.0 {
                        majestic_core::noise::white_gauss((i % w) as u32, (y0 + i / w) as u32, fr ^ seed) * grain
                    } else {
                        0.0
                    };
                    for c in 0..3 {
                        let v = majestic_core::fast::min((px[c] / a).max(0.0).powf(gamma), 65_504.0) * dip * warm[c] + n;
                        px[c] = v.max(0.0) * a;
                    }
                    *px = px.map(|v| v * (1.0 - pr));
                }
            });
        }
        2 | 3 => {
            let th = threshold(pr, soft / 2.0);
            let lights = p.e("lumaOrder") == 1;
            let cell = amount.max(1.0);
            let noise = Gradient::new(seed);
            let smooth = num("lumaSmooth", 0.0, 0.0, 500.0) * s;
            let smoothed = if style == 2 && smooth > 0.0 {
                let mut l = Image::from_pixels(w, h, frame.pixels);
                par::each(&mut l.data, |_, v| {
                    let y = luma(v);
                    *v = [y, y, y, 1.0];
                });
                Some(gaussian_edges(&l, f64::from(smooth), f64::from(smooth), Edge::Repeat))
            } else {
                None
            };
            let cell = (cell / freq).max(1.0);
            let cell_y = (cell * hr).max(1.0);
            par::each(frame.pixels, |i, px| {
                let sv = if style == 2 {
                    let l = smoothed.as_ref().and_then(|b| b.data.get(i)).map_or_else(|| luma(px), |v| v[0]).clamp(0.0, 1.0);
                    if lights { 1.0 - l } else { l }
                } else {
                    // Clumpy random order: fine white noise mixed with noise of Amount px.
                    let (x, y) = ((i % w) as f32, (i / w) as f32);
                    let fine = unit(hash2(i as u32 % w as u32, i as u32 / w as u32, seed));
                    let coarse = (0.5 + noise.fbm(x / cell, y / cell_y, 0.0, 2.0, 0.5) * 0.9).clamp(0.0, 1.0);
                    0.35 * fine + 0.65 * coarse
                };
                let k = keep(sv - th, soft);
                *px = px.map(|v| v * k);
            });
        }
        15 => {
            // Paint: a Kuwahara filter whose strokes grow. (Its own arm: no copy of the frame,
            // as the filter needs the memory.)
            let r = (e * amount / 4.0).round().max(1.0) as usize;
            let k = {
                let pixels: &[Px] = frame.pixels;
                let col: Vec<[f32; 3]> = par::map(w * h, |i| {
                    let p = pixels[i];
                    if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.0; 3] }
                });
                majestic_core::stylize::kuwahara(&col, w, h, r)
            };
            par::each(frame.pixels, |i, px| {
                let (c, a) = (k[i], px[3]);
                *px = [c[0] * a, c[1] * a, c[2] * a, a].map(|v| if v.is_finite() { v * op } else { 0.0 });
            });
        }
        _ => {
            let src = Image::from_pixels(w, h, frame.pixels);
            let edge = Edge::Repeat;
            let out: Vec<Px> = match style {
                12 => {
                    // Rows sorted by brightness over a range that widens from the middle.
                    let mut o = par::to_vec(&src.data);
                    let (lo, hi) = (0.5 - 0.5 * e, 0.5 + 0.5 * e);
                    let (by, rev) = (p.e("sortBy").min(7), p.e("sortOrder") == 1);
                    let most = (num("sortLength", 0.0, 0.0, 10_000.0) * s).round() as usize;
                    let sort = |line: &mut [Px]| {
                        if by < 3 {
                            majestic_core::stylize::sort_line(line, lo, hi, by, most, rev);
                        } else {
                            sort_channel(line, lo, hi, by, most, rev);
                        }
                    };
                    let lines = Lines {
                        shape: p.e("sortShape").min(2),
                        angle,
                        c: (cx, cy),
                        inner: num("sortInner", 0.0, 0.0, 500.0) / 100.0 * w as f32,
                        sweep: num("sortSweep", 360.0, 0.0, 360.0) / 360.0,
                    };
                    if lines.shape == 0 && angle == 0.0 {
                        par::rows(&mut o, w, |_, band| {
                            for row in band.chunks_exact_mut(w) {
                                sort(row);
                            }
                        });
                    } else {
                        sort_shaped(&mut o, w, h, &lines, &sort);
                    }
                    o
                }
                1 => {
                    let sg = f64::from(e * amount / 2.0);
                    let passes = 3 - p.e("blurFilter").min(2);
                    let mut soft = Image::from_pixels(w, h, &src.data);
                    boxes(&mut soft, sg, sg * f64::from(hr), Past::Edge, passes);
                    soft.data
                }
                4 => {
                    let mut o = par::to_vec(&src.data);
                    par::each(&mut o, |i, px| {
                        let n = unit(hash2(i as u32, fr, seed)) - 0.5;
                        let a = px[3];
                        // Towards noise around mid grey as the static takes over.
                        let g = (0.25 + n * 1.6) * e * a;
                        for v in px.iter_mut().take(3) {
                            *v = (*v * (1.0 - 0.5 * e) + g).max(0.0);
                        }
                    });
                    o
                }
                5 => {
                    // (One full-size pixel at the least.)
                    let one = s.min(1.0);
                    let block = (one + e * amount).max(1.0);
                    let tall = (one + e * amount * hr).max(1.0);
                    let pad = Padded::new(&src, edge);
                    par::map(w * h, |i| {
                        let (x, y) = ((i % w) as f32, (i / w) as f32);
                        let bx = ((x - cx) / block).floor() * block + cx + block / 2.0;
                        let by = ((y - cy) / tall).floor() * tall + cy + tall / 2.0;
                        pad.at(bx, by)
                    })
                }
                _ => {
                    let pad = Padded::new(&src, if wrap == Wrap::No && !smear { Edge::Transparent } else { Edge::Repeat });
                    let (wf, hf) = (w as f32, h as f32);
                    let at = |x: f32, y: f32| pad.at(wrap.fold(x, wf), wrap.fold(y, hf));
                    let noise = Gradient::new(seed);
                    let shake = [
                        (unit(hash2(fr, 1, seed)) - 0.5) * 2.0 * e * amount,
                        (unit(hash2(fr, 2, seed)) - 0.5) * 2.0 * e * amount * hr,
                    ];
                    let smear = num("shakeBlur", 0.0, 0.0, 400.0) / 100.0;
                    let split = num("shakeSplit", 0.0, 0.0, 400.0) / 100.0;
                    // (Colours apart read three times as much: fewer steps in a plug-in, to stay in its budget.)
                    let most = if cfg!(target_arch = "wasm32") && split > 0.0 { 12 } else { 16 };
                    let taps = if smear > 0.0 { ((shake[0].hypot(shake[1]) * smear / 2.0) as usize + 2).min(most) } else { 1 };
                    let extras = num("damageExtras", 50.0, 0.0, 100.0) / 100.0;
                    let jump = num("damageShift", 100.0, 0.0, 1000.0) / 100.0;
                    let flow = num("damageFlow", 0.0, 0.0, 100.0) / 100.0;
                    // Which extra glitches are on, in the order they are picked.
                    let kinds = ["damageInvert", "damagePixelate", "damageSplit", "damageNoise"].map(|id| p.b(id));
                    let (wsn, wcs) = (fin(p.f("angle"), 0.0) + fin(p.f("waveDisplace"), 90.0) % 360.0 - 90.0).to_radians().sin_cos();
                    let wave = [wcs as f32, wsn as f32];
                    let vortex_rotate = e * (fin(p.f("vortexRotate"), 0.0) % 36000.0 / 360.0) as f32;
                    let inner = num("puddleInner", 0.0, 0.0, 500.0) / 100.0 * wf;
                    let outer = num("puddleOuter", 0.0, 0.0, 500.0) / 100.0 * wf;
                    let ring = |r: f32| {
                        let step = |x: f32| {
                            let t = x.clamp(0.0, 1.0);
                            t * t * (3.0 - 2.0 * t)
                        };
                        let soft = (0.1 * wf).max(1.0);
                        let near = if inner > 0.0 { step((r - inner) / soft) } else { 1.0 };
                        if outer > 0.0 { near * (1.0 - step((r - outer) / soft)) } else { near }
                    };
                    let zoom = num("shakeZoom", 0.0, 0.0, 100.0) / 100.0 * e * (unit(hash2(fr, 3, seed)) - 0.5) * 2.0;
                    let tilt = (fin(p.f("shakeTilt"), 0.0) % 360.0) as f32 / 360.0 * e * (unit(hash2(fr, 4, seed)) - 0.5) * 2.0;
                    let wl = (amount * 1.5 / freq).max(4.0);
                    let phase = pr * rate;
                    let diag = ((w * w + h * h) as f32).sqrt();
                    // Distort's noise displacement is smooth (its waves are at least 4 px), so it
                    // is worked out every 4 px and interpolated between.
                    let (gw, gh) = (w / 4 + 2, h / 4 + 2);
                    let field: Vec<[f32; 2]> = if style == 9 {
                        let tall = (wl * hr).max(4.0);
                        par::map(gw * gh, |k| {
                            let (x, y) = ((k % gw) as f32 * 4.0, (k / gw) as f32 * 4.0);
                            [noise.fbm(x / wl, y / tall, 0.3, 3.0, 0.5), noise.fbm(x / wl, y / tall, 7.7, 3.0, 0.5)]
                        })
                    } else {
                        Vec::new()
                    };
                    let field_at = |x: f32, y: f32| -> [f32; 2] {
                        let (fx, fy) = ((x / 4.0).min((gw - 1) as f32 - 1e-3), (y / 4.0).min((gh - 1) as f32 - 1e-3));
                        let (ix, iy) = (fx as usize, fy as usize);
                        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                        let g = |a: usize, b: usize| field.get(b * gw + a).copied().unwrap_or([0.0; 2]);
                        let (p00, p10, p01, p11) = (g(ix, iy), g(ix + 1, iy), g(ix, iy + 1), g(ix + 1, iy + 1));
                        [0, 1].map(|c| (p00[c] * (1.0 - tx) + p10[c] * tx) * (1.0 - ty) + (p01[c] * (1.0 - tx) + p11[c] * tx) * ty)
                    };
                    // Cells of the block styles: `across` wide, `across × Height` tall.
                    let cells = |across: f32| (across.max(1.0), (across * hr).max(1.0));
                    let mut o = vec![[0.0f32; 4]; w * h];
                    par::rows(&mut o, w, |y0, band| {
                        for (i, px) in band.iter_mut().enumerate() {
                            let (x, y) = ((i % w) as f32 + 0.5, (y0 + i / w) as f32 + 0.5);
                            let (dx, dy) = (x - cx, y - cy);
                            let q = match style {
                                6 => {
                                    // Displaced along Angle, waving across it.
                                    let d = e * amount * 0.5 * sin_turns((y * acs - x * asn) / wl + phase);
                                    [x + d * wave[0], y + d * wave[1]]
                                }
                                7 => {
                                    let r = (dx * dx + dy * dy).sqrt();
                                    let turn = e * 0.6 * (amount / (60.0 * s)) * (1.0 - (r / (diag * 0.6)).min(1.0)).powi(2) + vortex_rotate;
                                    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                                    [cx + dx * cs - dy * sn, cy + dx * sn + dy * cs]
                                }
                                8 => {
                                    let ry = dy / hr.max(0.01);
                                    let r = (dx * dx + ry * ry).sqrt().max(1e-3);
                                    let k = e * amount * 0.3 * sin_turns(r / wl - phase * 2.0) / r * ring(r);
                                    [x + dx * k, y + dy * k]
                                }
                                9 => {
                                    let [a, b] = field_at(x, y);
                                    let (a, b) = (a * e * amount, b * e * amount);
                                    [x + a * acs - b * asn, y + a * asn + b * acs]
                                }
                                10 => {
                                    let mut acc = [0.0f32; 4];
                                    for k in 0..taps {
                                        let back = 1.0 - smear.min(2.0) * k as f32 / taps as f32;
                                        let (ox, oy) = (shake[0] * back, shake[1] * back);
                                        // The camera also pushes in and out and tilts about Center.
                                        let (x, y) = if zoom == 0.0 && tilt == 0.0 {
                                            (x, y)
                                        } else {
                                            let (sn, cs) = (sin_turns(tilt * back), sin_turns(tilt * back + 0.25));
                                            let near = 1.0 / (1.0 + zoom * back).max(0.05);
                                            (cx + (dx * cs - dy * sn) * near, cy + (dx * sn + dy * cs) * near)
                                        };
                                        let mut v = at(x + ox, y + oy);
                                        if split > 0.0 {
                                            let r = at(x + ox * (1.0 + split), y + oy * (1.0 + split));
                                            let b = at(x + ox * (1.0 - split), y + oy * (1.0 - split));
                                            v = [r[0], v[1], b[2], v[3].max(r[3]).max(b[3])];
                                        }
                                        for c in 0..4 {
                                            acc[c] += v[c];
                                        }
                                    }
                                    *px = acc.map(|v| v / taps as f32);
                                    continue;
                                }
                                11 => {
                                    // Bubbles: each Amount-size cell swells like a lens.
                                    let (cw, ch) = cells((amount / freq).max(4.0));
                                    let (gx, gy) = ((x / cw).floor(), (y / ch).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32, seed);
                                    let (bx, by) = ((gx + 0.5) * cw, (gy + 0.5) * ch);
                                    let r = 0.35 + 0.15 * unit(hh);
                                    let d = (((x - bx) / cw).powi(2) + ((y - by) / ch).powi(2)).sqrt() / r;
                                    if d < 1.0 {
                                        let k = 1.0 - e * 0.8 * (1.0 - d * d);
                                        [bx + (x - bx) * k, by + (y - by) * k]
                                    } else {
                                        [x, y]
                                    }
                                }
                                13 => {
                                    // Digital damage: blocks jump and tear, more and more of them;
                                    // some also invert, pixelate, split their colours or flare.
                                    let (bw, bh) = cells((amount * 0.5 / freq).max(4.0));
                                    let (gx, gy) = ((x / (bw * 2.0)).floor(), (y / bh).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32 ^ fr, seed);
                                    if unit(hh) >= e {
                                        *px = at(x, y);
                                        continue;
                                    }
                                    if flow > 0.0 && unit(hash32(hh ^ 0xf10)) < flow {
                                        // Flow: the block drawn out from its left edge.
                                        *px = at(x - (x - gx * bw * 2.0) * 0.9 * jump, y);
                                        continue;
                                    }
                                    let (mut qx, mut qy) = (x + (unit(hash32(hh)) - 0.5) * 4.0 * bw * jump, y + (unit(hash32(hh ^ 7)) - 0.5) * bh * jump);
                                    let glitch = hash32(hh ^ 99);
                                    let kind = glitch % 4;
                                    if unit(glitch) >= extras || !kinds[kind as usize] {
                                        [qx, qy]
                                    } else {
                                        if kind == 1 {
                                            let step = (bh / 3.0).max(2.0);
                                            (qx, qy) = (((qx / step).floor() + 0.5) * step, ((qy / step).floor() + 0.5) * step);
                                        }
                                        let mut v = at(qx, qy);
                                        if kind == 0 {
                                            v = [(v[3] - v[0]).max(0.0), (v[3] - v[1]).max(0.0), (v[3] - v[2]).max(0.0), v[3]];
                                        } else if kind == 2 {
                                            v[0] = at(qx + bw * 0.25, qy)[0];
                                            v[2] = at(qx - bw * 0.25, qy)[2];
                                        } else if kind == 3 {
                                            let n = unit(hash2((i % w) as u32, (y0 + i / w) as u32 ^ fr, seed)) * v[3];
                                            v = [v[0] * 1.6 + n * 0.3, v[1] * 1.6 + n * 0.3, v[2] * 1.6 + n * 0.3, v[3]];
                                        }
                                        *px = v;
                                        continue;
                                    }
                                }
                                14 => {
                                    // Pixel mosh: each block smears along its own direction,
                                    // further as it goes.
                                    let (bw, bh) = cells((amount / freq).max(8.0));
                                    let (gx, gy) = ((x / bw).floor(), (y / bh).floor());
                                    let hh = hash2(gx as i32 as u32, gy as i32 as u32, seed);
                                    let a = unit(hh) * std::f32::consts::TAU;
                                    let len = e * e * amount * 3.0 * (0.3 + unit(hash32(hh)));
                                    let k = ((x - gx * bw) / bw + (y - gy * bh) / bh) / 2.0;
                                    [x - a.cos() * len * k, y - a.sin() * len * k]
                                }
                                16 => {
                                    let hh = hash2((i % w) as u32, (y0 + i / w) as u32, seed ^ 0xd1ff);
                                    let r = e * amount * unit(hash32(hh)).sqrt();
                                    let a = unit(hh);
                                    let (ox, oy) = (r * sin_turns(a + 0.25), r * sin_turns(a) * hr);
                                    [x + ox * acs - oy * asn, y + ox * asn + oy * acs]
                                }
                                _ => [x, y],
                            };
                            *px = at(q[0], q[1]);
                        }
                    });
                    o
                }
            };
            par::each(frame.pixels, |i, px| *px = out[i].map(|v| if v.is_finite() { v * op } else { 0.0 }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
