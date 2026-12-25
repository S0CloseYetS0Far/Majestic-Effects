//! # M_PointGradient
//!
//! A smooth gradient between up to six coloured points (*Point N On*, *Color N*, *Point N*).
//! Each pixel mixes the colours by inverse distance (Shepard interpolation): point `k` weighs
//! `1 / (d_k / size_k)^(2q)`, so every colour is exact at its own point and blends towards the
//! others in between. *Size N* % makes a point reach further. *Softness* sets `q`: 100 % gives
//! wide, soft blends (q = 1), 0 % nearly flat regions with narrow transitions (q = 5).
//! Dithered against banding like M_ColorRamp; *Composite* and *Opacity* lay it over the layer.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fill::{Composite, LSB_8, MODES, combine, composite, tpdf};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, checkbox, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS};

macro_rules! pt {
    ($on:expr, $c:expr, $p:expr, $n:literal, $def_on:expr, $col:expr, $pos:expr) => {
        [
            checkbox($on, concat!("Point ", $n, " On"), $def_on),
            color($c, concat!("Color ", $n), $col),
            point($p, concat!("Point ", $n), $pos),
            slider(concat!("size", $n), concat!("Size ", $n, " %"), 100.0, 1.0, 1000.0, 10.0, 300.0, 0),
        ]
    };
}

const P1: [ParamDef; 4] = pt!("on1", "color1", "point1", "1", true, [1.0, 0.15, 0.1, 1.0], [0.05, 0.1]);
const P2: [ParamDef; 4] = pt!("on2", "color2", "point2", "2", true, [0.1, 0.8, 0.3, 1.0], [0.05, 0.9]);
const P3: [ParamDef; 4] = pt!("on3", "color3", "point3", "3", true, [0.15, 0.25, 1.0, 1.0], [0.95, 0.9]);
const P4: [ParamDef; 4] = pt!("on4", "color4", "point4", "4", false, [1.0, 1.0, 1.0, 1.0], [0.95, 0.1]);
const P5: [ParamDef; 4] = pt!("on5", "color5", "point5", "5", false, [1.0, 0.9, 0.1, 1.0], [0.5, 0.5]);
const P6: [ParamDef; 4] = pt!("on6", "color6", "point6", "6", false, [0.1, 0.9, 1.0, 1.0], [0.5, 0.05]);

pub const PARAMS: &[ParamDef] = &[
    P1[0], P1[1], P1[2], P1[3], P2[0], P2[1], P2[2], P2[3], P3[0], P3[1], P3[2], P3[3],
    P4[0], P4[1], P4[2], P4[3], P5[0], P5[1], P5[2], P5[3], P6[0], P6[1], P6[2], P6[3],
    slider("softness", "Softness %", 75.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("dither", "Dither", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("composite", "Composite", MODES, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Each point's share of Softness.
    slider("soft1", "Softness 1 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("soft2", "Softness 2 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("soft3", "Softness 3 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("soft4", "Softness 4 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("soft5", "Softness 5 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("soft6", "Softness 6 %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
    slider("brightness", "Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("saturation", "Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("bgBrightness", "Background Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.pointgradient",
    name: "M_PointGradient",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "A smooth gradient between up to six coloured points, with softness and size per point, dithered, over the layer or alone.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// One point: position, 1 / size², colour.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub x: f32,
    pub y: f32,
    pub inv_s2: f32,
    pub c: [f32; 4],
    /// The falloff exponent (1–5).
    pub q: u32,
}

/// The blended colour at (`x`, `y`), each point falling off by its own exponent.
#[inline(always)]
pub fn at(stops: &[Stop], x: f32, y: f32) -> [f32; 4] {
    blend(stops, x, y, |s| s.q)
}

#[inline(always)]
fn blend(stops: &[Stop], x: f32, y: f32, q: impl Fn(&Stop) -> u32) -> [f32; 4] {
    let (mut acc, mut sum) = ([0.0f32; 4], 0.0f32);
    for s in stops {
        let (dx, dy) = (x - s.x, y - s.y);
        let r2 = (dx * dx + dy * dy) * s.inv_s2;
        if r2 < 1e-6 {
            return s.c;
        }
        let mut d = r2;
        for _ in 1..q(s) {
            d *= r2;
        }
        let w = 1.0 / d;
        for k in 0..4 {
            acc[k] += s.c[k] * w;
        }
        sum += w;
    }
    if sum > 0.0 { acc.map(|v| v / sum) } else { [0.0; 4] }
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let opacity = (p.f("opacity") / 100.0) as f32;
    if !(opacity > 0.0) {
        return Ok(());
    }
    // Sizes relative to the frame diagonal, so the look keeps at any resolution.
    let diag = ((w * w + h * h) as f32).sqrt();
    let num = |id: &str, fb: f64, lo: f64, hi: f64| {
        let v = p.f(id);
        if v.is_finite() { v.clamp(lo, hi) } else { fb }
    };
    let soft = num("softness", 75.0, 0.0, 100.0);
    let gain = (num("brightness", 100.0, 0.0, 1000.0) / 100.0) as f32;
    let sat = (num("saturation", 100.0, 0.0, 800.0) / 100.0) as f32;
    let under = (num("bgBrightness", 100.0, 0.0, 1000.0) / 100.0) as f32;
    let mut stops = vec![];
    for k in 1..=6 {
        if !p.b(&format!("on{k}")) {
            continue;
        }
        let pt = p.point(&format!("point{k}"), [w as f64, h as f64]);
        let sz = p.f(&format!("size{k}"));
        let sz = if sz.is_finite() { (sz.clamp(1.0, 1000.0) / 100.0) as f32 } else { 1.0 };
        let s = sz * diag * 0.25;
        if pt.iter().all(|v| v.is_finite()) {
            let own = (soft * num(&format!("soft{k}"), 100.0, 0.0, 400.0) / 100.0).min(100.0);
            let q = 1 + ((100.0 - own) / 25.0).round() as u32;
            let mut c = p.color(&format!("color{k}"));
            if gain != 1.0 || sat != 1.0 {
                // Grading the points grades the whole gradient.
                let l = majestic_core::color::luma([c[0], c[1], c[2]]);
                for v in c.iter_mut().take(3) {
                    *v = ((l + (*v - l) * sat) * gain).max(0.0);
                }
            }
            stops.push(Stop { x: pt[0] as f32, y: pt[1] as f32, inv_s2: 1.0 / (s * s), c, q });
        }
    }
    if stops.is_empty() {
        return Ok(());
    }
    let dither = (p.f("dither").clamp(0.0, 400.0) / 100.0) as f32 * LSB_8;
    let mode = p.e("composite").min(MODES.len() - 1);
    // The usual case: every point falls off alike and no newer mode is on.
    let q = stops.first().map_or(1, |s| s.q);
    let plain = mode < 5 && under == 1.0 && stops.iter().all(|s| s.q == q);
    let how = Composite::from_index(mode);
    let dithered = |mut g: [f32; 4], x: usize, y: usize| {
        if dither > 0.0 {
            let n = tpdf(x as u32, y as u32, 0x51ed_270b) * dither;
            for v in g.iter_mut().take(3) {
                *v += n;
            }
        }
        g
    };
    if plain {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (x, y) = (i % w, y0 + i / w);
                let g = dithered(blend(&stops, x as f32 + 0.5, y as f32 + 0.5, |_| q), x, y);
                *o = composite(*o, g, how, opacity);
            }
        });
    } else {
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                let (x, y) = (i % w, y0 + i / w);
                let g = dithered(at(&stops, x as f32 + 0.5, y as f32 + 0.5), x, y);
                *o = combine(*o, g, mode, opacity, under);
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::Image;
    use majestic_core::params::{flat_len, manifest_json, validate, with};

    fn run(set: &[(&str, &[f64])]) -> Image {
        let mut img = Image::new(100, 50);
        let flat = with(PARAMS, [100.0, 50.0], set);
        let mut frame = Frame { width: 100, height: 50, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        img
    }

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_PointGradient");
        // Six points of 8 values and 4 more, then 9 newer controls.
        assert_eq!(flat_len(PARAMS), 6 * (1 + 4 + 2 + 1) + 4 + 9);
    }

    #[test]
    fn colours_are_exact_at_their_points_and_blend_between() {
        let set: &[(&str, &[f64])] = &[("point1", &[10.5, 25.5]), ("point2", &[89.5, 25.5]), ("on3", &[0.0]), ("dither", &[0.0])];
        let o = run(set);
        let (a, b, mid) = (o.data[25 * 100 + 10], o.data[25 * 100 + 89], o.data[25 * 100 + 50]);
        assert!((a[0] - 1.0).abs() < 1e-4 && (b[1] - 0.8).abs() < 1e-4, "{a:?} {b:?}");
        assert!(mid[0] > 0.3 && mid[1] > 0.3, "{mid:?}");
        // Softness 0: nearly flat regions, the middle of each side almost pure.
        let hard = run(&[set, &[("softness", &[0.0])]].concat());
        assert!(hard.data[25 * 100 + 30][0] > 0.95, "{:?}", hard.data[25 * 100 + 30]);
        assert!(run(&[set, &[("softness", &[100.0])]].concat()).data[25 * 100 + 40][0] < 0.9);
    }

    #[test]
    fn softness_per_point_grading_and_modes() {
        let set: &[(&str, &[f64])] = &[("point1", &[10.5, 25.5]), ("point2", &[89.5, 25.5]), ("on3", &[0.0]), ("dither", &[0.0])];
        let go = |extra: &[(&str, &[f64])]| run(&[set, extra].concat());
        // A harder first point holds more of its side.
        assert!(go(&[("soft1", &[0.0])]).data[25 * 100 + 30] != go(&[]).data[25 * 100 + 30]);
        assert!((go(&[("brightness", &[50.0])]).data[25 * 100 + 10][0] - 0.5).abs() < 1e-4);
        let grey = go(&[("saturation", &[0.0])]).data[25 * 100 + 10];
        assert!((grey[0] - grey[1]).abs() < 1e-5);
        assert_eq!(MODES.len(), 7);
        for d in PARAMS {
            for v in [f64::NAN, 1e300, -1e300] {
                let n = flat_len(std::slice::from_ref(d));
                run(&[(d.id, &[v, v, v, v][..n])]);
            }
        }
    }
}
