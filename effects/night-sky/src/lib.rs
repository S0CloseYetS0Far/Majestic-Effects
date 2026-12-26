//! # M_NightSky
//!
//! The night sky as seen from *Latitude* / *Longitude* at a date and time (*Year*, *Month*,
//! *Day*, *Hour*, *Minute*, local time at *GMT Offset*), looking towards *Azimuth* (0° north,
//! 90° east) at *Altitude* above the horizon, with a *Field Of View* across the frame.
//!
//! * **Stars**: the brightest stars from their real positions ([`BRIGHT`], J2000 right
//!   ascension / declination, rounded: about 90 stars, enough for Orion, the Big Dipper,
//!   Cassiopeia, the Southern Cross, Scorpius and the other well-known shapes), plus thousands of
//!   fainter stars scattered over the sphere (seeded, fixed on the sky) with the real
//!   brightness distribution (about three times as many per magnitude fainter), down to
//!   *Magnitude Limit*. Brightness is `10^(−0.2·(m − 2))` (compressed like a camera's tone curve so faint stars show); dimmer near the horizon (air mass).
//! * **Where they are**: Greenwich sidereal time from the Julian date (`GMST = 280.46061837° +
//!   360.98564736629° · (JD − 2451545)`), plus the longitude; each star's hour angle and
//!   declination turned into east / north / up, then projected through a pinhole camera
//!   (gnomonic projection). Stars below the horizon are hidden.
//! * **Look**: *Star Size*, *Size By Magnitude*, *Star Brightness* and *Saturation*; stars brighter
//!   than *Glare Magnitude* get a *Glare* halo (*Glare Size*, *Glare Color*) and *Streaks*
//!   (*Count*, *Length*, *Rotation*, their own magnitude by *Streak Magnitude Shift*);
//!   *Twinkle* flickers each star on its own at *Twinkle Speed*.
//! * **Milky Way**: a glow along the galactic plane (north galactic pole at α 192.86°,
//!   δ +27.13°), brightest towards the galactic centre and mottled with noise.
//! * *Time Lapse*: sky seconds per layer second (3600 turns the sky an hour every second).
//!   *Combine*: Screen or Add over the layer, or the stars alone on black.
//! * *Location* picks a city in place of Latitude, Longitude and GMT Offset. *Glare Height*
//!   squashes the halos, *Streak Symmetry* shortens some rays, *Twinkling Stars* sets how many
//!   twinkle and *Flicker* adds sudden dips.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fill::{coarse_field, grid_step};
use majestic_core::noise::{Gradient, hash2, unit};
use majestic_core::finish::{LIGHT};
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, popup, slider, join};
use majestic_core::{Error, Frame, MAX_PIXELS, fast, par};

const OWN: &[ParamDef] = &[
    slider("latitude", "Latitude", 42.3, -90.0, 90.0, -90.0, 90.0, 2),
    slider("longitude", "Longitude", -71.1, -180.0, 180.0, -180.0, 180.0, 2),
    slider("gmt", "GMT Offset (hours)", -5.0, -14.0, 14.0, -12.0, 12.0, 1),
    slider("year", "Year", 2026.0, 1800.0, 2200.0, 1900.0, 2100.0, 0),
    slider("month", "Month", 12.0, 1.0, 12.0, 1.0, 12.0, 0),
    slider("day", "Day", 15.0, 1.0, 31.0, 1.0, 31.0, 0),
    slider("hour", "Hour", 21.0, 0.0, 23.0, 0.0, 23.0, 0),
    slider("minute", "Minute", 0.0, -100_000.0, 100_000.0, 0.0, 1440.0, 1),
    slider("timeLapse", "Time Lapse (sky s per s)", 0.0, -100_000.0, 100_000.0, 0.0, 3600.0, 0),
    slider("altitude", "Altitude", 35.0, -90.0, 90.0, -10.0, 90.0, 1),
    slider("azimuth", "Azimuth", 180.0, -360.0, 720.0, 0.0, 360.0, 1),
    slider("fov", "Field Of View", 90.0, 5.0, 170.0, 10.0, 150.0, 1),
    slider("magLimit", "Magnitude Limit", 6.0, 0.0, 8.0, 1.0, 7.5, 2),
    slider("starSize", "Star Size", 1.4, 0.3, 20.0, 0.5, 5.0, 2),
    slider("starBright", "Star Brightness %", 100.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("glare", "Glare %", 50.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("glareMag", "Glare Magnitude", 1.5, -2.0, 6.0, -1.5, 4.0, 2),
    slider("streaks", "Streaks %", 30.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("twinkle", "Twinkle %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("milkyWay", "Milky Way %", 40.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("combine", "Combine", &["Screen", "Add", "Stars Only", "Difference", "Overlay", "Multiply"], 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];
// 1.22.0, after the shared controls (their place in saved projects).
const MORE: &[ParamDef] = &[
    slider("varySize", "Size By Magnitude %", 100.0, 0.0, 500.0, 0.0, 200.0, 0),
    slider("starSat", "Star Saturation %", 100.0, 0.0, 800.0, 0.0, 300.0, 0),
    slider("glareSize", "Glare Size %", 100.0, 5.0, 2000.0, 10.0, 400.0, 0),
    color("glareColor", "Glare Color", [1.0, 1.0, 1.0, 1.0]),
    slider("streakCount", "Streak Count", 8.0, 0.0, 8.0, 0.0, 8.0, 0),
    slider("streakLength", "Streak Length %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    angle("streakTurn", "Streak Rotation", 0.0),
    slider("streakMag", "Streak Magnitude Shift", 1.5, -8.0, 8.0, -3.0, 3.0, 2),
    slider("twinkleSpeed", "Twinkle Speed %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    popup("location", "Location", CITY_NAMES, 0),
    slider("glareHeight", "Glare Height %", 100.0, 5.0, 1000.0, 10.0, 300.0, 0),
    slider("symmetry", "Streak Symmetry %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("twinklers", "Twinkling Stars %", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flicker", "Flicker %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("flickerSpeed", "Flicker Speed %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + LIGHT.len() + MORE.len() }>(&[OWN, LIGHT, MORE]);

/// The cities of *Location* (the first entry keeps Latitude, Longitude and GMT Offset).
pub const CITY_NAMES: &[&str] = &[
    "Custom", "Anchorage", "Astana", "Beijing", "Boston", "Cairo", "Caracas", "Chicago", "Hong Kong", "Istanbul", "Johannesburg", "Lagos", "Lima", "London",
    "Los Angeles", "Madrid", "Mexico City", "Moscow", "Mumbai", "Nairobi", "New York City", "Nuuk", "Perth", "Punta Arenas", "Rio de Janeiro", "Sydney", "Tokyo",
];
/// Latitude, longitude and standard-time GMT offset of each city after "Custom".
const CITIES: &[[f64; 3]] = &[
    [61.22, -149.9, -9.0], [51.17, 71.45, 5.0], [39.9, 116.41, 8.0], [42.36, -71.06, -5.0], [30.04, 31.24, 2.0], [10.48, -66.9, -4.0], [41.88, -87.63, -6.0],
    [22.32, 114.17, 8.0], [41.01, 28.98, 3.0], [-26.2, 28.05, 2.0], [6.52, 3.38, 1.0], [-12.05, -77.04, -5.0], [51.51, -0.13, 0.0], [34.05, -118.24, -8.0],
    [40.42, -3.7, 1.0], [19.43, -99.13, -6.0], [55.76, 37.62, 3.0], [19.08, 72.88, 5.5], [-1.29, 36.82, 3.0], [40.71, -74.01, -5.0], [64.18, -51.72, -2.0],
    [-31.95, 115.86, 8.0], [-53.16, -70.92, -3.0], [-22.91, -43.17, -3.0], [-33.87, 151.21, 10.0], [35.68, 139.69, 9.0],
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.nightsky",
    name: "M_NightSky",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "The night sky for a place, date and time: real bright-star positions, faint stars, the Milky Way, glare, streaks and twinkle.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Bright stars: right ascension (hours), declination (degrees), visual magnitude (J2000,
/// rounded to about 0.01 h / 0.1°).
pub const BRIGHT: &[(f32, f32, f32)] = &[
    // Orion
    (5.919, 7.41, 0.50), (5.242, -8.20, 0.13), (5.419, 6.35, 1.64), (5.533, -0.30, 2.23), (5.604, -1.20, 1.69),
    (5.679, -1.94, 1.77), (5.796, -9.67, 2.09), (5.585, 9.93, 3.39),
    // Canis Major, Canis Minor
    (6.752, -16.72, -1.46), (6.977, -28.97, 1.50), (7.140, -26.39, 1.83), (6.378, -17.96, 1.98), (7.402, -29.30, 2.45),
    (7.655, 5.22, 0.34),
    // Gemini, Taurus, Auriga
    (7.755, 28.03, 1.14), (7.577, 31.89, 1.58), (6.629, 16.40, 1.93), (4.599, 16.51, 0.85), (5.438, 28.61, 1.65),
    (3.791, 24.11, 2.87), (5.278, 46.00, 0.08), (5.992, 44.95, 1.90),
    // Leo, Virgo, Boötes, Hydra, Corona Borealis
    (10.140, 11.97, 1.35), (11.818, 14.57, 2.13), (10.333, 19.84, 2.01), (11.235, 20.52, 2.56), (13.420, -11.16, 0.97),
    (14.261, 19.18, -0.05), (9.460, -8.66, 1.98), (15.578, 26.71, 2.23),
    // Scorpius, Sagittarius, Ophiuchus
    (16.490, -26.43, 1.06), (17.560, -37.10, 1.62), (17.622, -43.00, 1.86), (16.006, -22.62, 2.29), (16.091, -19.81, 2.56),
    (16.836, -34.29, 2.29), (17.708, -39.03, 2.41), (18.403, -34.38, 1.85), (18.921, -26.30, 2.05), (19.043, -29.88, 2.60),
    (18.350, -29.83, 2.70), (18.466, -25.42, 2.81), (17.582, 12.56, 2.08),
    // Summer triangle: Lyra, Cygnus, Aquila
    (18.616, 38.78, 0.03), (18.835, 33.36, 3.50), (20.690, 45.28, 1.25), (20.370, 40.26, 2.23), (19.512, 27.96, 3.05),
    (20.770, 33.97, 2.48), (19.750, 45.13, 2.87), (19.846, 8.87, 0.76), (19.771, 10.61, 2.72), (19.922, 6.41, 3.71),
    // Ursa Major (Big Dipper), Ursa Minor, Draco
    (11.062, 61.75, 1.79), (11.031, 56.38, 2.37), (11.897, 53.69, 2.44), (12.257, 57.03, 3.31), (12.900, 55.96, 1.77),
    (13.399, 54.93, 2.27), (13.792, 49.31, 1.86), (2.530, 89.26, 1.98), (14.845, 74.16, 2.08), (15.345, 71.83, 3.05),
    (17.943, 51.49, 2.23),
    // Cassiopeia, Perseus, Andromeda, Pegasus, Aries
    (0.675, 56.54, 2.24), (0.153, 59.15, 2.28), (0.945, 60.72, 2.47), (1.430, 60.24, 2.68), (1.907, 63.67, 3.35),
    (3.405, 49.86, 1.79), (3.136, 40.96, 2.12), (0.140, 29.09, 2.06), (1.162, 35.62, 2.05), (2.065, 42.33, 2.10),
    (23.079, 15.21, 2.49), (23.063, 28.08, 2.42), (0.221, 15.18, 2.83), (21.736, 9.88, 2.39), (2.120, 23.46, 2.00),
    // Southern sky: Fomalhaut, Achernar, Carina, Vela, Crux, Centaurus, Grus
    (22.961, -29.62, 1.16), (1.629, -57.24, 0.46), (6.399, -52.70, -0.74), (8.375, -59.51, 1.86), (9.220, -69.72, 1.67),
    (8.159, -47.34, 1.83), (8.745, -54.71, 1.96), (12.443, -63.10, 0.77), (12.795, -59.69, 1.25), (12.519, -57.11, 1.63),
    (12.252, -58.75, 2.79), (14.660, -60.83, -0.27), (14.064, -60.37, 0.61), (14.111, -36.37, 2.06), (22.137, -46.96, 1.74),
];

/// The Julian date of a calendar date and universal time (hours), Meeus' algorithm.
pub fn julian(year: i32, month: i32, day: f64, ut_hours: f64) -> f64 {
    let (y, m) = if month <= 2 { (year - 1, month + 12) } else { (year, month) };
    let a = (f64::from(y) / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * f64::from(y + 4716)).floor() + (30.6001 * f64::from(m + 1)).floor() + day + b - 1524.5 + ut_hours / 24.0
}

/// Local sidereal time (radians) at Julian date `jd` and east longitude `lon` (degrees).
pub fn sidereal(jd: f64, lon: f64) -> f64 {
    (280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0) + lon).rem_euclid(360.0).to_radians()
}

/// The unit vector of right ascension `ra` and declination `dec` (radians), equatorial frame.
pub fn equatorial(ra: f64, dec: f64) -> [f64; 3] {
    [dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin()]
}

/// The rows of the matrix from equatorial vectors to local east / north / up, for local
/// sidereal time `lst` and latitude `lat` (radians).
pub fn to_local(lst: f64, lat: f64) -> [[f64; 3]; 3] {
    let (sl, cl) = lst.sin_cos();
    let (sp, cp) = lat.sin_cos();
    [[-sl, cl, 0.0], [-sp * cl, -sp * sl, cp], [cp * cl, cp * sl, sp]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A pinhole camera in the local frame: forward, right and up vectors, focal length (px).
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub f: [f64; 3],
    pub r: [f64; 3],
    pub u: [f64; 3],
    pub focal: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Camera {
    pub fn new(alt: f64, az: f64, fov: f64, w: usize, h: usize) -> Camera {
        let (sa, ca) = alt.sin_cos();
        let (sz, cz) = az.sin_cos();
        let f = [ca * sz, ca * cz, sa];
        let r = [cz, -sz, 0.0];
        let u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
        Camera { f, r, u, focal: (w as f64 / 2.0) / (fov / 2.0).tan(), cx: w as f64 / 2.0, cy: h as f64 / 2.0 }
    }

    /// Where local direction `v` lands in the frame, if in front of the camera.
    pub fn project(&self, v: [f64; 3]) -> Option<[f64; 2]> {
        let z = dot(v, self.f);
        if z <= 1e-3 {
            return None;
        }
        Some([self.cx + dot(v, self.r) / z * self.focal, self.cy - dot(v, self.u) / z * self.focal])
    }

    /// The local direction seen at frame point (`x`, `y`).
    pub fn ray(&self, x: f64, y: f64) -> [f64; 3] {
        let (a, b) = ((x - self.cx) / self.focal, (self.cy - y) / self.focal);
        let v = [0, 1, 2].map(|i| self.f[i] + self.r[i] * a + self.u[i] * b);
        let n = dot(v, v).sqrt().max(1e-9);
        v.map(|c| c / n)
    }
}

/// Faint stars: how many to scatter for a magnitude limit (about 5000 at 6.5, like the sky).
fn faint_count(limit: f32) -> usize {
    ((5000.0 * 3f32.powf(limit - 6.5)) as usize).clamp(0, 20_000)
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::light(frame, p, time, PARAMS, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let combine = p.e("combine").min(2);
    if combine == 2 {
        frame.pixels.fill([0.0, 0.0, 0.0, 1.0]);
    }
    if w == 0 || h == 0 {
        return Ok(());
    }
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let city = p.e("location").checked_sub(1).and_then(|i| CITIES.get(i));
    let lat = city.map_or_else(|| fin(p.f("latitude"), 42.3), |c| c[0]).clamp(-90.0, 90.0).to_radians();
    let lon = city.map_or_else(|| fin(p.f("longitude"), -71.1), |c| c[1]).clamp(-180.0, 180.0);
    let minutes = fin(p.f("hour"), 21.0).clamp(0.0, 23.0) * 60.0
        + fin(p.f("minute"), 0.0)
        + fin(p.f("timeLapse"), 0.0) * fin(time, 0.0) / 60.0;
    let ut = minutes / 60.0 - city.map_or_else(|| fin(p.f("gmt"), -5.0), |c| c[2]).clamp(-14.0, 14.0);
    let jd = julian(fin(p.f("year"), 2026.0).round() as i32, fin(p.f("month"), 12.0).clamp(1.0, 12.0).round() as i32, fin(p.f("day"), 15.0).clamp(1.0, 31.0).round(), ut);
    let m = to_local(sidereal(jd, lon), lat);
    let local = |c: [f64; 3]| [dot(m[0], c), dot(m[1], c), dot(m[2], c)];
    let cam = Camera::new(
        fin(p.f("altitude"), 35.0).clamp(-90.0, 90.0).to_radians(),
        fin(p.f("azimuth"), 180.0).to_radians(),
        fin(p.f("fov"), 90.0).clamp(5.0, 170.0).to_radians(),
        w,
        h,
    );
    let pct = |id: &str, fb: f64, hi: f64| (fin(p.f(id), fb).clamp(0.0, hi) / 100.0) as f32;
    let limit = fin(p.f("magLimit"), 6.0).clamp(0.0, 8.0) as f32;
    let size = (fin(p.f("starSize"), 1.4).clamp(0.3, 20.0) * s) as f32;
    let bright = pct("starBright", 100.0, 1000.0);
    let glare = pct("glare", 50.0, 1000.0);
    let glare_mag = fin(p.f("glareMag"), 1.5) as f32;
    let streaks = pct("streaks", 30.0, 1000.0);
    let twinkle = pct("twinkle", 40.0, 100.0);
    let mw = pct("milkyWay", 40.0, 400.0);
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let vary = pct("varySize", 100.0, 500.0) * 0.35;
    let sat = pct("starSat", 100.0, 800.0);
    let glare_size = pct("glareSize", 100.0, 2000.0).max(0.05);
    let tint = p.color("glareColor");
    let count = fin(p.f("streakCount"), 4.0).clamp(0.0, 8.0).round() as usize;
    let long = pct("streakLength", 100.0, 2000.0);
    let turn = fin(p.f("streakTurn"), 0.0).rem_euclid(360.0) as f32 / 360.0;
    let streak_mag = glare_mag + fin(p.f("streakMag"), 0.0).clamp(-8.0, 8.0) as f32;
    let rate = pct("twinkleSpeed", 100.0, 2000.0);
    let tall = pct("glareHeight", 100.0, 1000.0).max(0.05);
    let symmetry = pct("symmetry", 100.0, 100.0);
    let twinklers = pct("twinklers", 100.0, 100.0);
    let flicker = pct("flicker", 0.0, 100.0);
    let flicker_rate = pct("flickerSpeed", 100.0, 2000.0);
    // Direction and length of each ray (below 100 % symmetry, some are shorter).
    let rays: Vec<[f32; 3]> = (0..count)
        .map(|k| {
            let t = turn + k as f32 / count as f32;
            let reach = 1.0 - (1.0 - symmetry) * unit(hash2(k as u32, 0x5e7, seed));
            [majestic_core::fast::sin_turns(t), -majestic_core::fast::sin_turns(t + 0.25), reach.max(0.02)]
        })
        .collect();
    // Scale of the frame, so glare and streaks keep their look at any size.
    let unit_px = w.max(h) as f32 / 1000.0;
    let mut light = vec![[0.0f32; 3]; w * h];
    // Every dot, halo and streak to draw, in order.
    let mut splats: Vec<(f32, f32, f32, [f32; 3], Shape)> = Vec::new();

    // The Milky Way: a glow on the galactic plane, on a coarse grid (it is smooth).
    if mw > 0.0 {
        let ngp = equatorial(192.859f64.to_radians(), 27.128f64.to_radians());
        let gc = equatorial(266.405f64.to_radians(), (-28.936f64).to_radians());
        let noise = Gradient::new(seed ^ 0x6d77);
        // Back from local to equatorial: the transpose.
        let inv = |v: [f64; 3]| [m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2], m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2], m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2]];
        let field = coarse_field(w, h, grid_step(w.min(h) as f32 / 40.0), |x, y| {
            let v = cam.ray(f64::from(x), f64::from(y));
            if v[2] < 0.0 {
                return [0.0; 4];
            }
            let c = inv(v);
            let b = dot(c, ngp) as f32;
            let band = fast::exp(-(b / 0.17) * (b / 0.17));
            if band < 0.003 {
                return [0.0; 4];
            }
            let core = 0.45 + 0.55 * dot(c, gc).max(0.0) as f32;
            let n = noise.fbm(c[0] as f32 * 6.0, c[1] as f32 * 6.0, c[2] as f32 * 6.0, 4.0, 0.55);
            let k = band * core * fast::clamp(0.45 + n * 1.2, 0.0, 1.2) * mw * 0.09 * (v[2] as f32 * 4.0).min(1.0);
            [k * 0.85, k * 0.9, k, 0.0]
        });
        par::each(&mut light, |i, o| {
            let q = field[i];
            *o = [q[0], q[1], q[2]];
        });
    }

    // The stars: (local direction, magnitude, index for twinkle).
    let mut stars: Vec<([f64; 3], f32, u32)> = Vec::new();
    for (i, &(ra, dec, mag)) in BRIGHT.iter().enumerate() {
        if mag <= limit {
            stars.push((local(equatorial(f64::from(ra) * 15.0f64.to_radians(), f64::from(dec).to_radians())), mag, i as u32));
        }
    }
    for k in 0..faint_count(limit) as u32 {
        let hh = hash2(k, 0x5a9, seed);
        let z = unit(hh) * 2.0 - 1.0;
        let a = unit(hash2(k, 0x5b1, seed)) * std::f32::consts::TAU;
        let rr = (1.0 - z * z).max(0.0).sqrt();
        let c = [f64::from(rr * a.cos()), f64::from(rr * a.sin()), f64::from(z)];
        // P(m) ∝ 3^m: m = limit + ln(u) / ln 3, never brighter than magnitude 3.
        let mag = (limit + unit(hash2(k, 0x5c3, seed)).max(1e-6).ln() / 3f32.ln()).max(3.0);
        stars.push((local(c), mag, 1000 + k));
    }
    let t = fin(time, 0.0) as f32;
    for (v, mag, idx) in stars {
        if v[2] < -0.02 {
            continue;
        }
        let Some([px, py]) = cam.project(v) else { continue };
        // Air mass: dimmer towards the horizon.
        let ext = fast::clamp((v[2] as f32 + 0.02) * 6.0, 0.0, 1.0);
        // Brightness compressed from the true 10^(−0.4 m) (a camera's tone curve), so the faint
        // stars still show: magnitude 2 → 1, 4 → 0.4, 6 → 0.16.
        let mut b = 10f32.powf(-0.2 * (mag - 2.0)) * bright * ext;
        if twinkle > 0.0 && (twinklers >= 1.0 || unit(hash2(idx, 0x7e3, seed)) < twinklers) {
            let ph = unit(hash2(idx, 0x7e1, seed));
            let fq = 6.0 + 10.0 * unit(hash2(idx, 0x7e2, seed));
            let fq = fq * rate;
            let n = majestic_core::fast::sin_turns(t * fq + ph) * 0.5 + majestic_core::fast::sin_turns(t * fq * 1.7 + ph * 3.0) * 0.5;
            b *= 1.0 + twinkle * 0.45 * n;
        }
        if flicker > 0.0 {
            // Sudden dips, a new draw thirty times a second.
            let beat = (f64::from(t) * 30.0 * f64::from(flicker_rate)).floor() as i64 as u32;
            b *= 1.0 - flicker * unit(hash2(idx ^ 0x5f1c, beat, seed));
        }
        if b < 0.002 {
            continue;
        }
        let (px, py) = (px as f32, py as f32);
        // Core: a Gaussian dot, bigger for bright stars.
        let r = size * (1.0 + (2.0 - mag).max(0.0) * vary);
        let peak = b.min(4.0);
        let mut colour = star_colour(idx);
        if sat != 1.0 {
            let grey = (colour[0] + colour[1] + colour[2]) / 3.0;
            colour = colour.map(|c| (grey + (c - grey) * sat).max(0.0));
        }
        let sig2 = (r * 0.5).max(0.35).powi(2);
        splats.push((px, py, r * 2.0 + 1.0, colour, Shape::Core { peak, sig2 }));
        let colour = [colour[0] * tint[0], colour[1] * tint[1], colour[2] * tint[2]];
        if mag < glare_mag && glare > 0.0 {
            let g = (glare_mag - mag).min(3.0) / 3.0;
            let gr = 6.0 * unit_px * (1.0 + g * 2.0) * glare_size;
            let reach = gr * 4.0;
            // Windowed to reach exactly 0 at its edge (no visible box).
            splats.push((px, py, reach, colour, Shape::Halo { g, gr }));
        }
        if mag < streak_mag && streaks > 0.0 && count > 0 && long > 0.0 {
            let g = (streak_mag - mag).min(3.0) / 3.0;
            let len = 30.0 * unit_px * (0.5 + g * 1.5) * long;
            splats.push((px, py, len, colour, Shape::Streaks { g }));
        }
    }
    // Thousands of big halos and streaks in a tiny preview: only the brightest that a plug-in
    // has time for.
    let cost = |q: &(f32, f32, f32, [f32; 3], Shape)| match q.4 {
        Shape::Streaks { .. } => fast::min(q.2 * 2.0, h as f32) * (count * (count + 2)) as f32 * 8.0,
        Shape::Halo { gr, .. } if gr < 48.0 => fast::min(q.2 * 2.0, w as f32) * fast::min(q.2 * 2.0 * tall, h as f32) * 4.0,
        _ => 0.0,
    };
    let mut all: f32 = splats.iter().map(cost).sum();
    let most = (w * h) as f32 * 300.0;
    if cfg!(target_arch = "wasm32") && all > most {
        let shine = |q: &(f32, f32, f32, [f32; 3], Shape)| match q.4 {
            Shape::Streaks { g } | Shape::Halo { g, .. } => g,
            Shape::Core { .. } => f32::MAX,
        };
        splats.sort_by(|a, b| shine(b).total_cmp(&shine(a)));
        while all > most
            && let Some(q) = splats.pop()
        {
            all -= cost(&q);
        }
    }
    // A very wide halo is smooth: it is drawn on a smaller copy of the frame and added back.
    let shrink_of = |shape: &Shape| match shape {
        Shape::Halo { gr, .. } if *gr >= 48.0 => (((*gr / 24.0) as usize).max(1)).next_power_of_two().min(32),
        _ => 1,
    };
    for shrink in [2usize, 4, 8, 16, 32] {
        if !splats.iter().any(|q| shrink_of(&q.4) == shrink) {
            continue;
        }
        let (sw, sh) = (w.div_ceil(shrink), h.div_ceil(shrink));
        let mut small = vec![[0.0f32; 3]; sw * sh];
        let k = shrink as f32;
        par::rows(&mut small, sw, |by, band| {
            let end = by + band.len() / sw;
            for &(px, py, radius, colour, shape) in &splats {
                let Shape::Halo { g, gr } = shape else { continue };
                if shrink_of(&shape) != shrink {
                    continue;
                }
                let (x0, x1) = (((px - radius) / k).floor().max(0.0) as usize, (((px + radius) / k).ceil().max(0.0) as usize + 1).min(sw));
                let (y0, y1) = (((py - radius * tall) / k).floor().max(0.0) as usize, (((py + radius * tall) / k).ceil().max(0.0) as usize + 1).min(sh));
                for y in y0.max(by)..y1.min(end) {
                    for x in x0..x1 {
                        let (dx, dy) = ((x as f32 + 0.5) * k - px, ((y as f32 + 0.5) * k - py) / tall);
                        let d = (dx * dx + dy * dy).sqrt();
                        let win = (1.0 - d / radius).max(0.0);
                        if win <= 0.0 {
                            continue;
                        }
                        let v = glare * g * 0.3 * fast::exp(-d / gr) * win * win;
                        if let Some(o) = band.get_mut((y - by) * sw + x) {
                            for c in 0..3 {
                                o[c] += v * colour[c];
                            }
                        }
                    }
                }
            }
        });
        par::each(&mut light, |i, o| {
            let fx = (((i % w) as f32 + 0.5) / k - 0.5).max(0.0);
            let fy = (((i / w) as f32 + 0.5) / k - 0.5).max(0.0);
            let (x0, y0) = ((fx as usize).min(sw - 1), (fy as usize).min(sh - 1));
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            for c in 0..3 {
                let top = small[y0 * sw + x0][c] * (1.0 - tx) + small[y0 * sw + x1][c] * tx;
                let low = small[y1 * sw + x0][c] * (1.0 - tx) + small[y1 * sw + x1][c] * tx;
                o[c] += top * (1.0 - ty) + low * ty;
            }
        });
    }
    par::rows(&mut light, w, |by, band| {
        let end = by + band.len() / w;
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for &(px, py, radius, colour, shape) in &splats {
            if shrink_of(&shape) > 1 {
                continue;
            }
            let up = match shape {
                Shape::Halo { .. } => radius * tall,
                _ => radius,
            };
            let (x0, x1) = ((px - radius).floor().max(0.0) as usize, ((px + radius).ceil().max(0.0) as usize).min(w));
            let (y0, y1) = ((py - up).floor().max(0.0) as usize, ((py + up).ceil().max(0.0) as usize).min(h));
            for y in y0.max(by)..y1.min(end) {
                let dy = y as f32 + 0.5 - py;
                spans.clear();
                if matches!(shape, Shape::Streaks { .. }) {
                    // Only the pixels near a ray's line can be lit: the columns within 3 px of
                    // each ray on this row, merged so none is drawn twice.
                    for d in &rays {
                        let (lo, hi) = if d[1].abs() < 1e-3 {
                            if dy.abs() > 3.0 {
                                continue;
                            }
                            (-radius, radius)
                        } else {
                            // across = dx·d1 − dy·d0 within ±3.
                            let (a, b) = ((dy * d[0] - 3.0) / d[1], (dy * d[0] + 3.0) / d[1]);
                            (a.min(b), a.max(b))
                        };
                        let from = (px + lo - 1.0).max(x0 as f32) as usize;
                        let to = ((px + hi + 1.0).max(0.0) as usize).min(x1);
                        if to > from {
                            spans.push((from, to));
                        }
                    }
                    spans.sort_unstable();
                    let mut n = 0;
                    for i in 0..spans.len() {
                        if n > 0 && spans[i].0 <= spans[n - 1].1 {
                            spans[n - 1].1 = spans[n - 1].1.max(spans[i].1);
                        } else {
                            spans[n] = spans[i];
                            n += 1;
                        }
                    }
                    spans.truncate(n);
                } else {
                    spans.push((x0, x1));
                }
                for &(from, to) in &spans {
                    for x in from..to {
                        let dx = x as f32 + 0.5 - px;
                        let k = match shape {
                            Shape::Core { peak, sig2 } => peak * fast::exp(-(dx * dx + dy * dy) / (2.0 * sig2)),
                            Shape::Halo { g, gr } => {
                                let dy = dy / tall;
                                let d = (dx * dx + dy * dy).sqrt();
                                let win = (1.0 - d / radius).max(0.0);
                                glare * g * 0.3 * fast::exp(-d / gr) * win * win
                            }
                            Shape::Streaks { g } => {
                                let mut best = 0.0f32;
                                for d in &rays {
                                    let along = dx * d[0] + dy * d[1];
                                    let across = dx * d[1] - dy * d[0];
                                    if along >= 0.0 && across * across < 9.0 {
                                        best = best.max((1.0 - along / (radius * d[2])).max(0.0).powi(2) * fast::exp(-across * across / 0.8));
                                    }
                                }
                                streaks * g * 0.6 * best
                            }
                        };
                        if k > 0.0
                            && let Some(o) = band.get_mut((y - by) * w + x)
                        {
                            for c in 0..3 {
                                o[c] += k * colour[c];
                            }
                        }
                    }
                }
            }
        }
    });
    par::each(frame.pixels, |i, px| {
        let l = light[i];
        let a = fast::clamp(fast::max(fast::max(l[0], l[1]), l[2]), 0.0, 1.0);
        if combine == 1 {
            for c in 0..3 {
                px[c] += l[c];
            }
        } else {
            for c in 0..3 {
                px[c] += fast::clamp(l[c], 0.0, 1.0) * fast::max(1.0 - px[c], 0.0);
            }
        }
        px[3] = fast::max(px[3], a);
    });
    Ok(())
}

/// What a splat draws around its star.
#[derive(Clone, Copy)]
enum Shape {
    Core { peak: f32, sig2: f32 },
    Halo { g: f32, gr: f32 },
    Streaks { g: f32 },
}

/// A star's colour: mostly white, some bluish, some warm (by index).
fn star_colour(idx: u32) -> [f32; 3] {
    match hash2(idx, 0xc01, 0) % 6 {
        0 => [0.75, 0.85, 1.0],
        1 => [1.0, 0.85, 0.65],
        2 => [1.0, 0.95, 0.85],
        _ => [1.0, 1.0, 1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::Image;
    use majestic_core::params::{flat_len, manifest_json, validate, with};

    #[test]
    fn manifest_is_what_effectcraft_accepts() {
        validate(&DEF).unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
        assert_eq!(v["name"], "M_NightSky");
        assert_eq!(flat_len(PARAMS), flat_len(OWN) + flat_len(LIGHT) + flat_len(MORE));
    }

    #[test]
    fn star_streak_and_glare_controls_work() {
        let go = |set: &[(&str, &[f64])], t: f64| {
            let mut img = Image::new(320, 200);
            let base: &[(&str, &[f64])] = &[("combine", &[2.0]), ("azimuth", &[120.0]), ("altitude", &[30.0]), ("fov", &[70.0])];
            let flat = with(PARAMS, [320.0, 200.0], &[base, set].concat());
            let mut frame = Frame { width: 320, height: 200, pixels: &mut img.data, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), t).unwrap();
            img
        };
        let plain = go(&[], 0.4);
        for (id, v) in [("varySize", 0.0), ("starSat", 0.0), ("glareSize", 300.0), ("streakCount", 6.0), ("streakLength", 300.0), ("streakTurn", 30.0), ("streakMag", 2.0), ("twinkleSpeed", 300.0)] {
            assert_ne!(go(&[(id, &[v])], 0.4), plain, "{id}");
        }
        assert_ne!(go(&[("glareColor", &[1.0, 0.0, 0.0, 1.0])], 0.4), plain);
        for (id, v) in [("location", 13.0), ("glareHeight", 30.0), ("symmetry", 30.0), ("twinklers", 0.0), ("flicker", 100.0)] {
            assert_ne!(go(&[(id, &[v])], 0.4), plain, "{id}");
        }
        assert_ne!(go(&[("flicker", &[100.0]), ("flickerSpeed", &[30.0])], 0.4), go(&[("flicker", &[100.0])], 0.4));
        // Huge halos go through the smaller copy.
        assert_ne!(go(&[("glareSize", &[2000.0])], 0.4), plain);
        assert_eq!(CITY_NAMES.len(), CITIES.len() + 1);
        for (w, h) in [(0, 0), (1, 1)] {
            let mut img = Image::new(w, h);
            let flat = with(PARAMS, [w as f64, h as f64], &[("streakCount", &[f64::NAN]), ("glareSize", &[1e30]), ("streakLength", &[1e30])]);
            let mut frame = Frame { width: w, height: h, pixels: &mut img.data, scale: 1.0 };
            render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        }
    }

    #[test]
    fn julian_date_and_sidereal_time_match_known_values() {
        // J2000.0: 2000-01-01 12:00 UT = JD 2451545.0, GMST 280.46°.
        assert!((julian(2000, 1, 1.0, 12.0) - 2_451_545.0).abs() < 1e-9);
        assert!((sidereal(2_451_545.0, 0.0).to_degrees() - 280.460_618).abs() < 1e-4);
    }

    #[test]
    fn polaris_stands_at_the_observers_latitude_due_north() {
        // Polaris (α 2.53 h, δ +89.26°) from 42.3° N at any time: altitude ≈ 42°, azimuth ≈ 0.
        for jd in [2_461_000.25, 2_461_000.6] {
            let m = to_local(sidereal(jd, -71.1), 42.3f64.to_radians());
            let c = equatorial(2.53 * 15f64.to_radians(), 89.26f64.to_radians());
            let v = [dot(m[0], c), dot(m[1], c), dot(m[2], c)];
            let alt = v[2].asin().to_degrees();
            assert!((alt - 42.3).abs() < 1.0, "{alt}");
            assert!(v[0].abs() < 0.02 && v[1] > 0.7);
        }
    }

    #[test]
    fn the_camera_round_trips_and_stars_render() {
        let cam = Camera::new(0.6, 2.0, 1.4, 320, 200);
        let v = cam.ray(100.0, 60.0);
        let q = cam.project(v).unwrap();
        assert!((q[0] - 100.0).abs() < 1e-6 && (q[1] - 60.0).abs() < 1e-6);
        let mut img = Image::new(320, 200);
        let flat = with(PARAMS, [320.0, 200.0], &[("combine", &[2.0]), ("twinkle", &[0.0])]);
        let mut frame = Frame { width: 320, height: 200, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        let lit = img.data.iter().filter(|p| p[0] > 0.2).count();
        assert!(lit > 20, "stars drawn: {lit}");
        // Looking straight down: below the horizon, no stars (and no Milky Way).
        let mut down = Image::new(64, 64);
        let flat = with(PARAMS, [64.0, 64.0], &[("combine", &[2.0]), ("altitude", &[-90.0]), ("fov", &[60.0])]);
        let mut frame = Frame { width: 64, height: 64, pixels: &mut down.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        assert!(down.data.iter().all(|p| p[0] == 0.0));
    }
}

#[cfg(test)]
mod dump {
    use super::*;
    use majestic_core::Image;
    use majestic_core::params::with;

    /// `MAJESTIC_DUMP=<folder>`: Orion rising in the east-south-east on a December evening.
    #[test]
    fn dump_orion() {
        let Ok(dir) = std::env::var("MAJESTIC_DUMP") else { return };
        let (w, h) = (640usize, 400usize);
        let mut img = Image::new(w, h);
        let flat = with(PARAMS, [w as f64, h as f64], &[("combine", &[2.0]), ("azimuth", &[120.0]), ("altitude", &[30.0]), ("fov", &[70.0]), ("twinkle", &[0.0])]);
        let mut frame = Frame { width: w, height: h, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), 0.0).unwrap();
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for p in &img.data {
            for c in 0..3 {
                out.push((p[c].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            }
        }
        std::fs::write(format!("{dir}/orion.ppm"), out).unwrap();
    }
}
