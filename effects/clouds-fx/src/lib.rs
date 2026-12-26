//! # M_CloudsFX
//!
//! Fractal clouds (`fbm` of gradient noise, *Complexity* octaves, *Roughness*) in four styles:
//!
//! * **Multi Color**: the cloud value mapped through four colours (*Color 1–4*, dark to light).
//! * **Perspective**: clouds on a plane seen from below, receding to a horizon at *Horizon*:
//!   a point at height `y` above the horizon looks at `(x/d, 1/d)` on the plane with
//!   `d = (horizon − y)/H`, so near clouds are big and far ones small and dense; they fade into
//!   *Color 1* at the horizon. Below the horizon stays *Color 1*.
//! * **Psyko**: the clouds' positions warped by two more cloud layers, and the value wound into
//!   repeating rainbow bands: psychedelic oil-on-water swirls.
//! * **Vortex**: the clouds turned around *Center* by an angle growing towards the middle
//!   (*Twist*), a spiralling storm.
//!
//! *Evolution Speed* moves through the noise over time; *Drift* pushes the clouds sideways.
//! *Rotate*, *Relative Y Frequency* and *Drift Y* shape the noise, *Phase* cycles the colours,
//! *Color Noise* mottles them, and brightness, offset, saturation and hue grade them. Psyko has
//! its own band frequencies, Vortex a spin and a calm middle, Perspective a distance.
//!
//! Laid over the layer with the shared composite modes. Clouds are smooth down to their finest
//! octave, so they are worked out every few pixels and interpolated.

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
use majestic_core::layers;

use majestic_core::fast::sin_turns;
use majestic_core::fill::{Composite, MODES, combine, composite};
use majestic_core::finish::hue_sat;
use majestic_core::noise::Gradient;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider,
};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const STYLES: &[&str] = &["Multi Color", "Perspective", "Psyko", "Vortex"];

pub const PARAMS: &[ParamDef] = &[
    popup("style", "Style", STYLES, 0),
    slider("size", "Size", 300.0, 2.0, 20_000.0, 20.0, 1500.0, 1),
    point("center", "Center", [0.5, 0.5]),
    slider("complexity", "Complexity", 5.0, 1.0, 10.0, 1.0, 10.0, 1),
    slider("roughness", "Roughness %", 50.0, 10.0, 90.0, 10.0, 90.0, 0),
    slider("speed", "Evolution Speed", 0.1, -20.0, 20.0, -1.0, 1.0, 3),
    slider("drift", "Drift", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    slider("horizon", "Horizon %", 40.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("twist", "Twist", 1.0, -10.0, 10.0, -3.0, 3.0, 2),
    color("color1", "Color 1", [0.05, 0.08, 0.2, 1.0]),
    color("color2", "Color 2", [0.3, 0.35, 0.6, 1.0]),
    color("color3", "Color 3", [0.85, 0.6, 0.55, 1.0]),
    color("color4", "Color 4", [1.0, 0.95, 0.85, 1.0]),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("composite", "Composite", MODES, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("freqY", "Relative Y Frequency", 1.0, 0.01, 100.0, 0.1, 10.0, 2),
    angle("rotate", "Rotate", 0.0),
    slider("driftY", "Drift Y", 0.0, -5000.0, 5000.0, -200.0, 200.0, 1),
    slider("phase", "Phase", 0.0, -1000.0, 1000.0, -2.0, 2.0, 2),
    slider("phaseSpeed", "Phase Speed", 0.0, -100.0, 100.0, -2.0, 2.0, 2),
    slider("colorNoise", "Color Noise %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("bandFreq", "Rainbow Band Frequency %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    slider("freqRed", "Rainbow Red Frequency %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("freqGreen", "Rainbow Green Frequency %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("freqBlue", "Rainbow Blue Frequency %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("spin", "Vortex Spin Speed", 0.0, -3600.0, 3600.0, -180.0, 180.0, 1),
    slider("innerRadius", "Vortex Inner Radius %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("distance", "Perspective Distance %", 100.0, 1.0, 1000.0, 10.0, 400.0, 0),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("offset", "Offset Darks %", 0.0, -800.0, 200.0, -100.0, 100.0, 1),
    slider("saturation", "Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("hue", "Hue Shift", 0.0),
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    checkbox("useColor5", "Use Color 5", false),
    color("color5", "Color 5", [1.0, 1.0, 1.0, 1.0]),
    angle("swing", "Perspective Swing", 0.0),
    slider("lens", "Perspective Lens Width %", 100.0, 20.0, 300.0, 20.0, 300.0, 0),
    // Added in 1.24.
    slider("boilAmount", "Boil Amount %", 0.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("boilSpeed", "Boil Speed", 1.0, -20.0, 20.0, -4.0, 4.0, 2),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.cloudsfx",
    name: "M_CloudsFX",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Fractal clouds: four-colour, a perspective sky to a horizon, psychedelic swirls or a spiralling vortex.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Colour at `t` along two or more evenly spaced stops.
pub fn ramp(c: &[[f32; 4]], t: f32) -> [f32; 4] {
    let n = c.len().max(2) - 1;
    let x = t.clamp(0.0, 1.0) * n as f32;
    let i = (x as usize).min(n - 1);
    let f = x - i as f32;
    let at = |i: usize| c.get(i).copied().unwrap_or([0.0; 4]);
    let (a, b) = (at(i), at(i + 1));
    [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * f)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let opacity = (fin(p.f("opacity"), 100.0).clamp(0.0, 100.0) / 100.0) as f32;
    if w == 0 || h == 0 || opacity <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 {
        frame.scale
    } else {
        1.0
    };
    let size = (fin(p.f("size"), 300.0).max(2.0) * s) as f32;
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (c[0] as f32, c[1] as f32);
    let oct = fin(p.f("complexity"), 5.0).clamp(1.0, 10.0) as f32;
    let rough = (fin(p.f("roughness"), 50.0).clamp(10.0, 90.0) / 100.0) as f32;
    let t = fin(time, 0.0);
    let z = (t * fin(p.f("speed"), 0.1)) as f32;
    let drift = (t * fin(p.f("drift"), 0.0) * s) as f32 / size;
    let g = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let style = p.e("style").min(3);
    let cols = [
        p.color("color1"),
        p.color("color2"),
        p.color("color3"),
        p.color("color4"),
        p.color("color5"),
    ];
    let count = if p.b("useColor5") { 5 } else { 4 };
    let horizon = (fin(p.f("horizon"), 40.0).clamp(0.0, 100.0) / 100.0) as f32 * h as f32;
    let twist = fin(p.f("twist"), 1.0).clamp(-10.0, 10.0) as f32;
    let hf = h as f32;
    let diag = ((w * w + h * h) as f32).sqrt();
    let mode = p.e("composite").min(MODES.len() - 1);
    let num = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi) as f32;
    let freq_y = num("freqY", 1.0, 0.01, 100.0);
    let roll = num("rotate", 0.0, -1e6, 1e6) / 360.0;
    let (rsn, rcs) = (sin_turns(roll), sin_turns(roll + 0.25));
    let drift_y = (t * fin(p.f("driftY"), 0.0) * s) as f32 / size;
    let phase = (fin(p.f("phase"), 0.0).clamp(-1000.0, 1000.0) + t * fin(p.f("phaseSpeed"), 0.0).clamp(-100.0, 100.0)).fraction() as f32;
    let color_noise = num("colorNoise", 0.0, 0.0, 1000.0) / 100.0;
    let band = num("bandFreq", 100.0, 1.0, 1000.0) / 100.0;
    let rgb_freq = [("freqRed", 0.0), ("freqGreen", 1.0 / 3.0), ("freqBlue", 2.0 / 3.0)].map(|(id, o)| (num(id, 100.0, 0.0, 1000.0) / 100.0 * 3.0 * band, o));
    let spin = (t * fin(p.f("spin"), 0.0).clamp(-3600.0, 3600.0) / 360.0).fraction() as f32;
    let inner = num("innerRadius", 0.0, 0.0, 100.0) / 100.0;
    let far = num("distance", 100.0, 1.0, 1000.0) / 100.0;
    let gain = num("brightness", 100.0, 0.0, 1000.0) / 100.0;
    let lift = num("offset", 0.0, -800.0, 200.0) / 100.0;
    let sat = num("saturation", 100.0, 0.0, 800.0) / 100.0;
    let hue = num("hue", 0.0, -1e6, 1e6);
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(f64::from(hue), sat));
    let graded = gain != 1.0 || lift != 0.0 || turned.is_some();
    let under = num("bgBrightness", 100.0, 0.0, 1000.0) / 100.0;
    // Perspective's camera: turned about the upright axis, and how wide it sees.
    let swing = (num("swing", 0.0, -1e6, 1e6) / 360.0).fraction();
    let (ssn, scs) = (sin_turns(swing), sin_turns(swing + 0.25));
    let wide = num("lens", 100.0, 20.0, 300.0) / 100.0;
    // Phase cycles the colour position, mirrored so there is no seam.
    let cycle = |v: f32| {
        if phase == 0.0 {
            return v;
        }
        let u = (v + phase * 2.0).rem_euclid(2.0);
        if u > 1.0 { 2.0 - u } else { u }
    };
    let grade = |mut col: [f32; 4]| {
        if let Some(m) = &turned {
            let v = [col[0], col[1], col[2]];
            for c in 0..3 {
                col[c] = (m[c][0] * v[0] + m[c][1] * v[1] + m[c][2] * v[2]).max(0.0);
            }
        }
        if graded {
            for c in col.iter_mut().take(3) {
                *c = (*c * gain + lift * (1.0 - *c).max(0.0)).max(0.0);
            }
        }
        col
    };
    // Boiling: finer billows with their own clock, on top of the clouds.
    let boil = num("boilAmount", 0.0, 0.0, 400.0) / 100.0;
    let boil_z = (t * fin(p.f("boilSpeed"), 1.0).clamp(-20.0, 20.0)) as f32 + 31.0;
    let cloud = |u: f32, v: f32, w3: f32| {
        let mut n = g.fbm(u, v, w3, oct, rough);
        if boil > 0.0 {
            n += boil * g.fbm(u * 2.0, v * 2.0, boil_z, (oct - 1.0).max(1.0), rough);
        }
        (0.5 + n * 0.8).clamp(0.0, 1.0)
    };
    // Clouds are smooth down to their finest octave: worked out every few pixels and
    // interpolated (Perspective's far clouds get smaller, so it stays finer).
    let finest = size / 2f32.powf(oct - 1.0) * if style == 1 { 0.25 / far.max(1.0) } else { 1.0 }
        / freq_y.max(1.0)
        / if style == 2 { band.max(1.0) } else { 1.0 };
    // The pixel at (x, y); `done` is its cloud value when already worked out.
    let shade = |x: f32, y: f32, done: Option<f32>, spots: Option<[f32; 3]>| {
            // Rotate turns the whole picture about Center.
            let (x, y) = if roll == 0.0 {
                (x, y)
            } else {
                (cx + (x - cx) * rcs + (y - cy) * rsn, cy + (y - cy) * rcs - (x - cx) * rsn)
            };
            // The noise colour at cloud coordinates (`u`, `v`).
            let mottled = |u: f32, v: f32, mut col: [f32; 4]| {
                if color_noise > 0.0 {
                    let n = spots.unwrap_or_else(|| [0.0, 1.0, 2.0].map(|k| g.fbm(u + 13.1 * k, v - 8.7 * k, z + 21.0, 2.0, 0.5)));
                    for (c, n) in col.iter_mut().take(3).zip(n) {
                        *c = (*c + color_noise * n).max(0.0);
                    }
                }
                col
            };
            let value = |u: f32, v: f32| done.unwrap_or_else(|| cloud(u, v, z));
            let flat = |u: f32, v: f32| {
                let (u, v) = (u + drift, v * freq_y + drift_y);
                mottled(u, v, ramp(&cols[..count], cycle(value(u, v))))
            };
            let (u, v) = ((x - cx) / size, (y - cy) / size);
            grade(match style {
                1 => {
                    if y >= horizon {
                        cols[0]
                    } else {
                        let d = ((horizon - y) / hf).max(1e-3);
                        let (mut pu, mut pv) = ((x - cx) / size / d * 0.3 * far * wide, 1.0 / d * 0.6 * far);
                        if swing != 0.0 {
                            (pu, pv) = (pu * scs + pv * ssn, pv * scs - pu * ssn);
                        }
                        let (pu, pv) = (pu + drift, pv * freq_y + drift_y);
                        let fog = (1.0 - d * 6.0).clamp(0.0, 1.0);
                        let col = mottled(pu, pv, ramp(&cols[..count], cycle(value(pu, pv))));
                        [0, 1, 2, 3].map(|k| col[k] + (cols[0][k] - col[k]) * fog)
                    }
                }
                2 => {
                    let (u, v) = (u + drift, v * freq_y + drift_y);
                    let val = done.unwrap_or_else(|| {
                        let a = g.fbm(u, v, z + 7.0, oct.min(4.0), rough);
                        let b = g.fbm(u + 3.3, v - 1.7, z + 9.0, oct.min(4.0), rough);
                        cloud(u + 1.5 * a, v + 1.5 * b, z)
                    });
                    let sp = rgb_freq.map(|(f, o)| 0.5 + 0.5 * sin_turns(val * f + o + phase + 0.25));
                    mottled(u, v, [sp[0], sp[1], sp[2], 1.0])
                }
                3 => {
                    let (dx, dy) = (x - cx, y - cy);
                    let r = (dx * dx + dy * dy).sqrt() / (diag * 0.5);
                    let turn = twist * (1.0 - r.max(inner).min(1.0)).powi(2) + spin;
                    let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                    let (rx, ry) = (dx * cs - dy * sn, dx * sn + dy * cs);
                    flat(rx / size, ry / size)
                }
                _ => flat(u, v),
            })
    };
    let step = majestic_core::fill::grid_step(finest);
    // Detail down to the pixels: the clouds are built row by row or octave by octave (`layers`).
    // A turned Perspective has no regular grid to use.
    let field = if step == 1 && !(style == 1 && (boil > 0.0 || roll != 0.0 || swing != 0.0)) {
        // Past the frame by `margin`: the coarse grids of a warped layer read from there.
        let margin = 8;
        let (bw, bh) = (w + margin, h + margin);
        // Cloud coordinates of pixel (x, y) (Perspective: see below).
        let at = |x: usize, y: usize| {
            let (mut x, mut y) = (x as f32 + 0.5, y as f32 + 0.5);
            if roll != 0.0 {
                (x, y) = (cx + (x - cx) * rcs + (y - cy) * rsn, cy + (y - cy) * rcs - (x - cx) * rsn);
            }
            if style == 3 {
                let (dx, dy) = (x - cx, y - cy);
                let r = (dx * dx + dy * dy).sqrt() / (diag * 0.5);
                let turn = twist * (1.0 - r.max(inner).min(1.0)).powi(2) + spin;
                let (sn, cs) = (sin_turns(turn), sin_turns(turn + 0.25));
                (x, y) = (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs);
            }
            ((x - cx) / size + drift, (y - cy) / size * freq_y + drift_y)
        };
        // Size in pixels of the first octave's cells, smaller where the coordinates are bent.
        let stretch = match style {
            2 => 3.0,
            3 => 1.0 + twist.abs(),
            _ => 1.0,
        };
        let lattice = size / freq_y.max(1.0) / stretch;
        let amp = layers::weights(oct, rough);
        // The boiling billows: the clouds' coordinates twice as fine (without what Frequency Y
        // squashes under a pixel).
        let billows = |bent: &(dyn Fn(usize, usize) -> (f32, f32) + Sync)| {
            let fine = layers::weights((oct - 1.0).max(1.0), rough);
            layers::layered(w, h, &fine, [lattice / 2.0, size / freq_y.max(1.0) / 2.0], bent, |(u, v), o| layers::octave(&g, u * 2.0, v * 2.0, boil_z, o))
        };
        let mut extra = (boil > 0.0 && style != 2).then(|| billows(&at));
        let mut noise = if style == 1 {
            let line = |y: usize| {
                let y = y as f32 + 0.5;
                let d = ((horizon - y) / hf).max(1e-3);
                let x0 = (0.5 - cx) / size / d * 0.3 * far * wide + drift;
                (y < horizon).then(|| (f64::from(x0), f64::from(0.3 * far * wide / size / d), f64::from(1.0 / d * 0.6 * far * freq_y + drift_y)))
            };
            layers::rows(&g, w, h, line, z, oct, rough)
        } else if style == 0 && roll == 0.0 {
            let line = |y: usize| {
                let (u, v) = at(0, y);
                Some((f64::from(u), f64::from(1.0 / size), f64::from(v)))
            };
            layers::rows(&g, w, h, line, z, oct, rough)
        } else if style == 2 {
            // The two warp layers have at most four octaves.
            let low = layers::weights(oct.min(4.0), rough);
            let bend = |ox: f32, oy: f32, oz: f32| {
                layers::layered(bw, bh, &low, [size / freq_y.max(1.0), size], at, |(u, v), o| layers::octave(&g, u + ox, v + oy, z + oz, o))
            };
            let (a, b) = (bend(0.0, 0.0, 7.0), bend(3.3, -1.7, 9.0));
            let point = |x: usize, y: usize| {
                let (u, v) = at(x, y);
                let get = |f: &[f32]| f.get(y * bw + x).copied().unwrap_or(0.0);
                (u + 1.5 * get(&a), v + 1.5 * get(&b))
            };
            extra = (boil > 0.0).then(|| billows(&point));
            layers::layered(w, h, &amp, [lattice, size], point, |(u, v), o| layers::octave(&g, u, v, z, o))
        } else {
            layers::layered(w, h, &amp, [lattice, size], at, |(u, v), o| layers::octave(&g, u, v, z, o))
        };
        if let Some(extra) = &extra {
            majestic_core::par::each(&mut noise, |i, n| *n += boil * extra.get(i).copied().unwrap_or(0.0));
        }
        // Color Noise is smooth (two octaves): from a coarse grid too.
        let two = layers::weights(2.0, 0.5);
        let spots = (color_noise > 0.0 && style != 1).then(|| {
            [0.0f32, 1.0, 2.0].map(|k| {
                layers::layered(w, h, &two, [size / freq_y.max(1.0), size], at, |(u, v), o| layers::octave(&g, u + 13.1 * k, v - 8.7 * k, z + 21.0, o))
            })
        });
        majestic_core::par::map(w * h, |i| {
            let value = (0.5 + noise.get(i).copied().unwrap_or(0.0) * 0.8).clamp(0.0, 1.0);
            let spot = spots.as_ref().map(|s| [0, 1, 2].map(|c: usize| s.get(c).and_then(|f| f.get(i)).copied().unwrap_or(0.0)));
            shade((i % w) as f32 + 0.5, (i / w) as f32 + 0.5, Some(value), spot)
        })
    } else {
        majestic_core::fill::coarse_field(w, h, step, |x, y| shade(x, y, None, None))
    };
    if mode < 5 && under == 1.0 {
        let mode = Composite::from_index(mode);
        majestic_core::par::each(frame.pixels, |i, px| *px = composite(*px, field[i], mode, opacity));
    } else {
        majestic_core::par::each(frame.pixels, |i, px| *px = combine(*px, field[i], mode, opacity, under));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
