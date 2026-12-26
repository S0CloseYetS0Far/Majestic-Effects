//! # M_LaserBeam
//!
//! A sci-fi laser bolt on the path from *Start* to *Stop*. The visible bolt is *Length* % of the
//! path long and centred at *Position* % along it (animate Position from −50 to 150 % to fire
//! it across; the parts off the path are cut). Across the bolt: a hot *Core Color* line and a
//! wider *Edge Color* glow (*Width*, *Glow* ×, *Color Balance* between them). Along it, the
//! *Shape* tapers the width: **Smooth** (round both ends), **Spear** (a point in front),
//! **Forward** (widest in front) or **Backward** (widest behind); *Fade Front* / *Fade Back*
//! dim the ends. *Breakup* breaks it into drifting pulses; *Atmosphere* adds hazy light around
//! it, as if fired through dust. *Shift* moves the whole path, *Core Softness* goes from a
//! hard-edged core to a hazy one, *Perspective* widens the bolt towards *Stop* (or, negative,
//! towards *Start*), and *Travel Speed* (% of the path per second) fires it along by itself, or
//! *Fire At* and *Flight Seconds* time a single shot.
//! *Combine*: Screen or Add over the layer, or the beam alone.
//!
//! Only the pixels within the glow's reach of the bolt are visited.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::noise::Gradient;
use majestic_core::finish::{LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, color, point, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS, fast, par};

pub const SHAPES: &[&str] = &["Smooth", "Spear", "Forward", "Backward"];

const OWN: &[ParamDef] = &[
    point("start", "Start", [0.15, 0.8]),
    point("stop", "Stop", [0.85, 0.2]),
    slider("position", "Position %", 50.0, -200.0, 300.0, -50.0, 150.0, 1),
    slider("length", "Length %", 50.0, 0.0, 200.0, 0.0, 100.0, 1),
    slider("width", "Width", 14.0, 0.1, 1000.0, 1.0, 60.0, 1),
    slider("glow", "Glow ×", 4.0, 1.0, 50.0, 1.0, 12.0, 1),
    color("core", "Core Color", [1.0, 1.0, 0.2, 1.0]),
    color("edge", "Edge Color", [1.0, 0.0, 0.0, 1.0]),
    slider("balance", "Color Balance %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("brightness", "Brightness %", 160.0, 0.0, 1000.0, 0.0, 300.0, 0),
    popup("shape", "Shape", SHAPES, 2),
    slider("fadeFront", "Fade Front %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("fadeBack", "Fade Back %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("breakup", "Breakup %", 5.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("atmosphere", "Atmosphere %", 0.0, 0.0, 200.0, 0.0, 100.0, 0),
    slider("speed", "Noise Speed", 1.0, 0.0, 50.0, 0.0, 5.0, 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("combine", "Combine", &["Screen", "Add", "Beam Only", "Difference", "Overlay", "Multiply"], 0),
];
// 1.22.0, after the shared controls (their place in saved projects).
const MORE: &[ParamDef] = &[
    point("shift", "Shift", [0.5, 0.5]),
    slider("softness", "Core Softness %", 100.0, 5.0, 400.0, 20.0, 200.0, 0),
    slider("perspective", "Perspective %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("travel", "Travel Speed %", 0.0, -2000.0, 2000.0, -200.0, 200.0, 1),
    // A timed shot, and the look of the beam's haze.
    slider("startTime", "Fire At (s)", 0.0, -100_000.0, 100_000.0, 0.0, 60.0, 2),
    slider("duration", "Flight Seconds", 0.0, 0.0, 500.0, 0.0, 30.0, 2),
    slider("hazeFreq", "Atmosphere Frequency %", 100.0, 5.0, 1000.0, 10.0, 400.0, 0),
    slider("hazeDetail", "Atmosphere Detail %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("hazeSpeed", "Atmosphere Speed %", 100.0, -2000.0, 2000.0, 0.0, 400.0, 0),
    slider("hazeSeed", "Atmosphere Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];
// The shared light controls without their atmosphere: the beam has its own (same ids).
const LIGHT_A: &[ParamDef] = LIGHT.split_at(4).0;
const LIGHT_B: &[ParamDef] = LIGHT.split_at(9).1;
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT_A.len() + LIGHT_B.len() + MORE.len() }>(&[OWN, LIGHT_A, LIGHT_B, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.laserbeam",
    name: "M_LaserBeam",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "A travelling laser bolt from Start to Stop: core and edge colours, tapered shapes, fades, breakup and dusty atmosphere.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The bolt's relative width at `u` (0 back … 1 front) for shape `shape`.
pub fn taper(shape: usize, u: f32) -> f32 {
    let u = fast::clamp(u, 0.0, 1.0);
    match shape {
        0 => (4.0 * u * (1.0 - u)).sqrt(),
        1 => fast::min(1.0, (1.0 - u) * 4.0) * fast::min(1.0, u * 4.0 + 0.25),
        3 => (1.0 - u).sqrt() * fast::min(1.0, u * 8.0),
        _ => u.sqrt() * fast::min(1.0, (1.0 - u) * 8.0),
    }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    // Keep the beam's own Atmosphere from also hazing the shared way.
    let atmosphere = p.f("atmosphere");
    let flat = p.flat_with("atmosphere", 0.0);
    majestic_core::finish::light(frame, &p.with_flat(&flat), time, PARAMS, |f, q, t| draw(f, q, t, atmosphere))
}

fn draw(frame: &mut Frame, p: &Params, time: f64, atmosphere: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let combine = p.e("combine").min(2);
    if combine == 2 {
        frame.pixels.fill([0.0; 4]);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pct = |id: &str, fb: f64, hi: f64| (fin(p.f(id), fb).clamp(0.0, hi) / 100.0) as f32;
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale as f32 } else { 1.0 };
    let size = [w as f64, h as f64];
    let (a, b) = (p.point("start", size), p.point("stop", size));
    if !a.iter().chain(&b).all(|v| v.is_finite()) {
        return Ok(());
    }
    // Shift moves both ends by its distance from the middle of the frame.
    let moved = p.point("shift", size);
    let off = [0, 1].map(|i| if moved[i].is_finite() { moved[i] - size[i] * 0.5 } else { 0.0 });
    let (a, b) = ([a[0] + off[0], a[1] + off[1]], [b[0] + off[0], b[1] + off[1]]);
    // The visible part of the path, in path fractions. Travel Speed wraps round once the bolt
    // has left the far end.
    let len = pct("length", 40.0, 200.0);
    let mut pos = (fin(p.f("position"), 50.0) / 100.0) as f32;
    let travel = fin(p.f("travel"), 0.0).clamp(-2000.0, 2000.0) / 100.0;
    if travel != 0.0 {
        let lap = f64::from(1.0 + len);
        pos = ((f64::from(pos + len / 2.0) + fin(time, 0.0) * travel).rem_euclid(lap)) as f32 - len / 2.0;
    }
    // A timed shot: from Fire At the bolt crosses the whole path in Flight Seconds (Position
    // is then worked out, and before and after there is nothing).
    let flight = fin(p.f("duration"), 0.0).clamp(0.0, 500.0);
    if flight > 0.0 {
        let done = (fin(time, 0.0) - fin(p.f("startTime"), 0.0)) / flight;
        if !(0.0..=1.0).contains(&done) {
            return Ok(());
        }
        pos = (done as f32) * (1.0 + len) - len / 2.0;
    }
    let (t0, t1) = ((pos - len / 2.0).max(0.0), (pos + len / 2.0).min(1.0));
    if !(t1 > t0) {
        return Ok(());
    }
    let (ax, ay, bx, by) = (a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32);
    let (dx, dy) = (bx - ax, by - ay);
    let (p0x, p0y) = (ax + dx * t0, ay + dy * t0);
    let seg = (dx * dx + dy * dy).sqrt() * (t1 - t0);
    if seg < 1e-3 {
        return Ok(());
    }
    let (ux, uy) = (dx / (dx * dx + dy * dy).sqrt(), dy / (dx * dx + dy * dy).sqrt());
    // Where the bolt's ends sit within the whole bolt (a bolt cut by the path end keeps the
    // shape it would have had).
    let (u0, u1) = (((t0 - (pos - len / 2.0)) / len.max(1e-6)), ((t1 - (pos - len / 2.0)) / len.max(1e-6)));
    let width = fin(p.f("width"), 14.0).clamp(0.1, 1000.0) as f32 * s / 2.0;
    let glow = fin(p.f("glow"), 4.0).clamp(1.0, 50.0) as f32;
    let (core, edge) = (p.color("core"), p.color("edge"));
    let balance = pct("balance", 50.0, 100.0);
    let bright = pct("brightness", 160.0, 1000.0);
    let shape = p.e("shape").min(SHAPES.len() - 1);
    let (ff, fb) = (pct("fadeFront", 0.0, 100.0), pct("fadeBack", 30.0, 100.0));
    let breakup = pct("breakup", 0.0, 100.0);
    let atmos = (fin(atmosphere, 0.0).clamp(0.0, 200.0) / 100.0) as f32;
    let z = (fin(time, 0.0) * fin(p.f("speed"), 1.0)) as f32;
    let noise = Gradient::new(fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32);
    let soft = pct("softness", 100.0, 400.0).max(0.05);
    let haze_cell = (width * 12.0).max(1.0) / pct("hazeFreq", 100.0, 1000.0).max(0.05);
    let haze_octaves = 1.0 + 4.0 * pct("hazeDetail", 50.0, 100.0);
    let haze_z = z * 0.2 * (fin(p.f("hazeSpeed"), 100.0).clamp(-2000.0, 2000.0) / 100.0) as f32;
    let haze = Gradient::new((fin(p.f("seed"), 0.0) + fin(p.f("hazeSeed"), 0.0)).clamp(0.0, 2e9) as u32);
    let persp = (fin(p.f("perspective"), 0.0).clamp(-100.0, 100.0) / 100.0) as f32 * 0.9;
    // How far the light reaches from the bolt's line.
    let reach = width * glow * (5.0 + atmos * 4.0) * (1.0 + persp.abs()) * soft.max(1.0);
    let (minx, maxx) = (p0x.min(p0x + ux * seg) - reach, p0x.max(p0x + ux * seg) + reach);
    let (miny, maxy) = (p0y.min(p0y + uy * seg) - reach, p0y.max(p0y + uy * seg) + reach);
    let x0 = minx.floor().clamp(0.0, w as f32) as usize;
    let x1 = maxx.ceil().clamp(0.0, w as f32) as usize;
    let y0 = miny.floor().clamp(0.0, h as f32) as usize;
    let y1 = maxy.ceil().clamp(0.0, h as f32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let core_k = 1.0 - balance * 0.5;
    let edge_k = 0.5 + balance;
    let Some(area) = frame.pixels.get_mut(y0 * w..y1 * w) else { return Ok(()) };
    par::rows(area, w, |by, band| for (y, full) in band.chunks_exact_mut(w).enumerate().map(|(i, r)| (y0 + by + i, r)) {
        let Some(row) = full.get_mut(x0..x1) else { continue };
        for (i, px) in row.iter_mut().enumerate() {
            let (qx, qy) = ((x0 + i) as f32 + 0.5 - p0x, y as f32 + 0.5 - p0y);
            let along = qx * ux + qy * uy;
            let across = (-qx * uy + qy * ux).abs();
            let t = fast::clamp(along / seg, 0.0, 1.0);
            // Past an end: the distance to that end.
            let out = if along < 0.0 { -along } else if along > seg { along - seg } else { 0.0 };
            let d = (across * across + out * out).sqrt();
            let u = u0 + (u1 - u0) * t;
            let near = 1.0 + persp * (2.0 * (t0 + (t1 - t0) * t) - 1.0);
            let wid = width * near * taper(shape, u) + 0.35;
            let mut fade = 1.0;
            if fb > 0.0 {
                fade *= fast::clamp(u / fb, 0.0, 1.0);
            }
            if ff > 0.0 {
                fade *= fast::clamp((1.0 - u) / ff, 0.0, 1.0);
            }
            if breakup > 0.0 {
                let n = noise.at(along / (width * 6.0).max(1.0) - z * 3.0, 0.5, z);
                fade *= 1.0 - breakup * fast::clamp(0.5 - n * 2.0, 0.0, 1.0);
            }
            if fade <= 0.0 {
                continue;
            }
            let c = d / wid;
            // Softness bends the core's edge: under 100 % flat then sharp, over it hazy.
            let c2 = if soft == 1.0 { c * c } else { (c * c).powf(1.0 / soft) };
            let k_core = fast::exp(-c2 * 2.0) * core_k;
            let g = d / (wid * glow);
            let mut k_edge = fast::exp(-g * 2.0) * edge_k;
            if atmos > 0.0 && d < reach {
                let n = haze.fbm((qx + p0x) / haze_cell, (qy + p0y) / haze_cell, haze_z, haze_octaves, 0.5);
                k_edge += atmos * 0.35 * fast::exp(-g * 0.5) * fast::clamp(0.5 + n * 1.5, 0.0, 1.0);
            }
            let k = fade * bright;
            let l = [0, 1, 2].map(|ch| (core[ch] * k_core + edge[ch] * k_edge) * k);
            if combine == 1 {
                for ch in 0..3 {
                    px[ch] += l[ch];
                }
            } else {
                for ch in 0..3 {
                    px[ch] += fast::clamp(l[ch], 0.0, 1.0) * fast::max(1.0 - px[ch], 0.0);
                }
            }
            px[3] = fast::max(px[3], fast::clamp(fast::max(fast::max(l[0], l[1]), l[2]), 0.0, 1.0));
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
        let mut img = Image::new(200, 40);
        // The tests place the bolt themselves, at 40 % of the path.
        let mut set = [&[("length", &[40.0][..])], set].concat();
        set.push(("start", &[0.0, 20.0]));
        set.push(("stop", &[200.0, 20.0]));
        let flat = with(PARAMS, [200.0, 40.0], &set);
        let mut frame = Frame { width: 200, height: 40, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.3).unwrap();
        img
    }

    fn at(img: &Image, x: usize, y: usize) -> f32 {
        img.data[y * 200 + x][1]
    }

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_LaserBeam");
        assert_eq!(flat_len(PARAMS), flat_len(OWN) + flat_len(LIGHT) - 5 + flat_len(MORE));
    }

    #[test]
    fn the_bolt_sits_at_its_position_and_travels() {
        // Position 50 %, length 40 %: x 60..140, brightest along y = 20.
        let o = run(&[("fadeBack", &[0.0])]);
        assert!(at(&o, 110, 20) > 0.5, "{}", at(&o, 110, 20));
        assert!(at(&o, 110, 20) > at(&o, 110, 30));
        assert!(at(&o, 20, 20) < 0.01 && at(&o, 190, 20) < 0.01);
        let later = run(&[("position", &[80.0]), ("fadeBack", &[0.0])]);
        assert!(at(&later, 170, 20) > 0.5 && at(&later, 80, 20) < 0.05);
        // Fully off the path: nothing.
        assert!(run(&[("position", &[200.0])]).data.iter().all(|p| p[3] == 0.0));
    }

    #[test]
    fn shift_softness_perspective_and_travel() {
        let base: &[(&str, &[f64])] = &[("fadeBack", &[0.0]), ("shape", &[0.0]), ("length", &[100.0])];
        let go = |set: &[(&str, &[f64])]| run(&[base, set].concat());
        let plain = go(&[]);
        let shifted = go(&[("shift", &[100.0, 30.0])]);
        assert!(at(&shifted, 100, 30) > 0.5 && at(&plain, 100, 30) < at(&plain, 100, 20) * 0.5);
        // A harder core is flatter across, a softer one spreads.
        let soft = go(&[("softness", &[400.0])]);
        let hard = go(&[("softness", &[25.0])]);
        assert!(at(&soft, 100, 32) > at(&hard, 100, 32), "{} {}", at(&soft, 100, 32), at(&hard, 100, 32));
        let near = go(&[("perspective", &[100.0])]);
        assert!(at(&near, 180, 28) > at(&near, 20, 28) * 1.5);
        // Travel moves it along by itself (the test renders at 0.3 s).
        let fired = run(&[("fadeBack", &[0.0]), ("travel", &[100.0])]);
        assert!(at(&fired, 170, 20) > 0.5, "{}", at(&fired, 170, 20));
    }

    #[test]
    fn timed_shots_and_haze_controls() {
        // Rendered at 0.3 s: not yet fired, then on its way.
        assert!(run(&[("duration", &[1.0]), ("startTime", &[5.0])]).data.iter().all(|p| p[3] == 0.0));
        let early = run(&[("duration", &[3.0])]);
        let later = run(&[("duration", &[0.4])]);
        assert!(at(&early, 20, 20) > at(&later, 20, 20) && at(&later, 160, 20) > at(&early, 160, 20));
        let hazy: &[(&str, &[f64])] = &[("atmosphere", &[100.0])];
        for (id, v) in [("hazeFreq", 600.0), ("hazeDetail", 100.0), ("hazeSpeed", 1000.0), ("hazeSeed", 9.0)] {
            assert_ne!(run(&[hazy, &[(id, &[v])]].concat()), run(hazy), "{id}");
        }
    }

    #[test]
    fn atmosphere_and_shared_light_controls_work_together() {
        let go = |set: &[(&str, &[f64])]| run(set);
        let hazy = go(&[("atmosphere", &[100.0])]);
        assert_ne!(hazy, go(&[]));
        // With a shared control in use, the beam's haze is the same, not doubled.
        let turned = go(&[("atmosphere", &[100.0]), ("affectAlpha", &[99.0])]);
        assert!((at(&turned, 110, 26) - at(&hazy, 110, 26)).abs() < 0.02);
        assert_ne!(go(&[("combine", &[5.0])]), go(&[]));
    }

    #[test]
    fn shapes_taper_and_breakup_breaks() {
        assert!(taper(2, 0.95) > taper(2, 0.1), "forward is wider in front");
        assert!(taper(3, 0.1) > taper(3, 0.95), "backward is wider behind");
        assert!(taper(0, 0.5) > taper(0, 0.05));
        let solid = run(&[("fadeBack", &[0.0])]);
        let broken = run(&[("fadeBack", &[0.0]), ("breakup", &[100.0])]);
        let sum = |img: &Image| (60..140).map(|x| at(img, x, 20)).sum::<f32>();
        assert!(sum(&broken) < sum(&solid) * 0.9);
    }
}
