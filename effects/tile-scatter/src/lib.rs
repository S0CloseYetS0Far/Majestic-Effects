//! # M_TileScatter
//!
//! *Tile Motion* **Scramble** jumbles the tiles where they are as they fade. *Tile Shape* other
//! than Squares (hexagons, triangles, diamonds, stars) opens a growing hole in every shape
//! instead, in the same *Order*, with *Shape Angle*, *Softness* and a coloured border.
//!
//! A transition that breaks the layer into a grid of square tiles which leave one after another:
//! they shrink away, fade, fall off the bottom of the frame, flip edge-on like cards, or scatter
//! outwards from a point.
//!
//! ## How it works
//!
//! 1. **Grid.** *Columns* tiles across; the number of rows is chosen so the tiles are as close
//!    to square as the frame allows. Tile edges sit on whole pixels (`x_i = ⌊i·W/columns⌋`), so
//!    a tile that hasn't moved is an exact copy of its pixels.
//! 2. **Start times.** Each tile gets a key `k` in 0–1 from *Order*: its position along
//!    *Direction* across the frame, a random number, or its distance from *Center* (over the
//!    farthest corner's) for From Center (or one minus that, for To Center), **Spiral In**
//!    (ring by ring from the border inwards, round each ring clockwise) or **Snake** (row by
//!    row, alternately left to right and back, 1.20.0). *Randomness* blends
//!    in a per-tile random number: `k' = (1 − r)·k + r·random`. With `D` the *Tile Duration*
//!    (each tile's share of the transition), the tile's own progress at transition progress `p`
//!    is `t = clamp((p − k'·(1 − D)) / D, 0, 1)`. Every tile has `t = 0` at `p = 0` and `t = 1`
//!    at `p = 1` (because `k'·(1 − D) ≤ 1 − D`), so the ends are exact.
//! 3. **Motion.** With `e = 3t² − 2t³` (smoothstep), a tile is drawn with the affine map
//!    `screen = centre + offset + M·(source − centre)`, `M = s·R(θ)·Q`:
//!    * **Shrink**: scale `s = 1 − e`, turning by `θ = Rotation·e`.
//!    * **Fade**: opacity `1 − e`.
//!    * **Fall**: `offset = (drift·t, t²·(H + 2·diagonal))`: constant acceleration, as under
//!      gravity, far enough that every tile has left the frame at `t = 1`; turning by
//!      `Rotation·t`.
//!    * **Flip**: a card turning on an axis across *Direction*: `Q = I + (cos(π t/2) − 1)·a·aᵀ`
//!      squashes the tile along the direction vector `a`, and its colour darkens by
//!      `0.35 + 0.65·cos(π t/2)` as it turns away from the light.
//!    * **Scatter**: the tile flies away from *Center* along the line through its centre,
//!      `offset = (1 − (1 − t)²)·(frame diagonal + 2·tile diagonal)·spread`, turning by
//!      `Rotation·t`.
//!
//!    Each tile turns one way or the other, and by 0.5–1.5 × Rotation, picked at random.
//! 4. **Drawing.** Tiles still at rest are copied. The moving ones are drawn over them in order
//!    of progress (the farthest along on top) by inverse mapping: each pixel of the tile's
//!    bounding box on screen is taken back through `M⁻¹` into the tile, sampled bilinearly
//!    (clamped to the tile, so neighbouring tiles don't bleed in) and laid "over" what's
//!    there. Antialiasing: along each tile axis, the coverage is the overlap of the pixel
//!    (one pixel wide) with the tile's extent on screen; the distance from an edge in screen
//!    pixels is the distance in tile pixels over the length of the matching row of `M⁻¹`
//!    (the gradient of that tile coordinate on screen), which is exact for an affine map.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
// Tests may unwrap and panic: a failing test is supposed to stop.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::fast::Fraction as _;
use majestic_core::fast;
use majestic_core::noise::{hash2, hash32, unit};
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider,
};
use majestic_core::sample::bilinear;
use majestic_core::transition::{PROGRESS, keep, progress, threshold};
use majestic_core::{Error, Frame, Image, MAX_PIXELS};

pub const STYLES: &[&str] = &["Shrink", "Fade", "Fall", "Flip", "Scatter", "Scramble"];
pub const SHAPES: &[&str] = &["Squares", "Hexagons", "Triangles", "Diamonds", "Stars"];
pub const ORDERS: &[&str] = &["Direction", "Random", "From Center", "To Center", "Spiral In", "Snake"];

pub const PARAMS: &[ParamDef] = &[
    PROGRESS,
    popup("style", "Tile Motion", STYLES, 0),
    slider("columns", "Columns", 12.0, 1.0, 200.0, 1.0, 64.0, 0),
    popup("order", "Order", ORDERS, 0),
    angle("direction", "Direction", 90.0),
    point("center", "Center", [0.5, 0.5]),
    // Percent.
    slider("randomness", "Randomness", 30.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Percent of the whole transition each tile takes.
    slider("duration", "Tile Duration", 40.0, 1.0, 100.0, 1.0, 100.0, 1),
    angle("rotation", "Rotation", 90.0),
    slider("seed", "Seed", 1.0, 0.0, 100_000.0, 0.0, 1000.0, 0),
    popup("transition", "Transition", &["Tiles Leave", "Tiles Arrive"], 0),
    slider("tileHeight", "Tile Height %", 100.0, 5.0, 1000.0, 10.0, 400.0, 0),
    slider("slow", "Slow In / Out %", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
    // 1.23.0: shapes other than squares open as growing holes.
    popup("tileShape", "Tile Shape", SHAPES, 0),
    angle("shapeAngle", "Shape Angle", 0.0),
    slider("shapeSoftness", "Shape Softness %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Layer pixels.
    slider("borderWidth", "Shape Border Width", 0.0, 0.0, 1000.0, 0.0, 50.0, 1),
    color("borderColor", "Shape Border Color", [0.75, 0.0, 0.0, 1.0]),
    // Added in 1.24.
    slider("shapeGlow", "Shape Glow %", 0.0, 0.0, 1000.0, 0.0, 300.0, 0),
    slider("shapeGlowWidth", "Shape Glow Width", 20.0, 1.0, 2000.0, 1.0, 100.0, 1),
    color("shapeGlowColor", "Shape Glow Color", [1.0, 1.0, 1.0, 1.0]),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.tilescatter",
    name: "M_TileScatter",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Tile transition: the layer breaks into a grid of tiles that shrink, fade, fall, flip or scatter away one after another.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Shrink,
    Fade,
    Fall,
    Flip,
    Scatter,
    Scramble,
}

/// A tile: its pixel rectangle, its own progress and three random numbers.
#[derive(Clone, Copy, Debug)]
struct Tile {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    t: f32,
    rand: [f32; 3],
}

/// The overlap of a pixel centred `d` screen pixels from the tile's centre line with a tile
/// `2·half` pixels wide, 0–1 (both measured along one tile axis).
#[inline(always)]
fn overlap(d: f32, half: f32) -> f32 {
    let hi = fast::min(d + 0.5, half);
    let lo = fast::max(d - 0.5, -half);
    fast::clamp(hi - lo, 0.0, 1.0)
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mut prog = progress(p.f("progress"));
    // Arriving is leaving played backwards: the tiles gather until the layer is whole.
    if p.e("transition") == 1 {
        prog = 1.0 - prog;
    }
    let slow = p.f("slow");
    if slow.is_finite() && slow > 0.0 {
        let k = (slow.min(100.0) / 100.0) as f32;
        prog += (prog * prog * (3.0 - 2.0 * prog) - prog) * k;
    }
    if w == 0 || h == 0 || prog <= 0.0 {
        return Ok(());
    }
    if prog >= 1.0 {
        frame.pixels.fill([0.0; 4]);
        return Ok(());
    }
    let style = match p.e("style") {
        1 => Style::Fade,
        2 => Style::Fall,
        3 => Style::Flip,
        4 => Style::Scatter,
        5 => Style::Scramble,
        _ => Style::Shrink,
    };

    // Grid with whole-pixel edges.
    let cols = (p.f("columns").round() as usize).clamp(1, w);
    let tall = p.f("tileHeight");
    let tall = if tall.is_finite() { tall.clamp(5.0, 1000.0) / 100.0 } else { 1.0 };
    let rows = ((h as f64 * cols as f64 / w as f64 / tall).round() as usize).clamp(1, h.min(4000));
    let xb: Vec<usize> = (0..=cols).map(|i| i * w / cols).collect();
    let yb: Vec<usize> = (0..=rows).map(|j| j * h / rows).collect();

    // Order keys.
    let (wf, hf) = (w as f32, h as f32);
    let c = p.point("center", [w as f64, h as f64]);
    let c = if c[0].is_finite() && c[1].is_finite() {
        [c[0].clamp(-1e7, 1e7) as f32, c[1].clamp(-1e7, 1e7) as f32]
    } else {
        [wf / 2.0, hf / 2.0]
    };
    let a = p.f("direction").to_radians();
    let a = if a.is_finite() { a } else { 0.0 };
    let along = [a.sin() as f32, -a.cos() as f32];
    let corners = [[0.0, 0.0], [wf, 0.0], [0.0, hf], [wf, hf]];
    let us = corners.map(|q| q[0] * along[0] + q[1] * along[1]);
    let u_min = us.iter().cloned().fold(f32::MAX, f32::min);
    let u_max = us.iter().cloned().fold(f32::MIN, f32::max);
    let inv_extent = 1.0 / fast::max(u_max - u_min, 1e-3);
    let r_max = corners
        .iter()
        .map(|q| ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt())
        .fold(1e-3, f32::max);
    let order = p.e("order");
    let rnd = (p.f("randomness") / 100.0) as f32;
    let dur = fast::clamp((p.f("duration") / 100.0) as f32, 0.01, 1.0);
    let seed = p.f("seed") as u32;

    // When the tile at column `i`, row `j` (centre `cx`, `cy`) starts, 0–1.
    let key = |i: usize, j: usize, cols: usize, rows: usize, cx: f32, cy: f32, random: f32| {
        let dist = || ((cx - c[0]).powi(2) + (cy - c[1]).powi(2)).sqrt() / r_max;
        let k = match order {
            4 => {
                let ring = i.min(j).min(cols - 1 - i).min(rows - 1 - j) as f32;
                let rings = cols.min(rows).div_ceil(2).max(1) as f32;
                let a = ((cy - hf / 2.0).atan2(cx - wf / 2.0) / std::f32::consts::TAU).fraction();
                (ring + a) / rings
            }
            5 => {
                let ii = if j % 2 == 1 { cols - 1 - i } else { i };
                (j * cols + ii) as f32 / (cols * rows).max(1) as f32
            }
            1 => random,
            2 => dist(),
            3 => 1.0 - dist(),
            _ => (cx * along[0] + cy * along[1] - u_min) * inv_extent,
        };
        fast::clamp(k + (random - k) * rnd, 0.0, 1.0)
    };

    let shape = p.e("tileShape").min(SHAPES.len() - 1);
    if shape > 0 {
        let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
        let px = |v: f64, hi: f64| fin(v * frame.scale, 0.0).clamp(0.0, hi) as f32;
        let lattice = Lattice::new(shape, fast::max(wf / cols as f32, 2.0), (fin(p.f("shapeAngle"), 0.0) % 360.0) as f32, c);
        let soft = (fin(p.f("shapeSoftness"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
        let border = px(p.f("borderWidth"), 4000.0) / lattice.size;
        let paint = p.color("borderColor").map(|v| if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 });
        let glow = (fin(p.f("shapeGlow"), 0.0).clamp(0.0, 1000.0) / 100.0) as f32;
        // The halo's half width, as a part of a tile.
        let halo = if glow > 0.0 { fast::min(px(p.f("shapeGlowWidth"), 2000.0) / lattice.size, 1.0) } else { 0.0 };
        let shine = p.color("shapeGlowColor").map(|v| if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 });
        // One pixel, as a part of a tile: the softest a hard edge gets.
        let aa = 2.0 / lattice.size;
        majestic_core::par::rows(frame.pixels, w, |y0, band| {
            for (n, o) in band.iter_mut().enumerate() {
                let (x, y) = ((n % w) as f32 + 0.5, (y0 + n / w) as f32 + 0.5);
                let (r, centre, cell) = lattice.at(x, y);
                let gx = (centre[0] / lattice.size).floor().clamp(0.0, (cols - 1) as f32) as usize;
                let gy = (centre[1] / lattice.size).floor().clamp(0.0, (rows - 1) as f32) as usize;
                let random = unit(hash2(cell[0] as u32, cell[1] as u32, seed));
                let k = key(gx, gy, cols, rows, centre[0], centre[1], random);
                let t = fast::clamp((prog - k * (1.0 - dur)) / dur, 0.0, 1.0);
                if t <= 0.0 {
                    continue;
                }
                let edge = fast::max(soft, aa);
                let th = threshold(t, 0.5 * edge + fast::max(border, halo));
                let d = r - th;
                let kept = if t >= 1.0 { 0.0 } else { keep(d, edge) };
                let a0 = o[3];
                *o = o.map(|v| v * kept);
                if border > 0.0 && t < 1.0 {
                    let line = keep(0.5 * border - (d - 0.5 * border).abs(), edge) * fast::min(paint[3], 1.0) * a0;
                    for c in 0..3 {
                        o[c] += (paint[c] * a0 - o[c]) * line;
                    }
                    o[3] += (a0 - o[3]) * line;
                }
                if halo > 0.0 && t < 1.0 {
                    let k = fast::max(1.0 - (d - 0.5 * border).abs() / halo, 0.0);
                    let g = glow * k * k * a0;
                    if g > 0.0 {
                        for c in 0..3 {
                            o[c] += shine[c] * g;
                        }
                        o[3] = fast::max(o[3], fast::min(g, 1.0));
                    }
                }
            }
        });
        return Ok(());
    }

    let mut tiles = Vec::with_capacity(cols * rows);
    for j in 0..rows {
        for i in 0..cols {
            let (x0, x1, y0, y1) = (xb[i], xb[i + 1], yb[j], yb[j + 1]);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let hsh = hash2(i as u32, j as u32, seed);
            let rand = [
                unit(hsh),
                unit(hash32(hsh ^ 0x68e3_1da4)),
                unit(hash32(hsh ^ 0xb529_7a4d)),
            ];
            let (cx, cy) = ((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5);
            let k = key(i, j, cols, rows, cx, cy, rand[0]);
            let t = fast::clamp((prog - k * (1.0 - dur)) / dur, 0.0, 1.0);
            tiles.push(Tile {
                x0,
                x1,
                y0,
                y1,
                t,
                rand,
            });
        }
    }

    let src = Image::from_pixels(w, h, frame.pixels);
    // The farthest along on top (in place: many columns make many tiles).
    tiles.sort_unstable_by(|a, b| a.t.total_cmp(&b.t).then((a.y0, a.x0).cmp(&(b.y0, b.x0))));
    let rot = p.f("rotation").to_radians();
    let rot = if rot.is_finite() {
        rot.clamp(-1e4, 1e4) as f32
    } else {
        0.0
    };
    let frame_diag = (wf * wf + hf * hf).sqrt();
    // Each band of rows draws its own rows of every tile, in the same order.
    majestic_core::par::rows(frame.pixels, w, |b0, band| {
        band.fill([0.0; 4]);
        let b1 = b0 + band.len() / w;
        // Tiles at rest: exact copies.
        for tile in tiles.iter().filter(|t| t.t <= 0.0) {
            for y in tile.y0.max(b0)..tile.y1.min(b1) {
                let r = y * w + tile.x0..y * w + tile.x1;
                if let (Some(dst), Some(s)) = (band.get_mut(r.start - b0 * w..r.end - b0 * w), src.data.get(r)) {
                    dst.copy_from_slice(s);
                }
            }
        }
        for tile in tiles.iter().filter(|t| t.t > 0.0 && t.t < 1.0) {
            draw_tile(band, b0, w, h, &src, tile, style, rot, along, c, hf, frame_diag);
        }
    });
    Ok(())
}

/// A pattern of equal shapes, `size` px across, turned about `c`.
struct Lattice {
    shape: usize,
    size: f32,
    sin: f32,
    cos: f32,
    c: [f32; 2],
    /// Stars: 1 / the value at the farthest point of a cell.
    norm: f32,
}

impl Lattice {
    fn new(shape: usize, size: f32, degrees: f32, c: [f32; 2]) -> Lattice {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut l = Lattice { shape, size, sin, cos, c, norm: 1.0 };
        if shape == 4 {
            // The cell's corners and edge middles: the last points a growing star reaches.
            let far = (0..=16)
                .flat_map(|i| {
                    let t = i as f32 / 16.0 - 0.5;
                    [[t, -0.5], [t, 0.5], [-0.5, t], [0.5, t]]
                })
                .map(|q| star(q[0], q[1]))
                .fold(1e-3, fast::max);
            l.norm = 1.0 / far;
        }
        l
    }

    /// For point (`x`, `y`): how far out in its shape it is (0 centre, 1 rim), the shape's
    /// centre and its grid cell.
    #[inline(always)]
    fn at(&self, x: f32, y: f32) -> (f32, [f32; 2], [i32; 2]) {
        let (dx, dy) = ((x - self.c[0]) / self.size, (y - self.c[1]) / self.size);
        let (u, v) = (dx * self.cos + dy * self.sin, dy * self.cos - dx * self.sin);
        let (r, mid, cell) = match self.shape {
            // Hexagons: the nearer of two staggered grids of centres.
            1 => {
                let row = 3f32.sqrt();
                let near = |ox: f32, oy: f32| {
                    let (i, j) = ((u - ox).round(), ((v - oy) / row).round());
                    let mid = [i + ox, j * row + oy];
                    let (a, b) = (u - mid[0], v - mid[1]);
                    (a * a + b * b, mid, [2 * i as i32 + i32::from(ox != 0.0), 2 * j as i32 + i32::from(oy != 0.0)])
                };
                let (a, b) = (near(0.0, 0.0), near(0.5, row / 2.0));
                let best = if a.0 <= b.0 { a } else { b };
                let (a, b) = ((u - best.1[0]).abs(), (v - best.1[1]).abs());
                (2.0 * fast::max(a, 0.5 * a + 0.866_025 * b), best.1, best.2)
            }
            // Triangles: a skewed grid cut along its diagonals.
            2 => {
                let tall = 0.866_025;
                let n = v / tall;
                let m = u - 0.5 * n;
                let (i, j) = (m.floor(), n.floor());
                let (a, b) = (m - i, n - j);
                let upper = a + b > 1.0;
                let least = if upper { (a + b - 1.0).min(1.0 - a).min(1.0 - b) } else { (1.0 - a - b).min(a).min(b) };
                let third = if upper { 2.0 / 3.0 } else { 1.0 / 3.0 };
                let (mm, mn) = (i + third, j + third);
                (1.0 - 3.0 * least, [mm + 0.5 * mn, mn * tall], [2 * i as i32 + i32::from(upper), j as i32])
            }
            // Diamonds: squares on the slant.
            3 => {
                let (m, n) = (u + v, u - v);
                let (i, j) = (m.floor(), n.floor());
                let r = 2.0 * fast::max((m - i - 0.5).abs(), (n - j - 0.5).abs());
                let (mm, mn) = (i + 0.5, j + 0.5);
                (r, [(mm + mn) / 2.0, (mm - mn) / 2.0], [i as i32, j as i32])
            }
            _ => {
                let (i, j) = (u.floor(), v.floor());
                let mid = [i + 0.5, j + 0.5];
                (star(u - mid[0], v - mid[1]) * self.norm, mid, [i as i32, j as i32])
            }
        };
        let back = [
            self.c[0] + (mid[0] * self.cos - mid[1] * self.sin) * self.size,
            self.c[1] + (mid[0] * self.sin + mid[1] * self.cos) * self.size,
        ];
        (fast::clamp(r, 0.0, 1.0), back, cell)
    }
}

/// A five-pointed star's "radius" of offset (`x`, `y`): 1 on the unit star (valleys at half).
#[inline(always)]
fn star(x: f32, y: f32) -> f32 {
    let r = (x * x + y * y).sqrt();
    let phi = fast::atan2_turns(x, -y) * 5.0;
    let f = phi - phi.floor();
    let theta = fast::min(f, 1.0 - f) / 5.0;
    let (cos, sin) = (fast::sin_turns(theta + 0.25), fast::sin_turns(theta));
    // The edge from the tip (1, 0) to the valley ½·(cos 36°, sin 36°).
    r * (cos + sin * (1.0 - 0.5 * 0.809_017) / (0.5 * 0.587_785))
}

/// Draw one moving tile (see the crate documentation, steps 3 and 4).
#[allow(clippy::too_many_arguments)] // The tile's whole setup; a struct would only rename it.
fn draw_tile(
    band: &mut [[f32; 4]],
    b0: usize,
    w: usize,
    h: usize,
    src: &Image,
    tile: &Tile,
    style: Style,
    rot: f32,
    along: [f32; 2],
    center: [f32; 2],
    hf: f32,
    frame_diag: f32,
) {
    let t = tile.t;
    let e = t * t * (3.0 - 2.0 * t);
    let (tw, th) = ((tile.x1 - tile.x0) as f32, (tile.y1 - tile.y0) as f32);
    let (cx, cy) = (tile.x0 as f32 + tw * 0.5, tile.y0 as f32 + th * 0.5);
    let tile_diag = (tw * tw + th * th).sqrt();
    let turn = rot * if tile.rand[1] < 0.5 { -1.0 } else { 1.0 } * (0.5 + tile.rand[2]);
    let (mut s, mut squash, mut theta, mut off, mut alpha, mut shade) =
        (1.0f32, 1.0f32, 0.0f32, [0.0f32; 2], 1.0f32, 1.0f32);
    match style {
        Style::Shrink => {
            s = 1.0 - e;
            theta = turn * e;
        }
        Style::Fade => alpha = 1.0 - e,
        Style::Fall => {
            off = [
                (tile.rand[2] - 0.5) * tw * t,
                t * t * (hf + 2.0 * tile_diag),
            ];
            theta = turn * t;
        }
        Style::Flip => {
            squash = fast::sin_turns(0.25 * (1.0 - t)); // cos(π t / 2)
            shade = 0.35 + 0.65 * squash;
        }
        Style::Scatter => {
            let (vx, vy) = (cx - center[0], cy - center[1]);
            let len = (vx * vx + vy * vy).sqrt();
            let dir = if len > 1e-3 {
                [vx / len, vy / len]
            } else {
                // Right at the centre: any way out.
                let a = tile.rand[1];
                [fast::sin_turns(a + 0.25), fast::sin_turns(a)]
            };
            let dist = (1.0 - (1.0 - t) * (1.0 - t))
                * (frame_diag + 2.0 * tile_diag)
                * (1.0 + 0.5 * tile.rand[2]);
            off = [dir[0] * dist, dir[1] * dist];
            theta = turn * t;
        }
        Style::Scramble => {
            // Tiles jumble up where they are and fade.
            off = [(tile.rand[1] - 0.5) * 4.0 * tw * e, (tile.rand[2] - 0.5) * 4.0 * th * e];
            alpha = 1.0 - e;
        }
    }
    if alpha <= 0.0 || s <= 1e-4 || squash <= 1e-4 {
        return;
    }
    // M = s·R(θ)·Q with Q = I + (squash − 1)·a·aᵀ.
    let (sin, cos) = theta.sin_cos();
    let k = squash - 1.0;
    let q = [
        [1.0 + k * along[0] * along[0], k * along[0] * along[1]],
        [k * along[0] * along[1], 1.0 + k * along[1] * along[1]],
    ];
    let r = [[cos, -sin], [sin, cos]];
    let m = [
        [
            s * (r[0][0] * q[0][0] + r[0][1] * q[1][0]),
            s * (r[0][0] * q[0][1] + r[0][1] * q[1][1]),
        ],
        [
            s * (r[1][0] * q[0][0] + r[1][1] * q[1][0]),
            s * (r[1][0] * q[0][1] + r[1][1] * q[1][1]),
        ],
    ];
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    if !det.is_finite() || det.abs() < 1e-8 {
        return;
    }
    let inv = [
        [m[1][1] / det, -m[0][1] / det],
        [-m[1][0] / det, m[0][0] / det],
    ];
    // Screen pixels per tile pixel across each tile axis (1 / |∇ tile coordinate|).
    let gx = (inv[0][0] * inv[0][0] + inv[0][1] * inv[0][1]).sqrt();
    let gy = (inv[1][0] * inv[1][0] + inv[1][1] * inv[1][1]).sqrt();
    let (sx_px, sy_px) = (1.0 / fast::max(gx, 1e-12), 1.0 / fast::max(gy, 1e-12));
    // Half sizes on screen along each tile axis.
    let (half_x, half_y) = (0.5 * tw * sx_px, 0.5 * th * sy_px);
    let centre = [cx + off[0], cy + off[1]];

    // Bounding box on screen.
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for (u, v) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        let (u, v) = (u * tw, v * th);
        let p = [
            centre[0] + m[0][0] * u + m[0][1] * v,
            centre[1] + m[1][0] * u + m[1][1] * v,
        ];
        for i in 0..2 {
            lo[i] = fast::min(lo[i], p[i]);
            hi[i] = fast::max(hi[i], p[i]);
        }
    }
    if !(lo[0] < w as f32 && lo[1] < h as f32 && hi[0] > 0.0 && hi[1] > 0.0) {
        return;
    }
    let bx0 = fast::max(lo[0] - 1.0, 0.0) as usize;
    let by0 = fast::max(lo[1] - 1.0, 0.0) as usize;
    let bx1 = (fast::min(hi[0] + 1.0, w as f32) as usize).min(w);
    let by1 = (fast::min(hi[1] + 1.0, h as f32) as usize).min(h);
    let (sx_lo, sx_hi) = (tile.x0 as f64 + 0.5, tile.x1 as f64 - 0.5);
    let (sy_lo, sy_hi) = (tile.y0 as f64 + 0.5, tile.y1 as f64 - 0.5);
    for y in by0.max(b0)..by1.min(b0 + band.len() / w) {
        let yc = y as f32 + 0.5 - centre[1];
        let xc0 = bx0 as f32 + 0.5 - centre[0];
        // Tile coordinates (relative to its centre) of the row's first pixel, then stepped.
        let mut u = inv[0][0] * xc0 + inv[0][1] * yc;
        let mut v = inv[1][0] * xc0 + inv[1][1] * yc;
        let Some(row) = band.get_mut((y - b0) * w + bx0..(y - b0) * w + bx1) else {
            continue;
        };
        for o in row.iter_mut() {
            let cov_x = overlap(u.abs() * sx_px, half_x);
            let cov_y = overlap(v.abs() * sy_px, half_y);
            let cov = cov_x * cov_y * alpha;
            if cov > 0.0 {
                let sp = bilinear(
                    src,
                    ((cx + u) as f64).clamp(sx_lo, sx_hi),
                    ((cy + v) as f64).clamp(sy_lo, sy_hi),
                );
                let a = sp[3] * cov;
                let inv_a = 1.0 - a;
                let g = cov * shade;
                *o = [
                    sp[0] * g + o[0] * inv_a,
                    sp[1] * g + o[1] * inv_a,
                    sp[2] * g + o[2] * inv_a,
                    a + o[3] * inv_a,
                ];
            }
            u += inv[0][0];
            v += inv[1][0];
        }
    }
}

#[cfg(test)]
mod tests;
