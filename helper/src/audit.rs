//! `--audit [tries] [M_Name …]`: mistakes that never crash. Lists the controls that change
//! nothing in any of `tries` settings, and the settings whose half-size preview looks unlike the
//! full picture (usually a distance in pixels that doesn't follow the preview's scale).

use std::panic::{AssertUnwindSafe, catch_unwind};

use majestic_core::params::{Kind as P, ParamDef, Params};
use majestic_core::time::TimeHost;
use majestic_core::{Frame, Px};

use crate::stress::{Rng, at};
use crate::{Effect, Kind};

/// The full picture's size; the preview is half of it. Both divide into [`BLOCK`]s.
const FULL: (usize, usize) = (640, 352);
const BLOCK: usize = 16;

/// The same drawing at any scale: a sky, a dark disc, bright lamps, bars, and a clear corner.
fn scene(scale: f64, t: f64) -> Vec<Px> {
    let (w, h) = size(scale);
    let move_x = t * 60.0;
    let soft = |d: f64| ((d * scale + 0.5).clamp(0.0, 1.0)) as f32;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = ((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale);
            let (u, v) = (px / FULL.0 as f64, py / FULL.1 as f64);
            let mut c = [0.25 + 0.4 * u as f32, 0.3 + 0.2 * v as f32, 0.65 - 0.4 * v as f32];
            let mut lay = |a: f32, to: [f32; 3]| c.iter_mut().zip(to).for_each(|(c, t)| *c += (t - *c) * a);
            let away = |cx: f64, cy: f64| (px - cx).hypot(py - cy);
            lay(soft(70.0 - away(230.0 + move_x, 180.0)), [0.08, 0.05, 0.12]);
            lay(soft(18.0 - away(420.0 + move_x, 90.0)), [2.5, 2.2, 1.6]);
            lay(soft(9.0 - away(120.0, 70.0)), [1.0, 0.3, 0.2]);
            for i in 0..6 {
                let d = (px - 330.0 - 40.0 * f64::from(i) - move_x).abs();
                lay(soft(10.0 - d) * soft(50.0 - (py - 240.0).abs()), [0.95, 0.9, 0.8]);
            }
            let a = 1.0 - soft(60.0 - away(600.0, 330.0));
            out.push([c[0] * a, c[1] * a, c[2] * a, a]);
        }
    }
    out
}

fn size(scale: f64) -> (usize, usize) {
    ((FULL.0 as f64 * scale) as usize, (FULL.1 as f64 * scale) as usize)
}

struct Host<'a> {
    scale: f64,
    flat: &'a [f64],
}

impl TimeHost for Host<'_> {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        Some(scene(self.scale, t))
    }
    fn layer_at(&mut self, _: &str, t: f64) -> Option<Vec<Px>> {
        // Another picture: the scene upside down.
        let mut px = scene(self.scale, t + 0.4);
        px.reverse();
        Some(px)
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        Some(self.flat.to_vec())
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 10.0))
    }
}

/// `flat` holds the points in pixels of the full picture. None when the effect refuses.
fn render(e: &Effect, flat: &[f64], scale: f64, time: f64) -> Option<Vec<Px>> {
    let params = e.def.params;
    let mut flat = flat.to_vec();
    for (i, _) in params.iter().enumerate().filter(|p| matches!(p.1.kind, P::Point { .. })) {
        let k = at(params, i);
        flat[k..k + 2].iter_mut().for_each(|v| *v *= scale);
    }
    let mut px = scene(scale, time);
    let (width, height) = size(scale);
    let mut frame = Frame { width, height, pixels: &mut px, scale };
    let p = Params::new(params, &flat);
    let done = catch_unwind(AssertUnwindSafe(|| match e.kind {
        Kind::Still(f) => f(&mut frame, &p, time),
        Kind::Time(f) => f(&mut frame, &p, time, &mut Host { scale, flat: &flat }),
    }));
    matches!(done, Ok(Ok(()))).then_some(px)
}

/// The mean of each block, limited to what a screen shows.
fn blocks(px: &[Px], scale: f64) -> Vec<Px> {
    let (w, h) = size(scale);
    let b = (BLOCK as f64 * scale) as usize;
    let (bw, bh) = (w / b, h / b);
    let mut out = vec![[0.0; 4]; bw * bh];
    for (i, p) in px.iter().enumerate() {
        let o = &mut out[(i / w / b) * bw + i % w / b];
        (0..4).for_each(|c| o[c] += p[c].clamp(0.0, 1.0) / (b * b) as f32);
    }
    out
}

/// The mean difference of the worst tenth of the blocks, in levels of 255.
fn unlike(a: &[Px], b: &[Px]) -> f32 {
    let mut d: Vec<f32> = a.iter().zip(b).map(|(a, b)| (0..4).map(|c| (a[c] - b[c]).abs()).fold(0.0, f32::max)).collect();
    d.sort_by(|a, b| b.total_cmp(a));
    let n = d.len() / 10;
    d[..n].iter().sum::<f32>() / n as f32 * 255.0
}

/// How unlike the full picture a half-size preview of these settings is.
fn preview_gap(e: &Effect, flat: &[f64]) -> f32 {
    match (render(e, flat, 1.0, 0.55), render(e, flat, 0.5, 0.55)) {
        (Some(a), Some(b)) => unlike(&blocks(&a, 1.0), &blocks(&b, 0.5)),
        (None, None) => 0.0,
        _ => 255.0,
    }
}

fn differs(a: &[Px], b: &[Px]) -> bool {
    a.iter().zip(b).any(|(a, b)| (0..4).any(|c| (a[c] - b[c]).abs() > 0.5 / 255.0))
}

/// Other values for a control than `now`.
fn others(p: &ParamDef, now: &[f64], rng: &mut Rng) -> Vec<Vec<f64>> {
    match p.kind {
        P::Slider { slider_min, slider_max, .. } => vec![vec![slider_max], vec![slider_min], vec![slider_min + (slider_max - slider_min) * rng.unit()]],
        P::Angle { .. } => vec![vec![now[0] + 37.0], vec![now[0] + 90.0]],
        P::Checkbox { .. } => vec![vec![1.0 - now[0]]],
        P::Popup { options, .. } => (0..options.len()).filter(|o| *o as f64 != now[0]).map(|o| vec![o as f64]).collect(),
        P::Point { .. } => vec![vec![now[0] * 0.5 + 60.0, now[1] * 0.6 + 20.0]],
        P::Color { .. } => vec![vec![0.9, 0.1, 0.2, 1.0], vec![0.1, 0.3, 0.9, 1.0]],
        P::Layer => vec![vec![if now[0] < 0.0 { 1.0 } else { -1.0 }]],
        P::Text { .. } => vec![],
    }
}

/// Settings within the sliders: `share` of the controls changed.
fn mixed(params: &[ParamDef], base: &[f64], share: f64, rng: &mut Rng) -> Vec<f64> {
    let mut flat = base.to_vec();
    for (i, p) in params.iter().enumerate() {
        let k = at(params, i);
        let r = k..k + p.kind.width();
        if r.is_empty() || rng.unit() > share {
            continue;
        }
        let all = others(p, &base[r.clone()], rng);
        if !all.is_empty() {
            flat[r].copy_from_slice(&all[(rng.unit() * all.len() as f64) as usize]);
        }
    }
    flat
}

fn show(v: &[f64]) -> String {
    v.iter().map(|v| format!("{}", (v * 1000.0).round() / 1000.0)).collect::<Vec<_>>().join(",")
}

pub fn audit(effects: &[Effect], tries: usize, only: &[String]) -> usize {
    std::panic::set_hook(Box::new(|_| {}));
    let mut found = 0;
    for e in effects.iter().filter(|e| only.is_empty() || only.iter().any(|n| n == e.def.name)) {
        let params = e.def.params;
        let mut base = majestic_core::params::with(params, [FULL.0 as f64, FULL.1 as f64], &[]);
        for (i, p) in params.iter().enumerate() {
            if p.id == "progress" {
                base[at(params, i)] = 45.0;
            }
            if matches!(p.kind, P::Layer) && render(e, &base, 0.5, 0.55).is_none() {
                base[at(params, i)] = 1.0;
            }
        }
        let modes = params.iter().enumerate().find_map(|(i, p)| match p.kind {
            P::Popup { options, .. } => Some((at(params, i), options.len())),
            _ => None,
        });
        let mode_count = modes.map_or(1, |m| m.1);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);

        // Controls that do nothing.
        let mut idle: Vec<usize> = (0..params.len()).filter(|i| params[*i].kind.width() > 0).collect();
        for n in 0..tries {
            let share = [0.0, 0.25, 0.5, 0.9][(n / mode_count).min(1 + n % 3)];
            let mut flat = mixed(params, &base, share, &mut rng);
            if let Some((k, _)) = modes {
                flat[k] = (n % mode_count) as f64;
            }
            let Some(plain) = render(e, &flat, 0.5, 0.55) else { continue };
            idle.retain(|&i| {
                let k = at(params, i);
                let r = k..k + params[i].kind.width();
                !others(&params[i], &flat[r.clone()], &mut rng).iter().any(|v| {
                    let mut f = flat.clone();
                    f[r.clone()].copy_from_slice(v);
                    render(e, &f, 0.5, 0.55).is_some_and(|px| differs(&px, &plain))
                })
            });
            if idle.is_empty() {
                break;
            }
        }
        for i in idle {
            found += 1;
            println!("{:<18} IDLE     {} ({})", e.def.name, params[i].id, params[i].name);
        }

        // Previews unlike the full picture, one setting at a time in every style.
        let mut unlikes: Vec<(f32, String)> = vec![];
        for mode in 0..mode_count {
            let mut flat = base.clone();
            if let Some((k, _)) = modes {
                flat[k] = mode as f64;
            }
            let gap = |f: &[f64]| preview_gap(e, f);
            let plain = gap(&flat);
            unlikes.push((plain, format!("style {mode}")));
            for (i, p) in params.iter().enumerate() {
                let k = at(params, i);
                let r = k..k + p.kind.width();
                if r.is_empty() || modes.is_some_and(|m| m.0 == k) {
                    continue;
                }
                for v in others(p, &flat[r.clone()], &mut rng) {
                    let mut f = flat.clone();
                    f[r.clone()].copy_from_slice(&v);
                    let g = gap(&f);
                    if g > plain + 4.0 {
                        unlikes.push((g, format!("style {mode}, {}={}", p.id, show(&v))));
                    }
                }
            }
        }
        unlikes.retain(|u| u.0 > 8.0);
        unlikes.sort_by(|a, b| b.0.total_cmp(&a.0));
        found += unlikes.len();
        for (g, what) in unlikes.iter().take(12) {
            println!("{:<18} PREVIEW  {g:5.1} of 255  {what}", e.def.name);
        }
        if unlikes.len() > 12 {
            println!("{:<18}          and {} more", e.def.name, unlikes.len() - 12);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings whose half-size previews were 24 to 77 levels off before 1.25.
    #[test]
    fn previews_look_like_the_full_picture() {
        let effects = crate::effects();
        let cases: [(&str, &[(&str, &[f64])], f32); 5] = [
            ("M_LightDissolve", &[("progress", &[45.0]), ("style", &[9.0])], 30.0),
            ("M_LightDissolve", &[("progress", &[45.0]), ("style", &[5.0])], 12.0),
            ("M_VideoDamage", &[("mode", &[3.0]), ("jpegErrors", &[3.0])], 12.0),
            ("M_LightRays", &[("from", &[3.0]), ("output", &[1.0])], 24.0),
            ("M_EdgeStyle", &[("mode", &[6.0])], 12.0),
        ];
        for (name, set, most) in cases {
            let e = effects.iter().find(|e| e.def.name == name).unwrap();
            let flat = majestic_core::params::with(e.def.params, [FULL.0 as f64, FULL.1 as f64], set);
            let gap = preview_gap(e, &flat);
            println!("{name} {gap}");
            assert!(gap < most, "{name} {set:?}: {gap}");
        }
    }
}
