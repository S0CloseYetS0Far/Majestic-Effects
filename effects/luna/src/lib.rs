//! # M_Luna
//!
//! A moon over the layer. The disc (*Center*, *Size* = radius, *Rotation*) is a sphere lit by a
//! sun at *Lunar Phase* (0° new, 90° first quarter lit on the right, 180° full, 270° last
//! quarter): light direction `L = (sin φ, 0, −cos φ)`. The surface reflects like the real
//! moon (Lommel–Seeliger, `μ₀ / (μ₀ + μ)`): a full moon is evenly bright to its limb, not
//! shaded like a ball. Its dark seas and craters are fractal noise on longitude / latitude, so
//! they turn with the moon; *Bumpiness* tilts the surface normals by the noise's slope (relief
//! that shows near the terminator), *Contrast* scales the seas. *Earth Glow* faintly lights the
//! dark side (earthshine).
//!
//! Around it: *Glow* (falls off over *Glow Size* px past the limb) and a wide soft *Halo*
//! (*Halo Size* % of the radius, *Halo Tint*), both as bright as the lit part of the disc.
//! *Atmosphere* passes drifting haze in front. *Combine*: Over the layer (whose brightness is
//! *Background* %), Add, Screen, Lighten, Clear Shadow (the unlit side lets the layer through)
//! or the moon alone on transparent. *Phase From Date* takes the phase from a calendar date
//! instead. *Surface Gamma* deepens or flattens the surface, *Edge Softness* blurs the limb,
//! *Sky Color* adds a sky behind, *Halo Color Fringe* splits the halo's colours and
//! *Atmosphere Turbulence* sets how ragged the haze is. *Halo As Ring* draws the halo as a
//! soft-edged ring, and *Earth Glow Color* colours the earthshine.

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
use majestic_core::fill::{coarse_field, grid_step};
use majestic_core::noise::Gradient;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup, slider};
use majestic_core::{Error, Frame, MAX_PIXELS, fast};

pub const PARAMS: &[ParamDef] = &[
    angle("phase", "Lunar Phase", 65.0),
    point("center", "Center", [0.7, 0.3]),
    slider("size", "Size", 160.0, 1.0, 10_000.0, 10.0, 1000.0, 1),
    angle("rotation", "Rotation", -20.0),
    slider("bump", "Bumpiness %", 60.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("contrast", "Contrast %", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
    slider("brightness", "Brightness %", 85.0, 0.0, 1000.0, 0.0, 300.0, 0),
    color("color", "Color", [1.0, 1.0, 1.0, 1.0]),
    slider("earth", "Earth Glow %", 8.0, 0.0, 100.0, 0.0, 50.0, 0),
    slider("glow", "Glow %", 50.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("glowSize", "Glow Size", 40.0, 1.0, 5000.0, 1.0, 300.0, 1),
    slider("halo", "Halo %", 0.0, 0.0, 1000.0, 0.0, 100.0, 0),
    slider("haloSize", "Halo Size %", 150.0, 100.0, 3000.0, 100.0, 1000.0, 0),
    color("haloTint", "Halo Tint", [0.7, 0.8, 1.0, 1.0]),
    slider("atmos", "Atmosphere %", 30.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("atmosSize", "Atmosphere Size", 960.0, 5.0, 10_000.0, 20.0, 1000.0, 1),
    slider("atmosSpeed", "Atmosphere Speed", 1.0, 0.0, 50.0, 0.0, 3.0, 2),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    popup("combine", "Combine", &["Over", "Add", "Screen", "Moon Only", "Lighten", "Clear Shadow"], 0),
    slider("bg", "Background %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    // 1.22.0: the phase of a date, and finer looks.
    checkbox("useDate", "Phase From Date", false),
    slider("year", "Year", 2026.0, 1800.0, 2200.0, 1900.0, 2100.0, 0),
    slider("month", "Month", 12.0, 1.0, 12.0, 1.0, 12.0, 0),
    slider("day", "Day", 25.0, 1.0, 31.0, 1.0, 31.0, 0),
    slider("hour", "Hour (UTC)", 12.0, 0.0, 24.0, 0.0, 24.0, 1),
    slider("gamma", "Surface Gamma", 1.6, 0.1, 10.0, 0.3, 3.0, 2),
    slider("softness", "Edge Softness %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    color("skyColor", "Sky Color", [0.0, 0.0, 0.0, 1.0]),
    slider("fringe", "Halo Color Fringe %", 5.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("turbulence", "Atmosphere Turbulence %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("minute", "Minute", 0.0, -100_000.0, 100_000.0, 0.0, 59.0, 0),
    slider("gmt", "GMT Offset (hours)", 0.0, -14.0, 14.0, -12.0, 12.0, 1),
    color("earthColor", "Earth Glow Color", [1.0, 1.0, 1.0, 1.0]),
    checkbox("haloRing", "Halo As Ring", false),
    slider("haloInner", "Ring Inner Softness %", 15.0, 1.0, 100.0, 1.0, 100.0, 0),
    slider("haloOuter", "Ring Outer Softness %", 30.0, 1.0, 500.0, 1.0, 200.0, 0),
    slider("haloSat", "Halo Saturation %", 100.0, 0.0, 800.0, 0.0, 300.0, 0),
    slider("affectAlpha", "Affect Alpha %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.luna",
    name: "M_Luna",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "A moon: phase, size, rotation, seas and craters, earthshine, glow, halo and passing haze, over the layer or alone.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// The phase (degrees, 0 = new, 180 = full) on a date at `hour` UTC, from the mean length of
/// the lunar month counted from the new moon of 2000-01-06 18:14 UTC (good to about half a day).
pub fn phase_of(year: i32, month: i32, day: i32, hour: f64) -> f64 {
    let (y, m) = if month <= 2 { (year - 1, month + 12) } else { (year, month) };
    let a = (f64::from(y) / 100.0).floor();
    let jd = (365.25 * f64::from(y + 4716)).floor() + (30.6001 * f64::from(m + 1)).floor() + f64::from(day) + 2.0 - a + (a / 4.0).floor() - 1524.5 + hour / 24.0;
    ((jd - 2_451_550.26) / 29.530_588_853).fraction() * 360.0
}

/// Lommel–Seeliger brightness (×2, so a full moon is 1) for incidence cosine `mu0` and view
/// cosine `mu`, with a soft terminator.
pub fn reflect(mu0: f32, mu: f32) -> f32 {
    let lit = fast::clamp((mu0 + 0.03) / 0.08, 0.0, 1.0);
    let m0 = fast::max(mu0, 0.0);
    lit * 2.0 * m0 / fast::max(m0 + mu, 1e-4)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let pct = |id: &str, fb: f64, hi: f64| (fin(p.f(id), fb).clamp(0.0, hi) / 100.0) as f32;
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let c = p.point("center", [w as f64, h as f64]);
    let (cx, cy) = (fin(c[0], w as f64 * 0.7) as f32, fin(c[1], h as f64 * 0.3) as f32);
    let rad = (fin(p.f("size"), 160.0).clamp(1.0, 10_000.0) * s) as f32;
    let degrees = if p.b("useDate") {
        // Local time as hour and minute, the offset taken off to make it UTC.
        let shift = fin(p.f("minute"), 0.0).clamp(-100_000.0, 100_000.0) / 60.0 - fin(p.f("gmt"), 0.0).clamp(-14.0, 14.0);
        let whole = |id: &str, fb: f64, lo: f64, hi: f64| fin(p.f(id), fb).clamp(lo, hi).round() as i32;
        phase_of(whole("year", 2026.0, 1800.0, 2200.0), whole("month", 12.0, 1.0, 12.0), whole("day", 25.0, 1.0, 31.0), fin(p.f("hour"), 12.0).clamp(0.0, 24.0) + shift)
    } else {
        fin(p.f("phase"), 140.0)
    };
    let phase = degrees.to_radians();
    let light = [phase.sin() as f32, 0.0, -phase.cos() as f32];
    let lit_frac = ((1.0 - phase.cos()) / 2.0) as f32;
    let (rs, rc) = fin(p.f("rotation"), -20.0).to_radians().sin_cos();
    let (rs, rc) = (rs as f32, rc as f32);
    let bump = pct("bump", 60.0, 300.0);
    let contrast = pct("contrast", 100.0, 300.0);
    let col = p.color("color");
    let bright = pct("brightness", 85.0, 1000.0);
    let earth = pct("earth", 8.0, 100.0) * 0.12;
    let glow = pct("glow", 25.0, 1000.0) * lit_frac;
    let glow_size = (fin(p.f("glowSize"), 40.0).max(1.0) * s) as f32;
    let halo = pct("halo", 6.0, 1000.0) * lit_frac;
    let halo_r = rad * pct("haloSize", 400.0, 3000.0).max(1.0);
    let halo_sat = pct("haloSat", 100.0, 800.0);
    let tint = p.color("haloTint");
    let grey = (tint[0] + tint[1] + tint[2]) / 3.0;
    let tint = if halo_sat == 1.0 { [tint[0], tint[1], tint[2]] } else { [0, 1, 2].map(|c| fast::max(grey + (tint[c] - grey) * halo_sat, 0.0)) };
    let ring = p.b("haloRing");
    let inner = pct("haloInner", 15.0, 100.0).max(0.01);
    let outer = pct("haloOuter", 30.0, 500.0).max(0.01);
    // A ring around the moon, soft inside and out, peaking at the Halo Size.
    let ring_at = |q: f32| {
        let t = fast::clamp(if q < 1.0 { (q - 1.0 + inner) / inner } else { 1.0 - (q - 1.0) / outer }, 0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let affect = pct("affectAlpha", 100.0, 100.0);
    // Earth Glow's colour relative to the moon's own, since the surface is one channel.
    let earth_col = p.color("earthColor");
    let tinted = earth_col[..3] != [1.0; 3];
    let atmos = pct("atmos", 0.0, 100.0);
    let atmos_size = (fin(p.f("atmosSize"), 200.0).max(5.0) * s) as f32;
    let z = (fin(time, 0.0) * fin(p.f("atmosSpeed"), 0.3)) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let combine = p.e("combine").min(5);
    let gamma = fin(p.f("gamma"), 1.0).clamp(0.1, 10.0) as f32;
    let soft = pct("softness", 0.0, 100.0);
    let sky = p.color("skyColor");
    let sky = [sky[0].max(0.0), sky[1].max(0.0), sky[2].max(0.0)];
    let has_sky = sky != [0.0; 3];
    let fringe = pct("fringe", 0.0, 100.0) * 0.3;
    let turbulence = pct("turbulence", 50.0, 100.0);
    let bg = pct("bg", 100.0, 100.0);

    // The disc's bounding box.
    let x0 = (cx - rad - 1.0).floor().max(0.0) as usize;
    let y0 = (cy - rad - 1.0).floor().max(0.0) as usize;
    let x1 = ((cx + rad + 1.0).ceil().max(0.0) as usize).min(w);
    let y1 = ((cy + rad + 1.0).ceil().max(0.0) as usize).min(h);
    let (bw, bh) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    // The moon in the box: premultiplied colour (light) and coverage.
    let surface = Gradient::new(seed ^ 0x6d6f_6f6e);
    let haze = Gradient::new(seed.wrapping_add(17));
    // Finest surface detail is about rad / 16 px across.
    let step = grid_step(rad / 16.0);
    let moon = coarse_field(bw, bh, step, |bx, by| {
        let (dx, dy) = ((x0 as f32 + bx - cx) / rad, (y0 as f32 + by - cy) / rad);
        // Rotated into the moon's own frame.
        let (u, v) = (dx * rc + dy * rs, -dx * rs + dy * rc);
        let r2 = u * u + v * v;
        if r2 >= 1.0 {
            return [0.0; 4];
        }
        let zz = (1.0 - r2).sqrt();
        let (lon, lat) = (u.atan2(zz), v.clamp(-1.0, 1.0).asin());
        // Seas: large dark patches; fine speckle on top.
        let sea = surface.fbm(lon * 1.3 + 3.1, lat * 1.3 - 1.7, 0.0, 4.0, 0.5);
        let albedo = 1.0 - 0.55 * fast::clamp((sea + 0.04) / 0.22, 0.0, 1.0);
        let albedo = fast::max(0.5 + (albedo - 0.5 + 0.08 * surface.at(lon * 9.0, lat * 9.0, 4.0)) * contrast, 0.0);
        // Relief: the slope of ridged noise (crater rims) tilts the normal.
        let height = |a: f32, b: f32| 1.0 - surface.fbm(a * 6.0, b * 6.0, 9.0, 4.0, 0.5).abs() * 2.0;
        let (e, h0) = (0.02, height(lon, lat));
        let (gx, gy) = ((height(lon + e, lat) - h0) / e, (height(lon, lat + e) - h0) / e);
        let k = bump * 0.02;
        let n = [u - gx * k * zz, v - gy * k * zz, zz];
        let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        let mu0 = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / nl;
        let night = earth * (1.0 - fast::clamp(mu0 * 8.0, 0.0, 1.0));
        let lit = reflect(mu0, zz) + night;
        let mut shade = lit * albedo;
        if gamma != 1.0 {
            shade = fast::max(shade, 0.0).powf(gamma);
        }
        let l = shade * bright;
        // How much of it is earthshine, to give it its own colour.
        [l, if lit > 0.0 { l * night / lit } else { 0.0 }, 0.0, 1.0]
    });
    let atm = (atmos > 0.0).then(|| {
        coarse_field(bw, bh, grid_step(atmos_size / 4.0), |bx, by| {
            let n = haze.fbm((x0 as f32 + bx) / atmos_size + z, (y0 as f32 + by) / atmos_size, z * 0.3, 4.0, turbulence);
            [1.0 - atmos * fast::clamp(0.5 + n * 1.5, 0.0, 1.0), 0.0, 0.0, 0.0]
        })
    });
    let glow_reach = rad + glow_size * 8.0;
    let halo_reach = halo_r * if ring { 1.0 + outer } else { 2.8 };
    // The pixel loop twice over, with and without the finer controls: the interpreter pays for
    // every branch a loop carries, used or not.
    macro_rules! lay {
        ($extra:literal) => {
        majestic_core::par::rows(frame.pixels, w, |yb, band| {
            for (i, px) in band.iter_mut().enumerate() {
                let (x, y) = (i % w, yb + i / w);
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let d = (dx * dx + dy * dy).sqrt();
                // The disc, antialiased over one pixel.
                let (mut m, mut cov, mut shine) = (0.0f32, 0.0f32, 0.0f32);
                if x >= x0 && x < x1 && y >= y0 && y < y1 {
                    let j = (y - y0) * bw + (x - x0);
                    cov = fast::clamp(rad - d + 0.5, 0.0, 1.0);
                    if $extra && soft > 0.0 {
                        cov = fast::min(cov, fast::clamp((rad - d) / (rad * soft * 0.5) + 0.02, 0.0, 1.0));
                    }
                    m = moon.get(j).map_or(0.0, |q| q[0]);
                    if $extra && tinted {
                        shine = moon.get(j).map_or(0.0, |q| q[1]);
                    }
                    if let Some(a) = atm.as_ref().and_then(|a| a.get(j)) {
                        m *= a[0];
                        shine *= a[0];
                    }
                }
                // Light around it.
                let mut g = [0.0f32; 3];
                if glow > 0.0 && d < glow_reach {
                    let k = glow * fast::exp(-(d - rad).max(0.0) / glow_size) * bright;
                    for ch in 0..3 {
                        g[ch] += k * col[ch];
                    }
                }
                if halo > 0.0 && d < halo_reach {
                    let q = d / halo_r;
                    if fringe > 0.0 || ($extra && ring) {
                        // Red reaches a little further than green, blue less.
                        for ch in 0..3 {
                            let q = q / (1.0 + fringe * (1.0 - ch as f32));
                            let shape = if $extra && ring { ring_at(q) } else { fast::exp(-q * q) };
                            g[ch] += halo * shape * bright * tint[ch];
                        }
                    } else {
                        let k = halo * fast::exp(-q * q) * bright;
                        for ch in 0..3 {
                            g[ch] += k * tint[ch];
                        }
                    }
                }
                let mut moon_px = [m * col[0] * cov, m * col[1] * cov, m * col[2] * cov, cov];
                if $extra && tinted {
                    for ch in 0..3 {
                        moon_px[ch] += shine * (earth_col[ch] - 1.0) * col[ch] * cov;
                        moon_px[ch] = fast::max(moon_px[ch], 0.0);
                    }
                }
                let mut base = [px[0] * bg, px[1] * bg, px[2] * bg, px[3]];
                if $extra && has_sky {
                    for ch in 0..3 {
                        base[ch] += sky[ch] * px[3];
                    }
                }
                let mut o = match combine {
                    0 => {
                        let k = 1.0 - cov;
                        [moon_px[0] + base[0] * k, moon_px[1] + base[1] * k, moon_px[2] + base[2] * k, cov + base[3] * k]
                    }
                    1 => [base[0] + moon_px[0], base[1] + moon_px[1], base[2] + moon_px[2], fast::max(base[3], cov)],
                    2 => {
                        let sc = |a: f32, b: f32| a + fast::clamp(b, 0.0, 1.0) * fast::max(1.0 - a, 0.0);
                        [sc(base[0], moon_px[0]), sc(base[1], moon_px[1]), sc(base[2], moon_px[2]), fast::max(base[3], cov)]
                    }
                    4 if $extra => {
                        let lighter = |a: f32, b: f32| fast::max(a, b);
                        [lighter(base[0], moon_px[0]), lighter(base[1], moon_px[1]), lighter(base[2], moon_px[2]), fast::max(base[3], cov)]
                    }
                    // Only as solid as it is bright: the night side lets the layer show.
                    5 if $extra => {
                        let solid = cov * fast::clamp(m * 3.0, 0.0, 1.0);
                        let k = 1.0 - solid;
                        [moon_px[0] + base[0] * k, moon_px[1] + base[1] * k, moon_px[2] + base[2] * k, solid + base[3] * k]
                    }
                    _ => moon_px,
                };
                // Glow and halo are light: screened on (added past white only in Add).
                for ch in 0..3 {
                    o[ch] = if combine == 1 { o[ch] + g[ch] } else { o[ch] + fast::clamp(g[ch], 0.0, 1.0) * fast::max(1.0 - o[ch], 0.0) };
                }
                o[3] = fast::max(o[3], fast::clamp(fast::max(fast::max(g[0], g[1]), g[2]), 0.0, 1.0));
                if $extra && affect < 1.0 {
                    o[3] = px[3] + (o[3] - px[3]) * affect;
                }
                *px = o;
            }
        });
        };
    }
    if has_sky || soft > 0.0 || combine > 3 || ring || tinted || affect < 1.0 {
        lay!(true);
    } else {
        lay!(false);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
