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

use majestic_core::fill::{COMPOSITE_OPTIONS, Composite, LSB_8, composite, tpdf};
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
    popup("composite", "Composite", COMPOSITE_OPTIONS, 0),
    slider("opacity", "Opacity", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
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
}

/// The blended colour at (`x`, `y`) with exponent `q` (1–5).
#[inline(always)]
pub fn at(stops: &[Stop], x: f32, y: f32, q: u32) -> [f32; 4] {
    let (mut acc, mut sum) = ([0.0f32; 4], 0.0f32);
    for s in stops {
        let (dx, dy) = (x - s.x, y - s.y);
        let r2 = (dx * dx + dy * dy) * s.inv_s2;
        if r2 < 1e-6 {
            return s.c;
        }
        let mut d = r2;
        for _ in 1..q {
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
            stops.push(Stop { x: pt[0] as f32, y: pt[1] as f32, inv_s2: 1.0 / (s * s), c: p.color(&format!("color{k}")) });
        }
    }
    if stops.is_empty() {
        return Ok(());
    }
    let soft = p.f("softness");
    let soft = if soft.is_finite() { soft.clamp(0.0, 100.0) } else { 75.0 };
    let q = 1 + ((100.0 - soft) / 25.0).round() as u32;
    let dither = (p.f("dither").clamp(0.0, 400.0) / 100.0) as f32 * LSB_8;
    let mode = Composite::from_index(p.e("composite"));
    majestic_core::par::rows(frame.pixels, w, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let mut g = at(&stops, x as f32 + 0.5, y as f32 + 0.5, q);
            if dither > 0.0 {
                let n = tpdf(x as u32, y as u32, 0x51ed_270b) * dither;
                for v in g.iter_mut().take(3) {
                    *v += n;
                }
            }
            *o = composite(*o, g, mode, opacity);
        }
    });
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
        assert_eq!(flat_len(PARAMS), 6 * (1 + 4 + 2 + 1) + 4);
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
}
