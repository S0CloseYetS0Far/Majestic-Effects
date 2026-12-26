//! # M_Feedback
//!
//! Video feedback, the look of a camera pointed at its own monitor: earlier frames come back
//! again and again, each time zoomed, turned and fainter, tunnelling into (or out of) the
//! picture. Native helper only: it reads the layer at other times.
//!
//! Echo `k` (1 … *Echoes*) is the frame *Echo Step* × k frames earlier, transformed k times:
//! scaled by *Zoom* % per echo and turned by *Rotation* per echo about *Center*, its hue turned
//! by *Hue Shift* per echo, and weighted *Decay*^k. The echoes are added, screened or put
//! behind the current frame. (A true feedback loop would feed each output back in; this builds
//! the same tunnel from the source frames, so every frame can be rendered on its own.)
//!
//! Also per echo: *Shift X/Y*, an *Echo Color* tint, *Color Zoom Spread* (red and blue zoomed
//! apart), *Blur* and *Diffuse* (random scatter). The current frame has its own colour and
//! opacity, *Wrap* tiles or reflects what lies past the edges, and *Blend* also offers Average,
//! Maximum, In Front and Minimum.
//!
//! (1.20.0) Each echo can also be warped, k times over for echo k, so the tunnel melts as it
//! goes: *Bubble* px of drifting noise displacement (*Bubble Size*, *Bubble Speed*), and
//! *Distort* px along the brightness slope of a *Distort Layer* (a lens image, smoothed by
//! *Distort Smoothness*).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, layer, point, popup, slider};
use majestic_core::sample::{WRAPS, Wrap};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, par};

pub const PARAMS: &[ParamDef] = &[
    slider("echoes", "Echoes", 8.0, 1.0, 24.0, 1.0, 16.0, 0),
    slider("step", "Echo Step (frames)", 1.0, 0.0, 30.0, 0.0, 10.0, 0),
    slider("zoom", "Zoom % (per echo)", 105.0, 10.0, 300.0, 50.0, 150.0, 1),
    angle("rotation", "Rotation (per echo)", 3.0),
    point("center", "Center", [0.5, 0.5]),
    slider("decay", "Decay %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    angle("hue", "Hue Shift (per echo)", 0.0),
    popup("blend", "Blend", &["Behind", "Add", "Screen", "Average", "Maximum", "In Front", "Minimum"], 3),
    // 1.20.0: warps per echo.
    slider("bubble", "Bubble (per echo)", 0.0, 0.0, 500.0, 0.0, 40.0, 1),
    slider("bubbleSize", "Bubble Size", 80.0, 4.0, 5000.0, 10.0, 400.0, 1),
    slider("bubbleSpeed", "Bubble Speed", 0.5, 0.0, 20.0, 0.0, 3.0, 2),
    layer("distortLayer", "Distort Layer"),
    slider("distort", "Distort (per echo)", 10.0, -500.0, 500.0, -60.0, 60.0, 1),
    slider("distortSmooth", "Distort Smoothness", 6.0, 0.5, 200.0, 0.5, 40.0, 1),
    // Added after 1.20.0.
    slider("shiftX", "Shift X (per echo)", 0.0, -10_000.0, 10_000.0, -200.0, 200.0, 1),
    slider("shiftY", "Shift Y (per echo)", 0.0, -10_000.0, 10_000.0, -200.0, 200.0, 1),
    slider("colorZoom", "Color Zoom Spread % (per echo)", 0.0, -50.0, 50.0, -10.0, 10.0, 2),
    color("prevColor", "Echo Color (per echo)", [1.0, 1.0, 1.0, 1.0]),
    color("newColor", "New Frame Color", [1.0, 1.0, 1.0, 1.0]),
    slider("newOpacity", "New Frame Opacity %", 100.0, 0.0, 1000.0, 0.0, 100.0, 0),
    slider("blur", "Blur (per echo)", 0.0, 0.0, 500.0, 0.0, 20.0, 1),
    slider("diffuse", "Diffuse (per echo)", 0.0, 0.0, 500.0, 0.0, 20.0, 1),
    slider("amountX", "Blur and Diffuse X %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("amountY", "Blur and Diffuse Y %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    popup("wrap", "Wrap", WRAPS, 0),
    slider("bubbleShiftX", "Bubble Shift Speed X", 0.0, -5000.0, 5000.0, -300.0, 300.0, 1),
    slider("bubbleShiftY", "Bubble Shift Speed Y", 0.0, -5000.0, 5000.0, -300.0, 300.0, 1),
    slider("bubbleSizeX", "Bubble Size X %", 100.0, 5.0, 2000.0, 25.0, 400.0, 0),
    slider("bubbleOctaves", "Bubble Octaves", 3.0, 1.0, 8.0, 1.0, 8.0, 0),
    slider("bubbleSeed", "Bubble Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    angle("distortRotate", "Rotate Distort", 0.0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.feedback",
    name: "M_Feedback",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Video feedback tunnels: earlier frames echoed again and again, zoomed, turned, fading and hue-shifted. Native helper only.",
    params: PARAMS,
};

fn hue_matrix(theta: f32) -> [[f32; 3]; 3] {
    let (s, c) = theta.sin_cos();
    let k = (1.0 - c) / 3.0;
    let q = s / 3f32.sqrt();
    [[c + k, k - q, k + q], [k + q, c + k, k - q], [k - q, k + q, c + k]]
}

/// Echoes added in one pass over the sums.
const BATCH: usize = 4;

/// Tiles are this many pixels wide and high.
const TILE: usize = 64;

/// One earlier frame, ready to be added.
struct Echo {
    img: Image,
    /// Its size against the frame's (wide blurs are done on a smaller copy).
    small: f32,
    k: f32,
    rot: (f32, f32),
    inv: f32,
    apart: Option<[f32; 2]>,
    hue: Option<[[f32; 3]; 3]>,
    gain: [f32; 4],
}

/// What every echo shares.
struct Ctx<'a> {
    w: usize,
    h: usize,
    c: [f32; 2],
    shift: [f32; 2],
    wrap: Wrap,
    blend: usize,
    warp: Option<&'a [[f32; 2]]>,
    scatter: [f32; 2],
}

/// The picture at `(x, y)`, read straight from the frame (no padded copy): transparent outside,
/// or with the edge pixels repeated.
#[inline(always)]
fn sample(img: &Image, x: f32, y: f32, repeat: bool) -> Px {
    let (w, h) = (img.width, img.height);
    let (mut u, mut v) = (x - 0.5, y - 0.5);
    if repeat {
        u = majestic_core::fast::clamp(u, 0.0, (w - 1) as f32);
        v = majestic_core::fast::clamp(v, 0.0, (h - 1) as f32);
    }
    if u >= 0.0 && v >= 0.0 && u < (w - 1) as f32 && v < (h - 1) as f32 {
        let (x0, y0) = (u as usize, v as usize);
        let (tx, ty) = (u - x0 as f32, v - y0 as f32);
        let i = y0 * w + x0;
        if let (Some([a, b]), Some([c, d])) = (img.data.get(i..i + 2), img.data.get(i + w..i + w + 2)) {
            return [0, 1, 2, 3].map(|j| {
                let top = a[j] + (b[j] - a[j]) * tx;
                top + (c[j] + (d[j] - c[j]) * tx - top) * ty
            });
        }
    }
    majestic_core::sample::bilinear(img, f64::from(u) + 0.5, f64::from(v) + 0.5)
}

/// One weighted echo pixel into the sums. `B` is the blend mode: Maximum and Minimum keep one
/// echo's value, In Front stacks nearest first, the others add.
#[inline(always)]
fn mix<const B: usize>(o: &mut Px, v: Px) {
    use majestic_core::fast;
    match B {
        4 => *o = [0, 1, 2, 3].map(|j| fast::max(o[j], v[j])),
        6 => *o = [0, 1, 2, 3].map(|j| fast::min(o[j], v[j])),
        5 => {
            let under = fast::max(1.0 - o[3], 0.0);
            *o = [0, 1, 2, 3].map(|j| o[j] + v[j] * under);
        }
        3 => *o = [0, 1, 2, 3].map(|j| o[j] + v[j]),
        _ => *o = [o[0] + v[0], o[1] + v[1], o[2] + v[2], fast::max(o[3], v[3])],
    }
}

/// The columns `x` of `0..w` where `at + x·step` lies in `lo..hi`, a little on the safe side.
fn span(at: f64, step: f64, lo: f64, hi: f64, w: usize) -> (usize, usize) {
    let (lo, hi) = (lo + 0.01, hi - 0.01);
    if lo >= hi {
        return (0, 0); // a picture one pixel wide or high has no inside
    }
    if step.abs() < 1e-9 {
        return if at >= lo && at < hi { (0, w) } else { (0, 0) };
    }
    let (a, b) = ((lo - at) / step, (hi - at) / step);
    let (a, b) = (a.min(b).ceil().clamp(0.0, w as f64), a.max(b).floor().clamp(0.0, w as f64));
    if a < b { (a as usize, b as usize) } else { (0, 0) }
}

impl Ctx<'_> {
    /// The echo's pixels for row `y` from column `x0`, scaled by a further `apart`, when it is
    /// only moved, turned and scaled: the read runs along a straight line, so where it stays
    /// inside the picture is known beforehand.
    fn line(&self, e: &Echo, apart: f32, x0: usize, y: usize, out: &mut [Px]) {
        let ((sn, cs), [cx, cy], k) = (e.rot, self.c, e.k);
        let (iw, ih) = (e.img.width, e.img.height);
        let small = f64::from(e.small);
        let (dx0, dy) = (f64::from(x0 as f32 + 0.5 - cx - self.shift[0] * k), f64::from(y as f32 + 0.5 - cy - self.shift[1] * k));
        let (sn, cs, inv) = (f64::from(sn), f64::from(cs), f64::from(e.inv * apart));
        // Read position (pixel corners at whole numbers) at column x0, and its step.
        let (qx, qy) = ((f64::from(cx) + (dx0 * cs + dy * sn) * inv) * small, (f64::from(cy) + (dy * cs - dx0 * sn) * inv) * small);
        let (sx, sy) = (cs * inv * small, -sn * inv * small);
        let (ax, bx) = span(qx - 0.5, sx, 0.0, iw as f64 - 1.0, out.len());
        let (ay, by) = span(qy - 0.5, sy, 0.0, ih as f64 - 1.0, out.len());
        let (from, to) = (ax.max(ay), bx.min(by));
        let (from, to) = if from < to { (from, to) } else { (0, 0) };
        let edge = |x: usize| self.sample(e, ((qx + x as f64 * sx) / small) as f32, ((qy + x as f64 * sy) / small) as f32);
        // Inside: bilinear reads along the line, in 32.32 fixed point.
        const ONE: f64 = 4_294_967_296.0;
        let fix = |v: f64| (v * ONE) as i64;
        let (mut u, mut v, su, sv) = (fix(qx - 0.5 + from as f64 * sx), fix(qy - 0.5 + from as f64 * sy), fix(sx), fix(sy));
        for (x, o) in out.iter_mut().enumerate() {
            if x < from || x >= to {
                *o = edge(x);
                continue;
            }
            let i = (v >> 32) as usize * iw + (u >> 32) as usize;
            let (tx, ty) = ((u as u32 >> 8) as f32 * (1.0 / 16_777_216.0), (v as u32 >> 8) as f32 * (1.0 / 16_777_216.0));
            if let (Some([a, b]), Some([c, d])) = (e.img.data.get(i..i + 2), e.img.data.get(i + iw..i + iw + 2)) {
                *o = [0, 1, 2, 3].map(|j| {
                    let top = a[j] + (b[j] - a[j]) * tx;
                    top + (c[j] + (d[j] - c[j]) * tx - top) * ty
                });
            }
            u += su;
            v += sv;
        }
    }

    /// The echo's pixels for row `y` from column `x0`, pushed about by the warp and the scatter.
    fn warped(&self, e: &Echo, apart: f32, x0: usize, y: usize, out: &mut [Px]) {
        use majestic_core::noise::{hash2, hash32, unit};
        let ((sn, cs), [cx, cy], k) = (e.rot, self.c, e.k);
        let dy = y as f32 + 0.5 - cy - self.shift[1] * k;
        let scatter = [self.scatter[0] * k, self.scatter[1] * k];
        let inv = e.inv * apart;
        for (x, o) in (x0..).zip(out.iter_mut()) {
            let dx = x as f32 + 0.5 - cx - self.shift[0] * k;
            // Output point back to the echo: unturn, unscale.
            let (rx, ry) = ((dx * cs + dy * sn) * inv, (-dx * sn + dy * cs) * inv);
            let i = y * self.w + x;
            let (mut wx, mut wy) = self.warp.and_then(|f| f.get(i)).map_or((0.0, 0.0), |d| (d[0] * k, d[1] * k));
            if scatter != [0.0; 2] {
                let hh = hash2(i as u32, k as u32, 0xd1f);
                wx += (unit(hh) - 0.5) * 2.0 * scatter[0];
                wy += (unit(hash32(hh)) - 0.5) * 2.0 * scatter[1];
            }
            *o = self.sample(e, cx + rx + wx, cy + ry + wy);
        }
    }

    /// The echo at a point of the frame, wrapped if asked for.
    #[inline(always)]
    fn sample(&self, e: &Echo, x: f32, y: f32) -> Px {
        let repeat = self.wrap != Wrap::No;
        let (x, y) = if repeat { (self.wrap.fold(x, self.w as f32), self.wrap.fold(y, self.h as f32)) } else { (x, y) };
        sample(&e.img, x * e.small, y * e.small, repeat)
    }

    /// Adds `echoes` to the sums.
    fn add(&self, acc: &mut [Px], echoes: &[Echo]) {
        match self.blend {
            3 => self.add_as::<3>(acc, echoes),
            4 => self.add_as::<4>(acc, echoes),
            5 => self.add_as::<5>(acc, echoes),
            6 => self.add_as::<6>(acc, echoes),
            _ => self.add_as::<0>(acc, echoes),
        }
    }

    fn add_as<const B: usize>(&self, acc: &mut [Px], echoes: &[Echo]) {
        if echoes.is_empty() {
            return;
        }
        let w = self.w;
        let straight = self.warp.is_none() && self.scatter == [0.0; 2];
        // Tile by tile: a turned echo is read across many of its rows, and only a small piece of
        // it stays in the processor's cache.
        par::rows(acc, w, |y0, band| {
            let (mut echo, mut red, mut blue) = ([[0.0f32; 4]; TILE], [[0.0f32; 4]; TILE], [[0.0f32; 4]; TILE]);
            for (block, rows) in band.chunks_mut(w * TILE).enumerate() {
                for (x0, e) in (0..w).step_by(TILE).flat_map(|x0| echoes.iter().map(move |e| (x0, e))) {
                    for (row, line) in rows.chunks_exact_mut(w).enumerate() {
                        let y = y0 + block * TILE + row;
                        let out = &mut line[x0..(x0 + TILE).min(w)];
                        let n = out.len();
                        let read = |apart: f32, buf: &mut [Px]| if straight { self.line(e, apart, x0, y, buf) } else { self.warped(e, apart, x0, y, buf) };
                        read(1.0, &mut echo[..n]);
                        if let Some(apart) = e.apart {
                            read(apart[0], &mut red[..n]);
                            read(apart[1], &mut blue[..n]);
                            for ((q, r), b) in echo.iter_mut().zip(&red).zip(&blue) {
                                *q = [r[0], q[1], b[2], (r[3] + q[3] + b[3]) / 3.0];
                            }
                        }
                        if let Some(m) = &e.hue {
                            for q in &mut echo {
                                let c = [0, 1, 2].map(|j| m[j][0] * q[0] + m[j][1] * q[1] + m[j][2] * q[2]);
                                *q = [c[0], c[1], c[2], q[3]];
                            }
                        }
                        for (o, q) in out.iter_mut().zip(&echo) {
                            let light = |j: usize| majestic_core::fast::max(q[j], 0.0) * e.gain[j];
                            mix::<B>(o, [light(0), light(1), light(2), q[3] * e.gain[3]]);
                        }
                    }
                }
            }
        });
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64, host: &mut dyn TimeHost) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let echoes = fin(p.f("echoes"), 8.0).clamp(1.0, 24.0) as usize;
    let keep = (fin(p.f("decay"), 40.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || keep <= 0.0 || !time.is_finite() {
        return Ok(());
    }
    let fps = fin(host.frame_rate(), 30.0).clamp(1.0, 1000.0);
    let step = fin(p.f("step"), 1.0).clamp(0.0, 30.0).round();
    let zoom = (fin(p.f("zoom"), 105.0).clamp(10.0, 300.0) / 100.0) as f32;
    let rot = (fin(p.f("rotation"), 3.0) as f32).to_radians();
    let hue = (fin(p.f("hue"), 0.0) as f32).to_radians();
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let n = w * h;
    let sc = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    // The per-echo warp field (px per echo), from bubble noise and a distort layer.
    let mut warp: Option<Vec<[f32; 2]>> = None;
    let bubble = (fin(p.f("bubble"), 0.0).clamp(0.0, 500.0) * sc) as f32;
    if bubble > 0.0 {
        let size = (fin(p.f("bubbleSize"), 80.0).clamp(4.0, 5000.0) * sc) as f32;
        let z = (time * fin(p.f("bubbleSpeed"), 0.5)) as f32;
        let seed = fin(p.f("bubbleSeed"), 0.0).clamp(0.0, 1e9) as u32;
        let g1 = majestic_core::noise::Gradient::new(0xb0b1 ^ seed.wrapping_mul(0x9e37));
        let g2 = majestic_core::noise::Gradient::new(0xb0b2 ^ seed.wrapping_mul(0x9e37));
        let octaves = fin(p.f("bubbleOctaves"), 3.0).clamp(1.0, 8.0).round() as f32;
        let wide = size * (fin(p.f("bubbleSizeX"), 100.0).clamp(5.0, 2000.0) / 100.0) as f32;
        let slide = ["bubbleShiftX", "bubbleShiftY"].map(|id| (fin(p.f(id), 0.0).clamp(-5000.0, 5000.0) * time) as f32 * sc as f32);
        let f = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(size.min(wide) / 2.0), |x, y| {
            let (u, v) = ((x - slide[0]) / wide, (y - slide[1]) / size);
            [g1.fbm(u, v, z, octaves, 0.5) * 2.0 * bubble, g2.fbm(u, v, z, octaves, 0.5) * 2.0 * bubble, 0.0, 0.0]
        });
        warp = Some(par::map(f.len(), |i| [f[i][0], f[i][1]]));
    }
    if p.layer("distortLayer").is_some()
        && let Some(lens) = host.layer_at("distortLayer", time).filter(|v| v.len() == n) {
            let amt = (fin(p.f("distort"), 10.0).clamp(-500.0, 500.0) * sc) as f32;
            let sm = fin(p.f("distortSmooth"), 6.0).clamp(0.5, 200.0) * sc;
            let mut l = Image::new(w, h);
            par::each(&mut l.data, |i, o| {
                let q = lens[i];
                let v = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2];
                *o = [v, 0.0, 0.0, 0.0];
            });
            majestic_core::blur::gaussian(&mut l, sm, sm);
            let gain = (sm * 2.5) as f32 * amt;
            let wf = warp.get_or_insert_with(|| vec![[0.0; 2]; n]);
            let (rs, rc) = (fin(p.f("distortRotate"), 0.0) as f32).to_radians().sin_cos();
            par::each(wf, |i, o| {
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                let gx = (l.get(x + 1, y)[0] - l.get(x - 1, y)[0]) * 0.5;
                let gy = (l.get(x, y + 1)[0] - l.get(x, y - 1)[0]) * 0.5;
                o[0] += (gx * rc - gy * rs) * gain;
                o[1] += (gx * rs + gy * rc) * gain;
            });
        }
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi);
    let shift = [num("shiftX", 0.0, -10_000.0, 10_000.0) as f32 * sc as f32, num("shiftY", 0.0, -10_000.0, 10_000.0) as f32 * sc as f32];
    let spread = (num("colorZoom", 0.0, -50.0, 50.0) / 100.0) as f32;
    let tint = p.color("prevColor");
    let new_color = p.color("newColor");
    let new_opacity = (num("newOpacity", 100.0, 0.0, 1000.0) / 100.0) as f32;
    let xy = [num("amountX", 100.0, 0.0, 1000.0) / 100.0, num("amountY", 100.0, 0.0, 1000.0) / 100.0];
    let blur = num("blur", 0.0, 0.0, 500.0) * sc;
    let diffuse = (num("diffuse", 0.0, 0.0, 500.0) * sc) as f32;
    let wrap = Wrap::from_index(p.e("wrap"));
    let blend = p.e("blend");
    let mut acc = vec![if blend == 6 { [f32::MAX; 4] } else { [0.0f32; 4] }; n];
    let mut wt = 1.0f32;
    let mut total = 0.0f32;
    let mut got = false;
    // A few echoes at a time: one pass over the sums, and never many frames held.
    let mut batch: Vec<Echo> = Vec::with_capacity(BATCH);
    let ctx = Ctx { w, h, c: [cx, cy], shift, wrap, blend, warp: warp.as_deref(), scatter: [diffuse * xy[0] as f32, diffuse * xy[1] as f32] };
    let echoes = (1..=echoes).scan(1.0f32, |v, _| { *v *= keep; (*v >= 1e-3).then_some(()) }).count();
    let mut echo = |i: usize, src_px: Option<Vec<Px>>| {
        let k = i + 1;
        wt *= keep;
        let Some(src_px) = src_px.filter(|v| v.len() == n) else { return true };
        got = true;
        total += wt;
        let mut img = Image { width: w, height: h, data: src_px };
        let mut small = 1.0f32;
        if blur > 0.0 && (xy[0] > 0.0 || xy[1] > 0.0) {
            let (mut sx, mut sy) = (blur * k as f64 * xy[0], blur * k as f64 * xy[1]);
            // A wide blur is smooth: do it, and read it, on a smaller copy.
            let level = ((sx.min(sy) / 3.0).max(1.0).log2() as u32).min(3);
            if level > 0 && w.min(h) >> level > 1 {
                img = majestic_core::pyramid::down_levels(&img, level);
                small = 1.0 / (1u32 << level) as f32;
                (sx, sy) = (sx * f64::from(small), sy * f64::from(small));
            }
            majestic_core::blur::gaussian(&mut img, sx, sy);
        }
        let s = zoom.powi(k as i32);
        let col = [0, 1, 2].map(|j| tint[j].max(0.0).powi(k as i32) * wt);
        batch.push(Echo {
            img,
            small,
            k: k as f32,
            rot: (rot * k as f32).sin_cos(),
            inv: 1.0 / s.max(1e-4),
            // Red and blue zoomed apart, green as it is.
            apart: (spread != 0.0).then(|| [(1.0 + spread).powi(k as i32), (1.0 - spread).powi(k as i32)].map(|v| 1.0 / v.max(1e-4))),
            hue: (hue != 0.0).then(|| hue_matrix(hue * k as f32)),
            gain: [col[0], col[1], col[2], wt],
        });
        if batch.len() == BATCH {
            ctx.add(&mut acc, &batch);
            batch.clear();
        }
        true
    };
    if step == 0.0 {
        for i in 0..echoes {
            echo(i, Some(par::to_vec(frame.pixels)));
        }
    } else {
        let times: Vec<f64> = (1..=echoes).map(|k| time - k as f64 * step / fps).collect();
        host.frames(&times, &mut echo);
    }
    ctx.add(&mut acc, &batch);
    if !got {
        return Ok(());
    }
    par::each(frame.pixels, |i, px| {
        let (mut o, e) = (*px, acc[i]);
        for j in 0..3 {
            o[j] *= new_color[j].max(0.0) * new_opacity;
        }
        o[3] = (o[3] * new_opacity).min(1.0);
        let v: Px = match blend {
            1 => [o[0] + e[0], o[1] + e[1], o[2] + e[2], o[3].max(e[3])],
            2 => [0, 1, 2, 3].map(|j| o[j] + e[j] - o[j] * e[j].min(1.0)),
            3 => [0, 1, 2, 3].map(|j| (o[j] + e[j]) / (1.0 + total)),
            4 => [0, 1, 2, 3].map(|j| o[j].max(e[j])),
            5 => {
                let under = (1.0 - e[3]).max(0.0);
                [0, 1, 2, 3].map(|j| e[j] + o[j] * under)
            }
            6 => [0, 1, 2, 3].map(|j| o[j].min(e[j])),
            _ => {
                // Behind: the echoes (clamped to valid coverage) under the current frame.
                let ea = e[3].min(1.0);
                let scale = if e[3] > 1.0 { 1.0 / e[3] } else { 1.0 };
                let k = 1.0 - o[3];
                [o[0] + e[0] * scale * k, o[1] + e[1] * scale * k, o[2] + e[2] * scale * k, o[3] + ea * k]
            }
        };
        *px = v.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 });
    });
    Ok(())
}

#[cfg(test)]
mod tests;
