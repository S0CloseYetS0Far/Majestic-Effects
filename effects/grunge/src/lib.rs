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
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, slider};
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
    let mut k = vec![0.0f32; w * h];
    majestic_core::par::each(&mut k, |i, o| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let st = stain.get(i).copied().unwrap_or([0.0; 4]);
        let sp = if unit(hash2(i as u32, 0x5b, seed)) < speck * 0.01 { 0.8 } else { 0.0 };
        let ex = (x.min(wf - x) / wf).min(y.min(hf - y) / hf);
        let edge = ((0.12 - ex) / 0.12).clamp(0.0, 1.0) * edges * (0.6 + 0.6 * st[1]).min(1.0);
        *o = st[0] * 0.8 + sp + edge;
    });
    let n_scr = fin(p.f("scratches"), 12.0).clamp(0.0, 200.0) as u32;
    for i in 0..n_scr {
        let hh = hash2(i, 0x5c, seed);
        let (x0, y0) = (unit(hh) * wf, unit(hash32(hh)) * hf);
        let a = unit(hash32(hh ^ 1)) * std::f32::consts::PI;
        let len = (0.1 + 0.4 * unit(hash32(hh ^ 2))) * wf.max(hf);
        let strength = 0.3 + 0.5 * unit(hash32(hh ^ 3));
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
    majestic_core::par::each(frame.pixels, |i, px| {
        let kk = k[i];
        let t = (kk * amount).clamp(0.0, 1.0);
        for c in 0..3 {
            // Multiply by a mix of white and the dirt colour (premultiplied stays valid).
            px[c] *= 1.0 - t + t * dirt[c];
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
