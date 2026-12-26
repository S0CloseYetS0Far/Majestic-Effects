//! `--stress [cases] [M_Name …]`: every effect with settings at and past their limits, broken
//! numbers, odd frame sizes, damaged pixels and missing neighbour frames. Prints each panic,
//! hang, memory blow-up, refusal and invalid pixel with the settings that caused it (once per place).

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::time::Instant;

use majestic_core::params::{Kind as P, ParamDef, Params};
use majestic_core::time::TimeHost;
use majestic_core::{Frame, Px};

use crate::{Effect, Kind, alloc};

/// Where the last panic was.
static PLACE: Mutex<String> = Mutex::new(String::new());

/// A small generator (xorshift64*), so that a run can be repeated exactly.
pub struct Rng(pub u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.next() % of.len() as u64) as usize]
    }
}

/// One render to try.
#[derive(Clone)]
struct Case {
    size: (usize, usize),
    flat: Vec<f64>,
    scale: f64,
    time: f64,
    /// 0 an ordinary picture, 1 over-range and negative, 2 with NaN and infinite values,
    /// 3 empty.
    picture: u8,
    /// Whether the time host has other frames and layers.
    host: bool,
}

struct StressHost<'a>(&'a Case);

impl TimeHost for StressHost<'_> {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        self.0.host.then(|| picture(self.0.size, 0, t))
    }
    fn layer_at(&mut self, _: &str, t: f64) -> Option<Vec<Px>> {
        self.0.host.then(|| picture(self.0.size, 0, t + 1.0))
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        self.0.host.then(|| self.0.flat.clone())
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        self.0.host.then_some((0.0, 10.0))
    }
}

fn picture((w, h): (usize, usize), kind: u8, t: f64) -> Vec<Px> {
    let shift = if t.is_finite() { (t * 8.0) as f32 } else { 0.0 };
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 - shift, (i / w) as f32);
            let v = 0.5 + 0.5 * (x * 0.35).sin() * (y * 0.23).cos();
            let a = if (i / w) % 5 == 4 { 0.0 } else if i % w > w * 3 / 4 { 0.5 } else { 1.0 };
            let p = [v * a, (1.0 - v) * a, v * v * a, a];
            match (kind, i % 7) {
                (1, 0) => [1e6, 3e4, 50.0, 1.0],
                (1, 3) => [-4.0, -0.5, 0.2, 1.0],
                (2, 0) => [f32::NAN, 0.5, f32::INFINITY, 1.0],
                (2, 3) => [0.5, f32::NEG_INFINITY, f32::MAX, f32::NAN],
                (3, _) => [0.0; 4],
                _ => p,
            }
        })
        .collect()
}

/// The place of a parameter's first number in the flat list.
pub fn at(params: &[ParamDef], i: usize) -> usize {
    params[..i].iter().map(|p| p.kind.width()).sum()
}

fn describe(params: &[ParamDef], base: &[f64], c: &Case) -> String {
    let mut s = format!("{}x{} scale {} time {} picture {} host {}:", c.size.0, c.size.1, c.scale, c.time, c.picture, c.host);
    for (i, p) in params.iter().enumerate() {
        let k = at(params, i);
        let v = &c.flat[k..k + p.kind.width()];
        if v.iter().zip(&base[k..]).any(|(a, b)| a.to_bits() != b.to_bits()) {
            s += &format!(" {}={}", p.id, v.iter().map(f64::to_string).collect::<Vec<_>>().join(","));
        }
    }
    s
}

/// Values worth trying for a parameter: its limits, then numbers no slider gives.
fn values(p: &ParamDef, hostile: bool) -> Vec<f64> {
    let mut v = match p.kind {
        P::Slider { min, max, slider_min, slider_max, .. } => vec![min, max, slider_min, slider_max, (slider_min + slider_max) / 2.0],
        P::Angle { .. } => vec![0.0, 90.0, 180.0, -45.0, 36000.0, 0.001],
        P::Checkbox { .. } | P::Layer => vec![0.0, 1.0],
        P::Popup { options, .. } => (0..options.len()).map(|i| i as f64).collect(),
        P::Point { .. } => vec![0.0, 50.0, -30000.0, 30000.0],
        P::Color { .. } => vec![0.0, 1.0, 40.0, -1.0],
        P::Text { .. } => vec![],
    };
    if hostile {
        v.extend([f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300, 1e300, 0.0, 1e-300]);
    }
    v
}

/// What went wrong with a case, if anything: the kind and place, and the seconds it took.
fn run(e: &Effect, c: &Case) -> (Option<String>, f64) {
    let mut px = picture(c.size, c.picture, 0.0);
    let (scale, time) = majestic_core::sane(c.scale, c.time);
    let mut frame = Frame { width: c.size.0, height: c.size.1, pixels: &mut px, scale };
    let params = Params::new(e.def.params, &c.flat);
    let held = alloc::start_peak();
    let t = Instant::now();
    let r = catch_unwind(AssertUnwindSafe(|| match e.kind {
        Kind::Still(f) => f(&mut frame, &params, time),
        Kind::Time(f) => f(&mut frame, &params, time, &mut StressHost(c)),
    }));
    let secs = t.elapsed().as_secs_f64();
    let used = alloc::peak().saturating_sub(held) >> 20;
    let area = c.size.0 * c.size.1;
    let bad = if r.is_err() {
        Some(format!("PANIC {}", PLACE.lock().map(|p| p.clone()).unwrap_or_default()))
    } else if matches!(r, Ok(Err(majestic_core::Error::TooLarge))) {
        Some("REFUSED as too large".into())
    } else if secs > 0.35 + area as f64 * 4e-6 {
        Some("SLOW".into())
    } else if used > 256 + (area * 16 * 24 >> 20) {
        Some("MEMORY".into())
    } else if c.picture != 2 && px.iter().flatten().any(|v| !v.is_finite()) {
        Some("INVALID PIXELS".into())
    } else {
        None
    };
    (bad.map(|b| format!("{b}\t{secs:.2} s, {used} MB")), secs)
}

pub fn stress(effects: &[Effect], cases: usize, only: &[String]) -> usize {
    std::panic::set_hook(Box::new(|i| {
        let what = i.payload().downcast_ref::<String>().cloned().or_else(|| i.payload().downcast_ref::<&str>().map(|s| s.to_string()));
        if let Ok(mut p) = PLACE.lock() {
            let place = i.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
            *p = format!("{place} {}", what.unwrap_or_default());
        }
    }));
    let sizes = [(97, 61), (1, 1), (1, 7), (7, 1), (2, 2), (3, 5), (17, 9), (200, 3), (3, 200), (320, 180)];
    let mut problems = 0;
    for e in effects.iter().filter(|e| only.is_empty() || only.iter().any(|n| n == e.def.name)) {
        let started = Instant::now();
        let params = e.def.params;
        let base_for = |size: (usize, usize)| majestic_core::params::with(params, [size.0 as f64, size.1 as f64], &[]);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        // kind and place -> how often, and the worst case.
        let mut found: HashMap<String, (usize, f64, String)> = HashMap::new();
        let mut n = 0;
        let mut worst = 0.0f64;
        let mut attempt = |c: Case| {
            n += 1;
            let (bad, secs) = run(e, &c);
            worst = worst.max(secs);
            if let Some(b) = bad {
                let (key, cost) = b.split_once('\t').unwrap_or((&b, ""));
                let entry = found.entry(key.to_string()).or_insert((0, -1.0, String::new()));
                entry.0 += 1;
                if secs > entry.1 {
                    (entry.1, entry.2) = (secs, format!("{cost} | {}", describe(params, &base_for(c.size), &c)));
                }
            }
        };
        // The first popup is the style of nearly every effect that has several.
        let modes = params.iter().enumerate().find_map(|(i, p)| match p.kind {
            P::Popup { options, .. } => Some((at(params, i), options.len())),
            _ => None,
        });
        let plain = |size| Case { size, flat: base_for(size), scale: 1.0, time: 0.5, picture: 0, host: true };
        for mode in 0..modes.map_or(1, |m| m.1) {
            let in_mode = |size| {
                let mut c = plain(size);
                if let Some((k, _)) = modes {
                    c.flat[k] = mode as f64;
                }
                c
            };
            for size in sizes {
                for picture in 0..4 {
                    attempt(Case { picture, ..in_mode(size) });
                }
                attempt(Case { host: false, ..in_mode(size) });
            }
            for scale in [0.0, 1e-9, 0.01, 0.25, 4.0, 1e9, f64::NAN, f64::INFINITY] {
                attempt(Case { scale, ..in_mode(sizes[0]) });
            }
            for time in [0.0, -5.0, 1e5, 1e12, 1e300, f64::NAN, f64::INFINITY] {
                attempt(Case { time, ..in_mode(sizes[0]) });
            }
            // Each setting alone.
            for (i, p) in params.iter().enumerate() {
                for v in values(p, mode == 0) {
                    let mut c = in_mode(sizes[0]);
                    let k = at(params, i);
                    c.flat[k..k + p.kind.width()].fill(v);
                    attempt(c);
                }
            }
        }
        // Many settings at once.
        for i in 0..cases {
            let hostile = i % 4 == 3;
            // Now and then a whole frame: only there an effect can want too much memory.
            let size = if i % 50 == 49 { (1920, 1080) } else { rng.pick(&sizes) };
            let mut c = plain(size);
            let share = rng.pick(&[0.1, 0.4, 1.0]);
            for (j, p) in params.iter().enumerate() {
                if rng.unit() > share {
                    continue;
                }
                let k = at(params, j);
                for f in &mut c.flat[k..k + p.kind.width()] {
                    *f = match p.kind {
                        P::Slider { slider_min, slider_max, .. } if rng.unit() < 0.7 => slider_min + (slider_max - slider_min) * rng.unit(),
                        P::Point { .. } if rng.unit() < 0.8 => rng.unit() * size.0 as f64 * 1.5 - 5.0,
                        _ => match values(p, hostile) {
                            v if v.is_empty() => *f,
                            v => rng.pick(&v),
                        },
                    };
                }
            }
            c.scale = rng.pick(&[1.0, 1.0, 0.5, 0.25, 2.0]);
            c.time = rng.pick(&[0.0, 0.5, 3.21, 100.0, -1.0]);
            c.picture = rng.pick(&[0, 0, 1, 2, 3]);
            c.host = rng.unit() < 0.8;
            attempt(c);
        }
        println!("{:<18} {n} renders in {:.1} s, slowest {:.2} s, {} problems", e.def.name, started.elapsed().as_secs_f64(), worst, found.len());
        let mut found: Vec<_> = found.into_iter().collect();
        found.sort_by_key(|f| f.0.clone());
        for (k, (count, _, case)) in found {
            problems += 1;
            println!("  {k} ({count}x)\n     {}", case.chars().take(900).collect::<String>());
        }
    }
    problems
}

/// `--worst [ms] [M_Name …]`: times every setting at the top of its slider, every option and
/// every checkbox, in every style, on a 1920 × 1080 frame, and lists what takes longer than `ms`.
pub fn worst(effects: &[Effect], ms: f64, only: &[String]) {
    let (w, h) = (1920usize, 1080usize);
    let still = picture((w, h), 0, 0.0);
    // The host's own frame at the time rendered, so that what moves moves as in a clip.
    let clip = crate::drawn_frame(w, h, 17.0 * 6.0);
    for e in effects.iter().filter(|e| only.is_empty() || only.iter().any(|n| n == e.def.name)) {
        let start = if matches!(e.kind, Kind::Time(_)) { &clip } else { &still };
        let params = e.def.params;
        let mut base = majestic_core::params::with(params, [w as f64, h as f64], &[]);
        for (i, p) in params.iter().enumerate() {
            if p.id == "progress" {
                base[at(params, i)] = 50.0;
            }
        }
        // A layer only where the effect does nothing without one; otherwise it's one more try.
        if crate::needs_layer(e, &base) {
            for (i, _) in params.iter().enumerate().filter(|p| matches!(p.1.kind, P::Layer)) {
                base[at(params, i)] = 1.0;
            }
        }
        let time = |flat: Vec<f64>| -> f64 {
            let c = Case { size: (w, h), flat, scale: 1.0, time: 0.55, picture: 0, host: true };
            let mut px = start.clone();
            let mut frame = Frame { width: w, height: h, pixels: &mut px, scale: 1.0 };
            let p = Params::new(params, &c.flat);
            let mut host = crate::BenchHost { w, h, flat: c.flat.clone() };
            crate::effect_ms(|| {
                let _ = catch_unwind(AssertUnwindSafe(|| match e.kind {
                    Kind::Still(f) => f(&mut frame, &p, c.time),
                    Kind::Time(f) => f(&mut frame, &p, c.time, &mut host),
                }));
            })
        };
        let modes = params.iter().enumerate().find_map(|(i, p)| match p.kind {
            P::Popup { options, .. } => Some((i, options)),
            _ => None,
        });
        let mut slow: Vec<(f64, String)> = vec![];
        for mode in 0..modes.map_or(1, |m| m.1.len()) {
            let mut flat = base.clone();
            let mut name = String::from("defaults");
            if let Some((i, o)) = modes {
                flat[at(params, i)] = mode as f64;
                name = o[mode].to_string();
            }
            let plain = time(flat.clone()).min(time(flat.clone()));
            slow.push((plain, name.clone()));
            for (i, p) in params.iter().enumerate() {
                let k = at(params, i);
                let tries = match p.kind {
                    P::Slider { slider_max, .. } if p.id != "progress" => vec![slider_max],
                    P::Angle { .. } => vec![37.0],
                    P::Layer if flat[k] < 0.0 => vec![1.0],
                    P::Checkbox { default } => vec![f64::from(u8::from(!default))],
                    P::Popup { options, .. } if modes.is_none_or(|m| m.0 != i) => (0..options.len()).map(|o| o as f64).collect(),
                    _ => vec![],
                };
                for v in tries {
                    let mut f = flat.clone();
                    f[k] = v;
                    let mut t = time(f.clone());
                    if t > ms && t > plain * 1.25 {
                        t = t.min(time(f));
                        if t > ms && t > plain * 1.25 {
                            slow.push((t, format!("{name}, {}={v}", p.id)));
                        }
                    }
                }
            }
        }
        slow.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (t, what) in slow.iter().filter(|s| s.0 > ms) {
            println!("{t:7.0} ms  {:<18} {what}", e.def.name);
        }
    }
}
