//! # M_Grunge
//!
//! Dirt laid over the picture in *Dirt Color*, multiplied in at *Amount*:
//!
//! * **Stains**: blotches from thresholded fractal noise *Scale* px across (worked out on a
//!   coarse grid, as they are smooth);
//! * **Speckles**: scattered specks (a hash per pixel above a density threshold);
//! * **Scratches**: thin straight scratches at random angles;
//! * **Edges**: darker, dirtier frame edges, broken up by the stain noise.
//!
//! * **Hairs**: curled dark hairs.
//!
//! Speckles can be bigger than a pixel, scratches fainter; *Second Color* comes into the dirt in
//! patches (*Second Color %*); the dirt can be blurred, lit as raised bumps (*Emboss*), made to
//! blink or shake, and laid over with *Combine* (Multiply, Screen, Add, Overlay, Normal) or
//! shown alone.
//!
//! *Animate* gives new dirt on every frame (otherwise it stays put). Seeded, so renders repeat.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::{Gradient, hash2, hash32, unit};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const PARAMS: &[ParamDef] = &[
    slider("amount", "Amount %", 70.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("stains", "Stains %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("speckles", "Speckles %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scratches", "Scratches", 12.0, 0.0, 200.0, 0.0, 60.0, 0),
    slider("edges", "Edges %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("scale", "Scale", 180.0, 4.0, 5000.0, 20.0, 800.0, 1),
    color("dirt", "Dirt Color", [0.18, 0.13, 0.08, 1.0]),
    checkbox("animate", "Animate", false),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("speckleSize", "Speckle Size", 1.0, 1.0, 100.0, 1.0, 20.0, 1),
    slider("scratchOpacity", "Scratch Opacity %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("hairs", "Hairs", 0.0, 0.0, 500.0, 0.0, 60.0, 0),
    color("dirt2", "Second Color", [0.1, 0.0, 0.0, 1.0]),
    slider("dirt2Amount", "Second Color %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("blurDirt", "Blur Dirt", 0.0, 0.0, 200.0, 0.0, 20.0, 1),
    slider("emboss", "Emboss %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("blink", "Blink %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("blinkSpeed", "Blink Speed (per s)", 6.0, 0.0, 120.0, 0.0, 30.0, 1),
    slider("shake", "Shake", 0.0, 0.0, 1000.0, 0.0, 60.0, 1),
    slider("shakeRate", "Shake Rate (per s)", 24.0, 0.0, 120.0, 0.0, 60.0, 1),
    popup(
        "combine",
        "Combine",
        &["Multiply", "Screen", "Add", "Overlay", "Normal", "Dirt Only", "Difference", "Subtract", "Hard Light", "Soft Light", "Color Dodge", "Color Burn", "Darken", "Lighten", "Exclusion", "Linear Burn", "Linear Light"],
        0,
    ),
    angle("embossAngle", "Emboss Light Angle", 135.0),
    slider("background", "Background Brightness %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("edgeWidth", "Edge Width %", 100.0, 0.0, 800.0, 0.0, 400.0, 0),
    checkbox("invertEdges", "Invert Edges", false),
    slider("stainOpacity", "Stain Opacity %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("shakeX", "Shake Across %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("shakeY", "Shake Down %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blinkTogether", "Blink Together %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // Added in 1.24.
    slider("edgeHeight", "Edge Frame Height %", 100.0, 10.0, 1000.0, 25.0, 200.0, 0),
    slider("edgeShiftX", "Edge Frame Shift X", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    slider("edgeShiftY", "Edge Frame Shift Y", 0.0, -100_000.0, 100_000.0, -500.0, 500.0, 1),
    slider("blurAcross", "Blur Dirt Across %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("blurDown", "Blur Dirt Down %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.grunge",
    name: "M_Grunge",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Grunge dirt: stains, speckles, scratches and dirty edges in a dirt colour, still or changing every frame.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The later *Combine* modes: picture `u` with dirt colour `d`, both straight.
fn blend(mode: usize, u: f32, d: f32) -> f32 {
    let hard = |u: f32, d: f32| if d < 0.5 { 2.0 * u * d } else { 1.0 - 2.0 * (1.0 - u) * (1.0 - d) };
    let o = match mode {
        6 => (u - d).abs(),
        7 => u - d,
        8 => hard(u, d),
        9 => u * u * (1.0 - 2.0 * d) + 2.0 * u * d,
        10 => u / (1.0 - d).max(1e-3),
        11 => 1.0 - (1.0 - u) / d.max(1e-3),
        12 => u.min(d),
        13 => u.max(d),
        14 => u + d - 2.0 * u * d,
        15 => u + d - 1.0,
        _ => u + 2.0 * d - 1.0,
    };
    o.clamp(0.0, 1.0)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let amount = (fin(p.f("amount"), 70.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || amount <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let pct = |id: &str, fb: f64| (fin(p.f(id), fb).clamp(0.0, 100.0) / 100.0) as f32;
    let (stains, speck, edges) = (pct("stains", 60.0), pct("speckles", 40.0), pct("edges", 50.0));
    let scale = (fin(p.f("scale"), 180.0).max(4.0) as f32 * s).max(1.0);
    let dirt = p.color("dirt");
    let fr = if p.b("animate") { (fin(time, 0.0) * 24.0).floor() as i64 as u32 } else { 0 };
    let seed = hash2(fr, 0x6e, fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let g = Gradient::new(seed);
    let (wf, hf) = (w as f32, h as f32);
    // Stain value (0–1, smooth) on the coarse grid.
    let stain = majestic_core::fill::coarse_field(w, h, majestic_core::fill::grid_step(scale / 8.0), |x, y| {
        let n = g.fbm(x / scale, y / scale, 0.0, 5.0, 0.55) * 1.6;
        [(n - (1.0 - stains * 1.4)).clamp(0.0, 1.0), 0.5 + n * 0.5, 0.0, 0.0]
    });
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let speck_size = (num("speckleSize", 1.0, 1.0, 100.0) * s).max(1.0);
    let scr_op = num("scratchOpacity", 100.0, 0.0, 300.0) / 100.0;
    let edge_w = 0.12 * num("edgeWidth", 100.0, 0.0, 800.0) / 100.0;
    let invert_edges = p.b("invertEdges");
    // The frame the edge dirt follows: half its width and height, and its middle.
    let tall = num("edgeHeight", 100.0, 10.0, 1000.0) / 100.0;
    let middle = [wf / 2.0 + num("edgeShiftX", 0.0, -1e5, 1e5) * s, hf / 2.0 + num("edgeShiftY", 0.0, -1e5, 1e5) * s];
    let moved = tall != 1.0 || middle != [wf / 2.0, hf / 2.0];
    let stain_op = num("stainOpacity", 100.0, 0.0, 300.0) / 100.0;
    let mut k = vec![0.0f32; w * h];
    // One-pixel specks go in with the stains; bigger ones are added after.
    let small = if speck_size > 1.0 { 0.0 } else { speck * 0.01 };
    majestic_core::par::each(&mut k, |i, o| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let st = stain.get(i).copied().unwrap_or([0.0; 4]);
        let sp = if unit(hash2(i as u32, 0x5b, seed)) < small { 0.8 } else { 0.0 };
        let ex = if moved {
            ((0.5 - (x - middle[0]).abs() / wf).min(0.5 * tall - (y - middle[1]).abs() / hf)).max(0.0)
        } else {
            (x.min(wf - x) / wf).min(y.min(hf - y) / hf)
        };
        let near = if edge_w > 0.0 { ((edge_w - ex) / edge_w).clamp(0.0, 1.0) } else { 0.0 };
        // Inverted, the dirt gathers in the middle and leaves the edges clean.
        let edge = if invert_edges { 1.0 - near } else { near } * edges * (0.6 + 0.6 * st[1]).min(1.0);
        *o = st[0] * 0.8 * stain_op + sp + edge;
    });
    if speck_size > 1.0 && speck > 0.0 {
        majestic_core::par::each(&mut k, |i, o| {
            // One round speck at most per cell of the speck's size, as dense as the small ones.
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let (cx, cy) = ((x / speck_size).floor(), (y / speck_size).floor());
            let hh = hash2(cx as u32, (cy as u32).wrapping_add(0x8000), seed ^ 0x5b);
            if unit(hh) < speck * 0.01 {
                let d = (x - (cx + 0.5) * speck_size).hypot(y - (cy + 0.5) * speck_size);
                *o += (speck_size / 2.0 + 0.5 - d).clamp(0.0, 1.0) * 0.8;
            }
        });
    }
    let n_scr = fin(p.f("scratches"), 12.0).clamp(0.0, 200.0) as u32;
    for i in 0..n_scr {
        let hh = hash2(i, 0x5c, seed);
        let (x0, y0) = (unit(hh) * wf, unit(hash32(hh)) * hf);
        let a = unit(hash32(hh ^ 1)) * std::f32::consts::PI;
        let len = (0.1 + 0.4 * unit(hash32(hh ^ 2))) * wf.max(hf);
        let strength = (0.3 + 0.5 * unit(hash32(hh ^ 3))) * scr_op;
        let steps = len.ceil() as usize;
        for st in 0..steps {
            let (x, y) = (x0 + a.cos() * st as f32, y0 + a.sin() * st as f32);
            if x >= 0.0
                && y >= 0.0
                && (x as usize) < w
                && (y as usize) < h
                && let Some(o) = k.get_mut(y as usize * w + x as usize)
            {
                *o += strength;
            }
        }
    }
    // Hairs: short curves that wander.
    let n_hair = num("hairs", 0.0, 0.0, 500.0) as u32;
    for i in 0..n_hair {
        let hh = hash2(i, 0x4a17, seed);
        let (mut x, mut y) = (unit(hh) * wf, unit(hash32(hh)) * hf);
        let mut a = unit(hash32(hh ^ 1)) * std::f32::consts::TAU;
        let bend = (unit(hash32(hh ^ 2)) - 0.5) * 0.12 / s;
        let steps = ((20.0 + 60.0 * unit(hash32(hh ^ 3))) * s) as usize;
        for _ in 0..steps.min(20_000) {
            a += bend;
            (x, y) = (x + a.cos(), y + a.sin());
            if x >= 0.0
                && y >= 0.0
                && (x as usize) < w
                && (y as usize) < h
                && let Some(o) = k.get_mut(y as usize * w + x as usize)
            {
                *o = o.max(0.85);
            }
        }
    }
    let soft = num("blurDirt", 0.0, 0.0, 200.0) * s;
    if soft > 0.05 {
        let [across, down] = ["blurAcross", "blurDown"].map(|id| f64::from(soft * num(id, 100.0, 0.0, 1000.0) / 100.0));
        majestic_core::blur::gaussian1(&mut k, w, h, across, down);
    }
    let blink = num("blink", 0.0, 0.0, 100.0) / 100.0;
    let mut amount = amount;
    if blink > 0.0 {
        let n = (fin(time, 0.0) * fin(p.f("blinkSpeed"), 6.0).clamp(0.0, 120.0)).floor() as i64 as u32;
        let together = num("blinkTogether", 100.0, 0.0, 100.0) / 100.0;
        let all = unit(hash2(n, 0xb11c, seed));
        if together >= 1.0 {
            amount *= 1.0 - blink * all;
        } else {
            // Each patch of the stain size also blinks on its own.
            let cell = scale.max(8.0);
            majestic_core::par::each(&mut k, |i, o| {
                let (x, y) = (((i % w) as f32 / cell) as u32, ((i / w) as f32 / cell) as u32);
                let own = unit(hash2(hash2(x, y, seed), n, 0xb11d));
                *o *= 1.0 - blink * (own + (all - own) * together);
            });
        }
    }
    let shake = num("shake", 0.0, 0.0, 1000.0) * s;
    let (mut mx, mut my) = (0usize, 0usize);
    if shake > 0.0 {
        let n = (fin(time, 0.0) * fin(p.f("shakeRate"), 24.0).clamp(0.0, 120.0)).floor() as i64 as u32;
        let at = |salt: u32, size: usize| (((unit(hash2(n, salt, seed)) - 0.5) * 2.0 * shake).round() as i64).rem_euclid(size as i64) as usize;
        let part = |id: &str| num(id, 100.0, 0.0, 1000.0) / 100.0;
        let scaled = |v: usize, size: usize, k: f32| {
            let v = if v > size / 2 { v as f32 - size as f32 } else { v as f32 };
            ((v * k).round() as i64).rem_euclid(size as i64) as usize
        };
        (mx, my) = (scaled(at(0x51, w), w, part("shakeX")), scaled(at(0x52, h), h, part("shakeY")));
    }
    let emboss = num("emboss", 0.0, 0.0, 400.0) / 100.0;
    let dirt2 = p.color("dirt2");
    let second = num("dirt2Amount", 0.0, 0.0, 100.0) / 100.0;
    let combine = p.e("combine");
    let back = num("background", 100.0, 0.0, 400.0) / 100.0;
    let lamp = num("embossAngle", 135.0, -1e6, 1e6).to_radians();
    // Two pixels away, or one in a preview (whose slopes are steeper the smaller it is).
    let away = if frame.scale < 1.0 { 1.414 } else { 2.828 };
    let emboss = emboss * if frame.scale < 0.5 { frame.scale.max(0.0) as f32 * 2.0 } else { 1.0 };
    let (lx, ly) = ((lamp.cos() * away).round() as isize, (-lamp.sin() * away).round() as isize);
    if back != 1.0 {
        majestic_core::par::each(frame.pixels, |_, px| {
            for v in px.iter_mut().take(3) {
                *v *= back;
            }
        });
    }
    if combine == 0 && second == 0.0 && emboss == 0.0 && mx == 0 && my == 0 {
        majestic_core::par::each(frame.pixels, |i, px| {
            let t = (k[i] * amount).clamp(0.0, 1.0);
            for c in 0..3 {
                // Multiply by a mix of white and the dirt colour (premultiplied stays valid).
                px[c] *= 1.0 - t + t * dirt[c];
            }
        });
        return Ok(());
    }
    // The dirt under pixel (x, y), moved by the shake.
    let dirt_at = |x: usize, y: usize| k.get((y + my) % h * w + (x + mx) % w).copied().unwrap_or(0.0);
    majestic_core::par::each(frame.pixels, |i, px| {
        let (x, y) = (i % w, i / w);
        let kk = dirt_at(x, y);
        let t = (kk * amount).clamp(0.0, 1.0);
        let mut col = dirt;
        if second > 0.0 {
            let j = (y + my) % h * w + (x + mx) % w;
            let u = (second * 2.0 * stain.get(j).map_or(0.0, |v| v[1])).clamp(0.0, 1.0);
            for c in 0..3 {
                col[c] += (dirt2[c] - col[c]) * u;
            }
        }
        // Raised bumps lit from the top left.
        let light = if emboss > 0.0 { (dirt_at(x, y) - dirt_at(x.saturating_add_signed(lx).min(w - 1), y.saturating_add_signed(ly).min(h - 1))) * emboss * amount } else { 0.0 };
        let a = px[3];
        for c in 0..3 {
            let (v, d) = (px[c], col[c]);
            let out = match combine {
                1 => v + t * d * (a - v).max(0.0),
                2 => v + t * d * a,
                3 => {
                    let u = if a > 1e-6 { v / a } else { 0.0 };
                    let o = if u < 0.5 { 2.0 * u * d } else { 1.0 - 2.0 * (1.0 - u) * (1.0 - d) };
                    v + (o * a - v) * t
                }
                4 => v + (d * a - v) * t,
                5 => (1.0 - t + t * d) * a,
                6.. => {
                    let u = if a > 1e-6 { v / a } else { 0.0 };
                    v + (blend(combine, u, d) * a - v) * t
                }
                // Multiply by a mix of white and the dirt colour (premultiplied stays valid).
                _ => v * (1.0 - t + t * d),
            };
            px[c] = (out + light * a).max(0.0);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
