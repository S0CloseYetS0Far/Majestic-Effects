//! # M_ToneMap
//!
//! Replaces each pixel's colour by a colour picked by its brightness: a gradient map.
//!
//! * **Monochrome**: black → *Color 2* → white (a tinted black-and-white picture).
//! * **Duotone**: *Color 1* (darks) → *Color 2* (lights).
//! * **Tritone**: *Color 1* → *Color 2* (mid-tones) → *Color 3*.
//! * **Quadtone**: *Color 1* → *Color 2* → *Color 3* → *Color 4*, evenly spaced.
//! * **Pseudo Color**: a spectrum, blue (dark) through cyan, green and yellow to red (light),
//!   the false-colour look of heat and density maps.
//! * **Multitone**: *Color 1* … *Color 8*, each placed at its own brightness (*Color N At*);
//!   *Band Softness* 100 % blends smoothly between neighbours, 0 % makes hard bands (posterized
//!   colour steps).
//!
//! Brightness is Rec. 709 luma of the straight colour, clamped to 0–1, then shaped by
//! **Balance** (a gamma: positive pushes more of the picture towards the light colours) and
//! **Contrast** (an S-curve about the middle). Before that: the brightness can be measured
//! with other red, green and blue weights, scaled by *Brightness*, turned round (*Invert*) and
//! *Threshold* picks which level lands in the middle. *Band Softness* hardens the steps of any
//! mode but Pseudo Color, which has *Repeats* (the spectrum several times over) and *Hue
//! Shift*. *Keep Source Color* puts some of the original colour back over the mapped one.
//! The map itself is a 1024-entry table, so each
//! pixel costs one look-up. *Mix* blends with the original; alpha is kept.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::color::luma;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, join, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const TONES: &[&str] = &["Monochrome", "Duotone", "Tritone", "Quadtone", "Pseudo Color", "Multitone"];

const OWN: &[ParamDef] = &[
    popup("tones", "Tones", TONES, 1),
    color("color1", "Color 1 (Darks)", [0.04, 0.05, 0.22, 1.0]),
    color("color2", "Color 2", [0.95, 0.5, 0.18, 1.0]),
    color("color3", "Color 3", [1.0, 0.86, 0.55, 1.0]),
    color("color4", "Color 4 (Quadtone Lights)", [1.0, 1.0, 0.95, 1.0]),
    slider("balance", "Balance", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("contrast", "Contrast", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Multitone (1.19.0): four more colours and where each of the eight sits (the defaults
    // run dark blue, orange, peach, light yellow, cream, white).
    color("color5", "Color 5", [0.98, 0.62, 0.45, 1.0]),
    color("color6", "Color 6", [0.95, 0.78, 0.7, 1.0]),
    color("color7", "Color 7", [0.98, 0.92, 0.85, 1.0]),
    color("color8", "Color 8", [1.0, 1.0, 1.0, 1.0]),
    slider("at1", "Color 1 At %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at2", "Color 2 At %", 25.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at3", "Color 3 At %", 45.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at4", "Color 4 At %", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at5", "Color 5 At %", 35.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at6", "Color 6 At %", 60.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at7", "Color 7 At %", 80.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("at8", "Color 8 At %", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("softness", "Band Softness %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("invert", "Invert Brightness", false),
    slider("threshold", "Threshold %", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("weightR", "Red Weight %", 21.26, -100.0, 200.0, 0.0, 100.0, 2),
    slider("weightG", "Green Weight %", 71.52, -100.0, 200.0, 0.0, 100.0, 2),
    slider("weightB", "Blue Weight %", 7.22, -100.0, 200.0, 0.0, 100.0, 2),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("cycles", "Pseudo Color Repeats", 1.0, 0.1, 50.0, 0.5, 8.0, 2),
    angle("hueShift", "Pseudo Color Hue Shift", 0.0),
    slider("keepColor", "Keep Source Color %", 0.0, -200.0, 400.0, 0.0, 100.0, 0),
    slider("soft12", "Softness Color 1 to 2 %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("soft23", "Softness Color 2 to 3 %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("soft34", "Softness Color 3 to 4 %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("triAt2", "Tritone: Color 2 At %", 50.0, 0.0, 100.0, 0.0, 100.0, 1),
    slider("quadAt2", "Quadtone: Color 2 At %", 33.33, 0.0, 100.0, 0.0, 100.0, 2),
    slider("quadAt3", "Quadtone: Color 3 At %", 66.67, 0.0, 100.0, 0.0, 100.0, 2),
    checkbox("use2", "Multitone: Use Color 2", true),
    checkbox("use3", "Multitone: Use Color 3", true),
    checkbox("use4", "Multitone: Use Color 4", true),
    checkbox("use5", "Multitone: Use Color 5", true),
    checkbox("use6", "Multitone: Use Color 6", true),
    checkbox("use7", "Multitone: Use Color 7", true),
    slider("bySource", "Pseudo Color: Shade By Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() }>(&[OWN, FILTER]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.tonemap",
    name: "M_ToneMap",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Gradient map by brightness: monochrome tint, duotone, tritone, quadtone or pseudo colour, with balance and contrast.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The colour stops (evenly spaced from dark to light) of a tone mode.
pub fn stops(mode: usize, c: [[f32; 3]; 4]) -> Vec<[f32; 3]> {
    match mode {
        0 => vec![[0.0; 3], c[1], [1.0; 3]],
        2 => vec![c[0], c[1], c[2]],
        3 => c.to_vec(),
        4 => vec![[0.0, 0.0, 0.6], [0.0, 0.45, 1.0], [0.0, 0.85, 0.75], [0.15, 0.9, 0.1], [1.0, 0.9, 0.0], [1.0, 0.45, 0.0], [0.9, 0.0, 0.0]],
        _ => vec![c[0], c[1]],
    }
}

/// The colour at `t` (0–1) along evenly spaced stops.
pub fn along(stops: &[[f32; 3]], t: f32) -> [f32; 3] {
    let n = stops.len();
    if n == 0 {
        return [0.0; 3];
    }
    if n == 1 {
        return stops[0];
    }
    let x = t.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (x as usize).min(n - 2);
    let f = x - i as f32;
    let (a, b) = (stops[i], stops[i + 1]);
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f)
}

/// Brightness 0–1 shaped by balance (gamma `2^(−balance/50)`) and contrast (a blend towards
/// smoothstep, or away from it for negative values).
pub fn shape(l: f32, balance: f32, contrast: f32) -> f32 {
    let mut t = l.clamp(0.0, 1.0);
    if balance != 0.0 {
        t = t.powf((-balance / 50.0).exp2());
    }
    if contrast != 0.0 {
        let s = t * t * (3.0 - 2.0 * t);
        t = (t + (s - t) * contrast * 2.0).clamp(0.0, 1.0);
    }
    t
}

/// The colour at `t` among `stops` placed at their own positions (any order), blended across
/// each gap with `soft` (1 linear, 0 a hard step at the gap's middle).
pub fn placed(stops: &[(f32, [f32; 3])], t: f32, soft: f32) -> [f32; 3] {
    placed_each(stops, t, |_| soft)
}

/// [`placed`] with its own softness for each gap (counted from the darkest).
fn placed_each(stops: &[(f32, [f32; 3])], t: f32, soft: impl Fn(usize) -> f32) -> [f32; 3] {
    let mut s: Vec<(f32, [f32; 3])> = stops.to_vec();
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (Some(first), Some(last)) = (s.first().copied(), s.last().copied()) else { return [0.0; 3] };
    if t <= first.0 {
        return first.1;
    }
    if t >= last.0 {
        return last.1;
    }
    for (gap, w) in s.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let f = if b.0 - a.0 > 1e-6 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            let f = ((f - 0.5) / soft(gap).max(1e-3) + 0.5).clamp(0.0, 1.0);
            return [0, 1, 2].map(|k| a.1[k] + (b.1[k] - a.1[k]) * f);
        }
    }
    last.1
}

const N: usize = 1024;

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    if frame.width.saturating_mul(frame.height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let col = |id: &str| {
        let c = p.color(id);
        [c[0], c[1], c[2]]
    };
    let st = stops(p.e("tones"), [col("color1"), col("color2"), col("color3"), col("color4")]);
    let fin = |v: f64| if v.is_finite() { v.clamp(-100.0, 100.0) as f32 } else { 0.0 };
    let (bal, con) = (fin(p.f("balance")), fin(p.f("contrast")) / 100.0);
    let num = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        (if v.is_finite() { v.clamp(lo, hi) } else { fb }) as f32
    };
    let soft = num("softness", 100.0, 0.0, 100.0) / 100.0;
    let mode = p.e("tones");
    // Softness per gap (Tritone, Quadtone) and where their middle colours sit.
    let gaps = ["soft12", "soft23", "soft34"].map(|id| soft * num(id, 100.0, 0.0, 100.0) / 100.0);
    let mids = match mode {
        2 => vec![0.0, num("triAt2", 50.0, 0.0, 100.0) / 100.0, 1.0],
        3 => vec![0.0, num("quadAt2", 33.33, 0.0, 100.0) / 100.0, num("quadAt3", 66.67, 0.0, 100.0) / 100.0, 1.0],
        _ => vec![0.0, 1.0],
    };
    let moved = match mode {
        2 => mids[1] != 0.5,
        3 => (mids[1] - 0.3333).abs() > 1e-4 || (mids[2] - 0.6667).abs() > 1e-4,
        _ => false,
    };
    let each_gap = mode < 4 && mode > 0 && (moved || gaps.iter().take(st.len() - 1).any(|g| *g != soft));
    let table: Vec<[f32; 3]> = if each_gap {
        let st: Vec<(f32, [f32; 3])> = mids.iter().copied().zip(st.iter().copied()).collect();
        (0..=N).map(|i| placed_each(&st, shape(i as f32 / N as f32, bal, con), |g| gaps[g.min(2)])).collect()
    } else if mode == 4 {
        let cycles = num("cycles", 1.0, 0.1, 50.0);
        let turn = num("hueShift", 0.0, -1e6, 1e6);
        let m = majestic_core::finish::hue_sat(f64::from(turn), 1.0);
        (0..=N)
            .map(|i| {
                let t = shape(i as f32 / N as f32, bal, con) * cycles;
                // Repeats run there and back, so the spectrum has no seam.
                let t = if cycles == 1.0 { t } else { 1.0 - (t.rem_euclid(2.0) - 1.0).abs() };
                let c = along(&st, t);
                if turn == 0.0 { c } else { m.map(|r| (r[0] * c[0] + r[1] * c[1] + r[2] * c[2]).max(0.0)) }
            })
            .collect()
    } else if mode < 4 && soft < 1.0 {
        let n = st.len();
        let st: Vec<(f32, [f32; 3])> = st.iter().enumerate().map(|(i, c)| (i as f32 / (n - 1).max(1) as f32, *c)).collect();
        (0..=N).map(|i| placed(&st, shape(i as f32 / N as f32, bal, con), soft)).collect()
    } else if mode == 5 {
        let pos = |k: usize| {
            let v = p.f(&format!("at{k}"));
            if v.is_finite() { (v.clamp(0.0, 100.0) / 100.0) as f32 } else { (k - 1) as f32 / 7.0 }
        };
        let used = |k: usize| k == 1 || k == 8 || p.b(&format!("use{k}"));
        let st: Vec<(f32, [f32; 3])> = (1..=8).filter(|&k| used(k)).map(|k| (pos(k), col(&format!("color{k}")))).collect();
        (0..=N).map(|i| placed(&st, shape(i as f32 / N as f32, bal, con), soft)).collect()
    } else {
        (0..=N).map(|i| along(&st, shape(i as f32 / N as f32, bal, con))).collect()
    };
    let weights = [num("weightR", 21.26, -100.0, 200.0), num("weightG", 71.52, -100.0, 200.0), num("weightB", 7.22, -100.0, 200.0)];
    let own = weights != [21.26, 71.52, 7.22];
    let bright = num("brightness", 100.0, 0.0, 1000.0) / 100.0;
    let invert = p.b("invert");
    let th = (num("threshold", 50.0, 0.0, 100.0) / 100.0).clamp(1e-3, 1.0 - 1e-3);
    let keep = num("keepColor", 0.0, -200.0, 400.0) / 100.0;
    let by_source = if mode == 4 { num("bySource", 0.0, 0.0, 100.0) / 100.0 } else { 0.0 };
    let plain = !own && bright == 1.0 && !invert && th == 0.5 && keep == 0.0 && by_source == 0.0;
    // Brightness before the map, when any control of it is set.
    let level = |rgb: [f32; 3], grey: f32| {
        let mut l = if own { (rgb[0] * weights[0] + rgb[1] * weights[1] + rgb[2] * weights[2]) / 100.0 } else { grey } * bright;
        if invert {
            l = 1.0 - l.clamp(0.0, 1.0);
        }
        if th != 0.5 {
            let v = l.clamp(0.0, 1.0);
            l = if v < th { 0.5 * v / th } else { 0.5 + 0.5 * (v - th) / (1.0 - th) };
        }
        l
    };
    let at = |l: f32| -> [f32; 3] {
        let x = if l.is_finite() { l.clamp(0.0, 1.0) * N as f32 } else { 0.0 };
        let i = (x as usize).min(N - 1);
        let f = x - i as f32;
        let (c0, c1) = (table[i], table[i + 1]);
        [0, 1, 2].map(|k| c0[k] + (c1[k] - c0[k]) * f)
    };
    majestic_core::par::rows(frame.pixels, frame.width, |_, band| {
        if plain {
            for px in band.iter_mut() {
                let a = px[3];
                if a <= 1e-6 {
                    continue;
                }
                let rgb = [px[0] / a, px[1] / a, px[2] / a];
                let l = luma(rgb);
                let x = if l.is_finite() { l.clamp(0.0, 1.0) * N as f32 } else { 0.0 };
                let i = (x as usize).min(N - 1);
                let f = x - i as f32;
                let (c0, c1) = (table[i], table[i + 1]);
                for k in 0..3 {
                    let m = c0[k] + (c1[k] - c0[k]) * f;
                    px[k] = (rgb[k] + (m - rgb[k]) * mix) * a;
                }
            }
            return;
        }
        for px in band.iter_mut() {
            let a = px[3];
            if a <= 1e-6 {
                continue;
            }
            let rgb = [px[0] / a, px[1] / a, px[2] / a];
            let grey = luma(rgb);
            let m = at(level(rgb, grey));
            let shade = 1.0 + (grey.clamp(0.0, 1.0) - 1.0) * by_source;
            for k in 0..3 {
                let v = (m[k] * shade + (rgb[k] - grey) * keep).max(0.0);
                px[k] = (rgb[k] + (v - rgb[k]) * mix) * a;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
