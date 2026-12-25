//! Controls that whole families of effects share, written once.
//!
//! * [`light`] goes around an effect that adds light (glows, glints, rays, flares, leaks…): it
//!   decides what casts light, puts drifting haze in it, corrects its colour and lays it over
//!   the picture with any [`Mode`]. The effect itself only has to draw its light alone, which
//!   every one of them can (its *… Only* output).
//! * [`filter`] goes around an effect that changes the picture (blurs, warps, looks): mix with
//!   the source, lights, darks and saturation of the result.
//!
//! With their controls at the defaults both call the effect directly, so they cost nothing.

use crate::color::{LUMA_709, light_alpha, luma};
use crate::params::{Kind, ParamDef, Params, angle, color, popup, slider};
use crate::{Error, Frame, Px, fast, fill, noise, par};

/// The controls [`light`] reads, to add to the end of an effect's table (see
/// [`crate::params::join`]).
pub const LIGHT: &[ParamDef] = &[
    color("thresholdAdd", "Threshold Add Color", [0.0, 0.0, 0.0, 1.0]),
    slider("fromAlpha", "Light From Alpha %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("lightSat", "Light Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    angle("lightHue", "Light Hue Shift", 0.0),
    slider("atmosphere", "Atmosphere %", 0.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("atmosFreq", "Atmosphere Frequency", 4.0, 0.1, 100.0, 0.1, 20.0, 2),
    slider("atmosDetail", "Atmosphere Detail %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("atmosSpeed", "Atmosphere Speed", 1.0, -100.0, 100.0, 0.0, 5.0, 2),
    slider("atmosSeed", "Atmosphere Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    slider("under", "Light Under Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("sourceBright", "Source Brightness %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("affectAlpha", "Affect Alpha %", 100.0, 0.0, 400.0, 0.0, 100.0, 0),
];

/// The controls [`filter`] reads.
pub const FILTER: &[ParamDef] = &[
    slider("scaleLights", "Scale Lights %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("offsetDarks", "Offset Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
    slider("resultSat", "Result Saturation %", 100.0, 0.0, 800.0, 0.0, 200.0, 0),
    slider("mixSource", "Mix With Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
];

/// How light combines with the picture, by the option's name in the effect's popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Screen,
    Add,
    Difference,
    Overlay,
    Multiply,
}

impl Mode {
    fn named(name: &str) -> Mode {
        match name {
            "Add" => Mode::Add,
            "Difference" => Mode::Difference,
            "Overlay" => Mode::Overlay,
            "Multiply" => Mode::Multiply,
            _ => Mode::Screen,
        }
    }

    /// One channel: picture `a` (premultiplied) with light `g`.
    #[inline(always)]
    fn of(self, a: f32, g: f32) -> f32 {
        match self {
            // As `color::blend`: capped light, and an over-range pixel is never darkened.
            Mode::Screen => a + fast::clamp(g, 0.0, 1.0) * fast::max(1.0 - a, 0.0),
            Mode::Add => a + g,
            Mode::Difference => (a - g).abs(),
            Mode::Overlay => {
                if a < 0.5 { a + 2.0 * a * g } else { a + 2.0 * g * fast::max(1.0 - a, 0.0) }
            }
            Mode::Multiply => a * g,
        }
    }
}

/// The options of an effect's *Blend Mode* popup when Screen comes first.
pub const SCREEN_FIRST: &[&str] = &["Screen", "Add", "Difference", "Overlay", "Multiply"];
/// The same when Add comes first.
pub const ADD_FIRST: &[&str] = &["Add", "Screen", "Difference", "Overlay", "Multiply"];

/// A *Blend Mode* for effects that lay their light over the picture with Screen themselves and
/// have no such popup: [`light`] does the others.
pub const BLEND: ParamDef = popup("combineAs", "Blend Mode", SCREEN_FIRST, 0);

/// The chosen option's name of popup `id`.
fn option(defs: &[ParamDef], p: &Params, id: &str) -> Option<&'static str> {
    defs.iter().find(|d| d.id == id).and_then(|d| match d.kind {
        Kind::Popup { options, .. } => options.get(p.e(id)).copied(),
        _ => None,
    })
}

/// The popup, and its option, that makes the effect draw its light alone ("… Only").
fn only_option(defs: &[ParamDef]) -> Option<(&'static str, usize)> {
    ["output", "combine"].iter().find_map(|id| {
        defs.iter().find(|d| d.id == *id).and_then(|d| match d.kind {
            Kind::Popup { options, .. } => options.iter().position(|o| o.ends_with("Only")).map(|i| (d.id, i)),
            _ => None,
        })
    })
}

fn pct(p: &Params, id: &str) -> f32 {
    (p.f(id) / 100.0) as f32
}

/// The matrix that turns colours by `turn` degrees around the grey axis and scales their
/// distance from it by `sat`, keeping luminance.
pub fn hue_sat(turn: f64, sat: f32) -> [[f32; 3]; 3] {
    let (s, c) = (turn.to_radians().sin() as f32, turn.to_radians().cos() as f32);
    let third: f32 = 1.0 / 3.0;
    let q = third.sqrt();
    let mut m = [[0.0f32; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            // Rodrigues' rotation about (1, 1, 1) / √3.
            let cross = if i == j { 0.0 } else if (i + 1) % 3 == j { -q } else { q };
            *v = third * (1.0 - c) + cross * s + if i == j { c } else { 0.0 };
        }
    }
    // The rotation keeps the mean, not the luminance: put the luminance back, then saturate.
    let l: [f32; 3] = std::array::from_fn(|j| (0..3).map(|i| LUMA_709[i] * m[i][j]).sum());
    std::array::from_fn(|i| std::array::from_fn(|j| LUMA_709[j] + (m[i][j] - l[j]) * sat))
}

/// Draws a light effect with the [`LIGHT`] controls. `defs` is the effect's own table and
/// `inner` its render.
pub fn light(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    defs: &[ParamDef],
    inner: impl Fn(&mut Frame, &Params, f64) -> Result<(), Error>,
) -> Result<(), Error> {
    let raise = p.color("thresholdAdd");
    let raise = [raise[0].max(0.0), raise[1].max(0.0), raise[2].max(0.0)];
    let from_alpha = pct(p, "fromAlpha");
    let (sat, hue) = (pct(p, "lightSat"), p.f("lightHue"));
    let haze = pct(p, "atmosphere");
    let (under, bright, cover) = (pct(p, "under"), pct(p, "sourceBright"), pct(p, "affectAlpha"));
    let ours = option(defs, p, "combineAs");
    let mode = Mode::named(ours.or_else(|| option(defs, p, "blend")).or_else(|| option(defs, p, "combine")).unwrap_or("Screen"));
    let plain = raise == [0.0; 3]
        && from_alpha == 0.0
        && sat == 1.0
        && hue == 0.0
        && haze == 0.0
        && under == 0.0
        && bright == 1.0
        && cover == 1.0
        && (mode == Mode::Screen || (mode == Mode::Add && ours.is_none()));
    let Some((popup, only)) = only_option(defs).filter(|_| !plain && frame.width > 0) else {
        return inner(frame, p, time);
    };
    if frame.width.saturating_mul(frame.height) > crate::MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let alone = p.e(popup) == only;
    let (w, h) = (frame.width, frame.height);
    let source = par::to_vec(frame.pixels);
    if raise != [0.0; 3] || from_alpha > 0.0 {
        par::each(frame.pixels, |_, px| {
            for c in 0..3 {
                // A higher threshold for a colour is the same as that much less of it.
                let lit = fast::max(px[c] - raise[c] * px[3], 0.0);
                px[c] = lit + (px[3] - lit) * from_alpha;
            }
        });
    }
    // The light alone.
    let flat = p.flat_with(popup, only as f64);
    inner(frame, &p.with_flat(&flat), time)?;

    let drift = (haze > 0.0).then(|| atmosphere(w, h, p, time, haze));
    let turned = (sat != 1.0 || hue != 0.0).then(|| hue_sat(hue, sat));
    par::each(frame.pixels, |i, px| {
        let mut g = [px[0], px[1], px[2]];
        if let Some(m) = &turned {
            g = m.map(|r| fast::max(r[0] * g[0] + r[1] * g[1] + r[2] * g[2], 0.0));
        }
        if let Some(d) = &drift {
            g = g.map(|v| v * d[i][0]);
        }
        if alone {
            *px = [g[0], g[1], g[2], light_alpha(g) * fast::min(cover, 1.0)];
            return;
        }
        let o = source[i];
        // Under the source, light shows only as far as the source lets it through.
        let through = 1.0 - under * o[3];
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let v = mode.of(o[c] * bright, g[c] * through);
            out[c] = if v.is_finite() { fast::max(v, 0.0) } else { 0.0 };
        }
        let la = fast::clamp(light_alpha(g) * through * cover, 0.0, 1.0);
        out[3] = fast::clamp(o[3] + la - o[3] * la, 0.0, 1.0);
        *px = out;
    });
    Ok(())
}

/// What haze lets through at each pixel (the first value; 1 = clear air), 0 or more: drifting
/// fractal noise, `amount` of it.
fn atmosphere(w: usize, h: usize, p: &Params, time: f64, amount: f32) -> Vec<Px> {
    let freq = p.f("atmosFreq") as f32 / w.max(1) as f32;
    let detail = pct(p, "atmosDetail");
    let octaves = 1.0 + 4.0 * detail;
    let n = noise::Gradient::new(0xa7_05 ^ p.f("atmosSeed") as u32);
    let t = (time * p.f("atmosSpeed")) as f32;
    // The finest octave decides how coarsely the haze may be worked out.
    let step = fill::grid_step(1.0 / (freq * octaves.ceil().exp2() * 0.5));
    fill::coarse_field(w, h, step, |x, y| {
        let v = n.fbm(x * freq + t * 0.15, y * freq - t * 0.05, t * 0.25, octaves, 0.35 + 0.4 * detail);
        [fast::max(1.0 + amount * 2.0 * v, 0.0), 0.0, 0.0, 0.0]
    })
}

/// Draws an effect that changes the picture with the [`FILTER`] controls.
pub fn filter(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    inner: impl Fn(&mut Frame, &Params, f64) -> Result<(), Error>,
) -> Result<(), Error> {
    let (gain, lift, sat, keep) = (pct(p, "scaleLights"), pct(p, "offsetDarks"), pct(p, "resultSat"), pct(p, "mixSource"));
    if gain == 1.0 && lift == 0.0 && sat == 1.0 && keep == 0.0 {
        return inner(frame, p, time);
    }
    let source = (keep > 0.0).then(|| par::to_vec(frame.pixels));
    if keep < 1.0 {
        inner(frame, p, time)?;
    }
    par::each(frame.pixels, |i, px| {
        let mut c = [px[0], px[1], px[2]];
        if sat != 1.0 {
            let l = luma(c);
            c = c.map(|v| l + (v - l) * sat);
        }
        // Darks move, white stays: v·gain + lift·(1 − v), on the straight colour.
        let a = px[3];
        c = c.map(|v| fast::max(v * gain + lift * fast::max(a - v, 0.0), 0.0));
        let done = [c[0], c[1], c[2], a];
        *px = match &source {
            Some(s) => crate::color::mix(done, s[i], keep),
            None => done,
        };
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::with;

    const OWN: &[ParamDef] = &[popup("blend", "Blend Mode", SCREEN_FIRST, 0), popup("output", "Output", &["Composite", "Light Only"], 0)];
    const ALL: &[ParamDef] = &crate::params::join::<{ OWN.len() + LIGHT.len() }>(&[OWN, LIGHT]);

    /// "Light" of 0.25 wherever the picture is bright, laid over it with Screen or Add.
    fn lamp(f: &mut Frame, p: &Params, _: f64) -> Result<(), Error> {
        for px in f.pixels.iter_mut() {
            let g = if px[0] > 0.4 { 0.25 } else { 0.0 };
            let g = [g, g, g, g];
            *px = if p.e("output") == 1 { g } else { crate::color::blend(*px, g, if p.e("blend") == 1 { crate::color::Blend::Add } else { crate::color::Blend::Screen }) };
        }
        Ok(())
    }

    fn draw(set: &[(&str, &[f64])], px: Px) -> Px {
        let mut v = vec![px; 64];
        let flat = with(ALL, [8.0, 8.0], set);
        let mut f = Frame { width: 8, height: 8, pixels: &mut v, scale: 1.0 };
        light(&mut f, &Params::new(ALL, &flat), 0.0, ALL, lamp).unwrap();
        v[0]
    }

    fn near(a: Px, b: Px) {
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5), "{a:?} is not {b:?}");
    }

    #[test]
    fn light_controls_do_what_they_say() {
        let px = [0.5, 0.5, 0.5, 1.0];
        near(draw(&[], px), [0.625, 0.625, 0.625, 1.0]);
        // The long way round gives the same as the effect's own compositing.
        near(draw(&[("affectAlpha", &[99.0])], px), [0.625, 0.625, 0.625, 1.0]);
        near(draw(&[("blend", &[1.0]), ("affectAlpha", &[99.0])], px), [0.75, 0.75, 0.75, 1.0]);
        near(draw(&[("blend", &[2.0])], px), [0.25, 0.25, 0.25, 1.0]);
        near(draw(&[("blend", &[4.0])], px), [0.125, 0.125, 0.125, 1.0]);
        near(draw(&[("sourceBright", &[0.0])], px), [0.25, 0.25, 0.25, 1.0]);
        near(draw(&[("under", &[100.0])], px), px);
        // Raising the threshold for red puts the lamp out.
        near(draw(&[("thresholdAdd", &[0.2, 0.0, 0.0, 1.0])], px), px);
        // No haze variation at zero; some with it, never negative.
        assert!(draw(&[("atmosphere", &[500.0])], px).iter().all(|v| *v >= 0.0 && v.is_finite()));
        near(draw(&[("output", &[1.0]), ("lightSat", &[0.0])], px), [0.25, 0.25, 0.25, 0.25]);
    }

    #[test]
    fn hue_sat_keeps_greys_and_luminance() {
        for (turn, sat) in [(0.0, 1.0), (75.0, 1.0), (-140.0, 1.7), (30.0, 0.0)] {
            let m = hue_sat(turn, sat);
            for c in [[0.5, 0.5, 0.5], [0.9, 0.2, 0.1]] {
                let o = m.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2]);
                assert!((luma(o) - luma(c)).abs() < 1e-5, "{turn} {sat}: {o:?}");
                if turn == 0.0 || c[0] == c[1] {
                    assert!(o.iter().zip(c).all(|(a, b)| (a - b).abs() < 1e-5), "{turn} {sat}: {o:?}");
                }
            }
        }
    }

    #[test]
    fn filter_mixes_and_grades() {
        let invert = |f: &mut Frame, _: &Params, _: f64| {
            f.pixels.iter_mut().for_each(|p| *p = [1.0 - p[0], 1.0 - p[1], 1.0 - p[2], p[3]]);
            Ok(())
        };
        let go = |set: &[(&str, &[f64])]| {
            let mut v = vec![[0.2, 0.2, 0.2, 1.0]; 4];
            let flat = with(FILTER, [2.0, 2.0], set);
            filter(&mut Frame { width: 2, height: 2, pixels: &mut v, scale: 1.0 }, &Params::new(FILTER, &flat), 0.0, invert).unwrap();
            v[0]
        };
        near(go(&[]), [0.8, 0.8, 0.8, 1.0]);
        near(go(&[("mixSource", &[50.0])]), [0.5, 0.5, 0.5, 1.0]);
        near(go(&[("mixSource", &[100.0])]), [0.2, 0.2, 0.2, 1.0]);
        near(go(&[("scaleLights", &[50.0])]), [0.4, 0.4, 0.4, 1.0]);
        near(go(&[("offsetDarks", &[100.0])]), [1.0, 1.0, 1.0, 1.0]);
    }
}
