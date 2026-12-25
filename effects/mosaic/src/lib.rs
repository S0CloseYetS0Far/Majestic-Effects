//! # M_Mosaic
//!
//! Cuts the picture into cells.
//!
//! * **Squares**: each square shows the average colour of the pixels it covers (exact: summed
//!   in one pass over the picture).
//! * **Hexagons**: pointy-top hexagons *Size* wide (the nearest centre by cube-coordinate
//!   rounding), coloured by the average of seven samples across the cell.
//! * **Fly's Eye** (squares, hexagons or circles): each cell is a little lens showing the picture
//!   around its centre, *Lens View %* of a cell wide (300 % = three cells' worth squeezed into
//!   one; negative values turn the image upside down, as a real lens does). Circles leave the
//!   corners as gap.
//!
//! *Gap* draws grout lines between cells in *Gap Color*. *Grid Origin* moves the grid.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, color, point, popup, slider};
use majestic_core::sample::{Edge, Padded};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

pub const MODES: &[&str] = &["Squares", "Hexagons", "Fly's Eye: Squares", "Fly's Eye: Hexagons", "Fly's Eye: Circles", "Roman Tile"];

pub const PARAMS: &[ParamDef] = &[
    popup("mode", "Cells", MODES, 0),
    slider("size", "Size", 40.0, 2.0, 5000.0, 4.0, 300.0, 1),
    point("origin", "Grid Origin", [0.5, 0.5]),
    slider("lens", "Lens View % (Fly's Eye)", 300.0, -2000.0, 2000.0, -600.0, 600.0, 0),
    slider("gap", "Gap", 0.0, 0.0, 500.0, 0.0, 20.0, 1),
    color("gapColor", "Gap Color", [0.0, 0.0, 0.0, 1.0]),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // Roman Tile (1.20.0)
    slider("vary", "Vary Shape %", 35.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("tileHeight", "Tile Height %", 50.0, 0.0, 200.0, 0.0, 100.0, 0),
    angle("light", "Light Angle", 315.0),
    slider("roughness", "Roughness %", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("cracks", "Cracked Tiles %", 10.0, 0.0, 100.0, 0.0, 100.0, 0),
    slider("seed", "Random Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
];

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.mosaic",
    name: "M_Mosaic",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Square or hexagon mosaics and fly's-eye lens grids (squares, hexagons, circles), with grout gaps.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

const SQRT3: f32 = 1.732_050_8;

/// The centre of the pointy-top hexagon (width `size`, centred on the origin's lattice)
/// containing `p`, and how far `p` is from that hexagon's edge (pixels, ≥ 0 inside).
pub fn hex_cell(p: [f32; 2], size: f32) -> ([f32; 2], f32) {
    let r = size / SQRT3; // centre-to-corner
    let q = (SQRT3 / 3.0 * p[0] - p[1] / 3.0) / r;
    let rr = (2.0 / 3.0 * p[1]) / r;
    // Cube rounding.
    let (x, z) = (q, rr);
    let y = -x - z;
    let (mut rx, ry, mut rz) = (x.round(), y.round(), z.round());
    let (dx, dy, dz) = ((rx - x).abs(), (ry - y).abs(), (rz - z).abs());
    if dx > dy && dx > dz {
        rx = -ry - rz;
    } else if dy <= dz {
        rz = -rx - ry;
    }
    let c = [r * SQRT3 * (rx + rz / 2.0), r * 1.5 * rz];
    let d = [p[0] - c[0], p[1] - c[1]];
    // Distance to the edge: the apothem minus the largest projection on the three edge normals.
    let apothem = size / 2.0;
    let proj = [d[0].abs(), (d[0] * 0.5 + d[1] * SQRT3 / 2.0).abs(), (d[0] * 0.5 - d[1] * SQRT3 / 2.0).abs()];
    (c, apothem - proj[0].max(proj[1]).max(proj[2]))
}

pub fn render(frame: &mut Frame, p: &Params, _time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let size = (fin(p.f("size"), 40.0).max(2.0) * s).max(1.0) as f32;
    let lens = (fin(p.f("lens"), 300.0).clamp(-2000.0, 2000.0) / 100.0) as f32;
    let gap = (fin(p.f("gap"), 0.0).max(0.0) * s) as f32 / 2.0;
    let gc = p.color("gapColor");
    let gap_px: Px = [gc[0] * gc[3], gc[1] * gc[3], gc[2] * gc[3], gc[3]];
    let o = p.point("origin", [w as f64, h as f64]);
    let (ox, oy) = (o[0] as f32, o[1] as f32);
    let mode = p.e("mode").min(MODES.len() - 1);
    if mode == 5 {
        roman(frame, p, size, gap, gap_px, mix);
        return Ok(());
    }
    let orig = Image::from_pixels(w, h, frame.pixels);

    // Squares: the exact average of each cell, summed once.
    let (cols, rows, x0, y0) = {
        let x0 = ox - ((ox / size).ceil()) * size;
        let y0 = oy - ((oy / size).ceil()) * size;
        (((w as f32 - x0) / size).ceil() as usize + 1, ((h as f32 - y0) / size).ceil() as usize + 1, x0, y0)
    };
    let cell_of = |x: f32, y: f32| -> (usize, usize) {
        (((x - x0) / size).floor().max(0.0) as usize, ((y - y0) / size).floor().max(0.0) as usize)
    };
    let mut avg: Vec<Px> = Vec::new();
    if mode == 0 {
        // A row of cells per job: each cell's sum keeps its row-major order of additions.
        avg = majestic_core::par::jobs(rows, |row| {
            let mut sum = vec![[0.0f64; 5]; cols];
            for y in (0..h).filter(|&y| cell_of(0.0, y as f32 + 0.5).1 == row) {
                for x in 0..w {
                    let (cx, _) = cell_of(x as f32 + 0.5, y as f32 + 0.5);
                    if let (Some(s), Some(px)) = (sum.get_mut(cx), orig.data.get(y * w + x)) {
                        for k in 0..4 {
                            s[k] += f64::from(px[k]);
                        }
                        s[4] += 1.0;
                    }
                }
            }
            sum.iter().map(|s| if s[4] > 0.0 { [0, 1, 2, 3].map(|k| (s[k] / s[4]) as f32) } else { [0.0; 4] }).collect::<Vec<Px>>()
        })
        .concat();
    }
    // Squares only read the cell averages.
    let src = (mode != 0).then(|| Padded::new(&orig, Edge::Repeat));
    let at = |x: f32, y: f32| src.as_ref().map_or([0.0; 4], |s| s.at(x, y));
    majestic_core::par::rows(frame.pixels, w, |yb, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32 + 0.5, (yb + i / w) as f32 + 0.5);
            let (val, edge_dist): (Px, f32) = match mode {
                0 => {
                    let (cx, cy) = cell_of(x, y);
                    let fx = (x - x0) - cx as f32 * size;
                    let fy = (y - y0) - cy as f32 * size;
                    let d = fx.min(size - fx).min(fy).min(size - fy);
                    (avg.get(cy * cols + cx).copied().unwrap_or(*px), d)
                }
                1 | 3 => {
                    let (c, d) = hex_cell([x - ox, y - oy], size);
                    let (cx, cy) = (c[0] + ox, c[1] + oy);
                    if mode == 3 {
                        (at(cx + (x - cx) * lens, cy + (y - cy) * lens), d)
                    } else {
                        let r = size * 0.3;
                        let mut acc = at(cx, cy);
                        for k in 0..6 {
                            let a = k as f32 * std::f32::consts::FRAC_PI_3;
                            let q = at(cx + r * a.cos(), cy + r * a.sin());
                            for j in 0..4 {
                                acc[j] += q[j];
                            }
                        }
                        (acc.map(|v| v / 7.0), d)
                    }
                }
                _ => {
                    let (cx, cy) = cell_of(x, y);
                    let ccx = x0 + (cx as f32 + 0.5) * size;
                    let ccy = y0 + (cy as f32 + 0.5) * size;
                    let (dx, dy) = (x - ccx, y - ccy);
                    let d = if mode == 4 {
                        size / 2.0 - (dx * dx + dy * dy).sqrt()
                    } else {
                        size / 2.0 - dx.abs().max(dy.abs())
                    };
                    (at(ccx + dx * lens, ccy + dy * lens), d)
                }
            };
            // Grout (and the corners of circles).
            let solid = if mode == 4 { gap.max(0.0) } else { gap };
            let mut v = val;
            if solid > 0.0 || mode == 4 {
                let t = ((edge_dist - solid) + 0.5).clamp(0.0, 1.0);
                for k in 0..4 {
                    v[k] = gap_px[k] + (v[k] - gap_px[k]) * t;
                }
            }
            let before = *px;
            for k in 0..4 {
                px[k] = before[k] + (v[k] - before[k]) * mix;
            }
        }
    });
    Ok(())
}

/// Roman Tile: jittered square cells (a Voronoi diagram of jittered grid points, *Vary
/// Shape*), each filled with the picture's colour at its centre, bevelled and lit from *Light
/// Angle* (the surface tilts away from the centre over the outer *Tile Height* of the tile),
/// with a grain of *Roughness*, grout of *Gap* / *Gap Color*, and *Cracked Tiles* % of tiles
/// split by a crack.
fn roman(frame: &mut Frame, p: &Params, size: f32, gap: f32, gap_px: Px, mix: f32) {
    let (w, h) = (frame.width, frame.height);
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let vary = (fin(p.f("vary"), 35.0).clamp(0.0, 100.0) / 100.0) as f32 * 0.45;
    let bevel = (fin(p.f("tileHeight"), 50.0).clamp(0.0, 200.0) / 100.0) as f32;
    let rough = (fin(p.f("roughness"), 40.0).clamp(0.0, 100.0) / 100.0) as f32;
    let cracks = (fin(p.f("cracks"), 10.0).clamp(0.0, 100.0) / 100.0) as f32;
    let seed = fin(p.f("seed"), 0.0).clamp(0.0, 1e9) as u32;
    let a = fin(p.f("light"), 315.0).to_radians();
    let ld = [a.sin() as f32, -a.cos() as f32];
    let src = Padded::of(w, h, frame.pixels, Edge::Repeat);
    // Every tile's centre and colour, worked out once (cells −1 … cols, −1 … rows).
    let (gc, gr) = ((w as f32 / size).ceil() as i32 + 2, (h as f32 / size).ceil() as i32 + 2);
    let gidx = |i: i32, j: i32| ((j + 1).clamp(0, gr) as usize) * (gc + 1) as usize + (i + 1).clamp(0, gc) as usize;
    let mut points = vec![[0.0f32; 2]; ((gc + 1) * (gr + 1)) as usize];
    let mut colours = vec![[0.0f32; 4]; points.len()];
    for j in -1..gr {
        for i in -1..gc {
            let hh = majestic_core::noise::hash2(i as u32, j as u32, seed);
            let jx = (majestic_core::noise::unit(hh) - 0.5) * 2.0 * vary;
            let jy = (majestic_core::noise::unit(majestic_core::noise::hash32(hh)) - 0.5) * 2.0 * vary;
            let c = [(i as f32 + 0.5 + jx) * size, (j as f32 + 0.5 + jy) * size];
            let mut col = src.at(c[0], c[1]);
            for (ox, oy) in [(-0.2, -0.2), (0.2, -0.2), (-0.2, 0.2), (0.2, 0.2)] {
                let q = src.at(c[0] + ox * size, c[1] + oy * size);
                for k in 0..4 {
                    col[k] += q[k];
                }
            }
            let g = gidx(i, j);
            points[g] = c;
            colours[g] = col.map(|v| v / 5.0);
        }
    }
    let point = |i: i32, j: i32| -> [f32; 2] { points[gidx(i, j)] };
    majestic_core::par::rows(frame.pixels, w, |yb, band| {
        for (k, px) in band.iter_mut().enumerate() {
            let (x, y) = ((k % w) as f32 + 0.5, (yb + k / w) as f32 + 0.5);
            let (ci, cj) = ((x / size).floor() as i32, (y / size).floor() as i32);
            // Nearest and second-nearest tile centres.
            let mut cands = [([0.0f32; 2], 0.0f32, (0i32, 0i32)); 9];
            let mut n = 0;
            for j in cj - 1..=cj + 1 {
                for i in ci - 1..=ci + 1 {
                    let c = point(i, j);
                    cands[n] = (c, (x - c[0]).powi(2) + (y - c[1]).powi(2), (i, j));
                    n += 1;
                }
            }
            let (best, d1, bi) = cands.iter().copied().fold(([0.0; 2], f32::MAX, (0, 0)), |a, b| if b.1 < a.1 { b } else { a });
            // Distance to the nearest border: for each other centre c, the distance from the
            // point to the perpendicular bisector of best–c is (d_c² − d_best²) / (2·|c − best|).
            let edge = cands
                .iter()
                .filter(|c| c.2 != bi)
                .map(|c| {
                    let sep = ((c.0[0] - best[0]).powi(2) + (c.0[1] - best[1]).powi(2)).sqrt().max(1e-3);
                    (c.1 - d1) / (2.0 * sep)
                })
                .fold(f32::MAX, f32::min)
                .max(0.0);
            // The tile's colour: the picture around its centre.
            let col = colours[gidx(bi.0, bi.1)];
            // Bevel: slope away from the centre near the edge.
            let bw = (size * 0.18 * bevel).max(0.5);
            let tilt = if bevel > 0.0 { (1.0 - edge / bw).clamp(0.0, 1.0) } else { 0.0 };
            let (vx, vy) = (x - best[0], y - best[1]);
            let vl = (vx * vx + vy * vy).sqrt().max(1e-3);
            let lit = 1.0 + tilt * 0.8 * (vx / vl * ld[0] + vy / vl * ld[1]) - tilt * 0.15;
            let grain = 1.0 + (majestic_core::noise::unit(majestic_core::noise::hash2(x as u32, y as u32, seed ^ 0x7e11)) - 0.5) * 0.25 * rough;
            let mut v = col;
            for c in 0..3 {
                v[c] = (v[c] * lit * grain).max(0.0);
            }
            // Grout, and cracks through some tiles.
            let mut grout = ((gap.max(0.6) - edge) + 0.5).clamp(0.0, 1.0);
            let th = majestic_core::noise::hash2(bi.0 as u32, bi.1 as u32, seed ^ 0xc4ac);
            if majestic_core::noise::unit(th) < cracks {
                let ang = majestic_core::noise::unit(majestic_core::noise::hash32(th)) * std::f32::consts::PI;
                let (sn, cs) = ang.sin_cos();
                let dl = (vx * sn - vy * cs).abs();
                grout = grout.max((0.9 - dl).clamp(0.0, 1.0) * 0.85);
            }
            for c in 0..4 {
                v[c] = v[c] + (gap_px[c] - v[c]) * grout;
            }
            let before = *px;
            for c in 0..4 {
                px[c] = before[c] + (v[c] - before[c]) * mix;
            }
        }
    });
}

#[cfg(test)]
mod tests;
