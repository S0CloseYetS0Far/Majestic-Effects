//! # M_EdgeStyle
//!
//! Finds the edges of the picture and draws with them. The brightness (Rec. 709 luma of the
//! straight colour), softened first by a Gaussian of *Width* px, is differentiated with the
//! Sobel operator (3 × 3; `gx`, `gy`, each normalised so a full black-to-white step reads 1).
//!
//! * **Edges**: the gradient strength `g = |∇| · Strength`, white on black.
//! * **Colored Edges**: the picture with its edges drawn over it in *Edge Color*.
//! * **Emboss**: grey relief lit from *Light Angle*: `½ + ∇·l · Strength`.
//! * **Emboss Color**: the picture lit the same way (relief on the colours).
//! * **Sketch**: dark lines on white paper, `1 − g`.
//! * **Edges in Direction**: only the edges across *Light Angle*, `|∇·l|`: lines running one
//!   way stand out, the others vanish.
//! * **Emboss Glass** / **Emboss Distort**: the picture shifted by the brightness slope (×
//!   Strength), as seen through embossed glass (with a highlight facing *Light Angle*) or just
//!   pushed around by its own relief.
//! * **Double Edges**: the edges of the edge image, so each edge becomes a pair of thin lines.
//!
//! * **Pencil Strokes** (1.20.0): a hand-drawn sketch: short pencil strokes (*Stroke Length*)
//!   that follow the picture's contours, dense where its edges are strong and as shading in its
//!   darks (*Density*), in *Edge Color* on *Paper Color*. *Jitter* redraws the strokes every
//!   frame (24 a second), like an animated sketch.
//! * **Emboss Shiny** (1.20.0): the picture as a shiny relief: its brightness is the height,
//!   lit from *Light Angle* 45° up with diffuse light and a Blinn-Phong highlight
//!   (*Shininess*, *Specular*).
//!
//! * **Colorize Edges**: each edge takes a colour by the way it faces (*Top*, *Right*, *Bottom*,
//!   *Left Color*, turned by *Turn Colors*).
//!
//! *Edge Type* finds edges in the brightness, in red, green and blue apart (coloured edges) or in
//! the colour alone; *Threshold* drops faint ones. *Light Color* tints the light of the relief
//! styles. Glass and Distort have *Distort Amount*, *Dispersion* (red and blue bent apart) and
//! *Wrap*. *One Way* keeps only the slopes rising towards *Light Angle* in Edges in Direction.
//!
//! *Second Width* softens the edge image of Double Edges before its own edges are found (wider
//! pairs of lines); *Offset Color* is added to every style but Pencil Strokes.
//!
//! *Mix* blends with the original; alpha is kept.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use majestic_core::finish::FILTER;
use majestic_core::color::luma;
use majestic_core::par;
use majestic_core::params::{AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, join, popup, slider};
use majestic_core::sample::{Edge, Padded, Wrap};
use majestic_core::{Error, Frame, MAX_PIXELS};

pub const MODES: &[&str] = &["Edges", "Colored Edges", "Emboss", "Emboss Color", "Sketch", "Edges in Direction", "Double Edges", "Emboss Glass", "Emboss Distort", "Pencil Strokes", "Emboss Shiny", "Colorize Edges"];

const OWN: &[ParamDef] = &[
    popup("mode", "Style", MODES, 0),
    slider("strength", "Strength %", 100.0, 0.0, 2000.0, 0.0, 400.0, 0),
    slider("width", "Width", 1.0, 0.0, 200.0, 0.0, 10.0, 1),
    angle("light", "Light Angle", 315.0),
    color("edgeColor", "Edge Color", [0.2, 0.9, 1.0, 1.0]),
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 1),
    // 1.20.0
    color("paper", "Paper Color", [0.85, 0.84, 0.8, 1.0]),
    slider("strokeLength", "Stroke Length", 8.0, 1.0, 100.0, 2.0, 30.0, 1),
    slider("density", "Density %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
    checkbox("jitter", "Jitter", false),
    slider("shininess", "Shininess", 24.0, 1.0, 200.0, 2.0, 100.0, 0),
    slider("specular", "Specular %", 80.0, 0.0, 400.0, 0.0, 200.0, 0),
    popup("edgeType", "Edge Type", &["Brightness", "RGB", "Chroma"], 0),
    slider("threshold", "Threshold %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
    color("lightColor", "Light Color", [1.0, 1.0, 1.0, 1.0]),
    checkbox("oneWay", "One Way", false),
    slider("distort", "Distort Amount %", 100.0, -2000.0, 2000.0, -400.0, 400.0, 0),
    slider("dispersion", "Dispersion %", 0.0, -200.0, 200.0, -100.0, 100.0, 0),
    popup("wrap", "Wrap", &["Repeat", "Tile", "Reflect"], 0),
    slider("seed", "Seed", 0.0, 0.0, 1_000_000.0, 0.0, 1000.0, 0),
    color("topColor", "Top Color", [1.0, 0.85, 0.5, 1.0]),
    color("rightColor", "Right Color", [0.0, 0.1, 0.5, 1.0]),
    color("bottomColor", "Bottom Color", [0.3, 0.3, 0.3, 1.0]),
    color("leftColor", "Left Color", [0.5, 0.0, 0.0, 1.0]),
    angle("turnColors", "Turn Colors", 0.0),
    slider("saturation", "Edge Saturation %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("redWeight", "Red Weight %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("greenWeight", "Green Weight %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
    slider("blueWeight", "Blue Weight %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
];
/// Added in 1.24.
const MORE: &[ParamDef] = &[
    // Double Edges: the edge image softened by this before its own edges are found.
    slider("doubleWidth", "Second Width", 0.0, 0.0, 200.0, 0.0, 10.0, 1),
    color("offsetColor", "Offset Color", [0.0, 0.0, 0.0, 1.0]),
];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + FILTER.len() + MORE.len() }>(&[OWN, FILTER, MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.edgestyle",
    name: "M_EdgeStyle",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Edge detection, coloured edges, emboss (grey or on the colours) and pencil sketch.",
    params: PARAMS,
};

majestic_core::export_effect!(crate::DEF, crate::render);

/// Sobel gradient of the brightness `l` (`w × h`, edges repeated) at (`x`, `y`), scaled so a
/// unit step reads 1.
pub fn sobel(l: &[f32], w: usize, h: usize, x: usize, y: usize) -> [f32; 2] {
    let at = |dx: isize, dy: isize| {
        let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
        let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
        l.get(yy * w + xx).copied().unwrap_or(0.0)
    };
    let gx = (at(1, -1) + 2.0 * at(1, 0) + at(1, 1)) - (at(-1, -1) + 2.0 * at(-1, 0) + at(-1, 1));
    let gy = (at(-1, 1) + 2.0 * at(0, 1) + at(1, 1)) - (at(-1, -1) + 2.0 * at(0, -1) + at(1, -1));
    // A hard 0-to-1 step next to the pixel gives 1 + 2 + 1 = 4: divided by 4 it reads 1.
    [gx / 4.0, gy / 4.0]
}

/// [`sobel`] for every pixel at once, reading whole rows (edges repeat): the same values,
/// without the per-tap clamping.
///
/// `gain` multiplies them: a preview's pixels are further apart, so its slopes are steeper.
pub fn sobel_all(l: &[f32], w: usize, h: usize, gain: f32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    par::rows(&mut out, w, |y0, band| {
        for (r, row) in band.chunks_exact_mut(w).enumerate() {
            let y = y0 + r;
            let (ya, yb) = (y.saturating_sub(1), (y + 1).min(h - 1));
            let (up, mid, down) = (&l[ya * w..ya * w + w], &l[y * w..y * w + w], &l[yb * w..yb * w + w]);
            for (x, o) in row.iter_mut().enumerate() {
                let (a, b) = (x.saturating_sub(1), (x + 1).min(w - 1));
                let gx = (up[b] + 2.0 * mid[b] + down[b]) - (up[a] + 2.0 * mid[a] + down[a]);
                let gy = (down[a] + 2.0 * down[x] + down[b]) - (up[a] + 2.0 * up[x] + up[b]);
                *o = [gx / 4.0 * gain, gy / 4.0 * gain];
            }
        }
    });
    out
}

fn straight(p: [f32; 4]) -> [f32; 3] {
    if p[3] <= 1e-6 { [0.0; 3] } else { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] }
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, draw)
}

fn draw(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0).clamp(0.0, 1.0) as f32;
    if w == 0 || h == 0 || mix.is_nan() || mix <= 0.0 {
        return Ok(());
    }
    let s = if frame.scale.is_finite() && frame.scale > 0.0 { frame.scale } else { 1.0 };
    let gain = s.min(1.0) as f32;
    let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
    let strength = (fin(p.f("strength"), 100.0).max(0.0) / 100.0) as f32;
    let width = fin(p.f("width"), 1.0).max(0.0) * s;
    let a = fin(p.f("light"), 315.0).to_radians();
    // Light direction in screen terms (0° up, clockwise), pointing towards the light.
    let ld = [a.sin() as f32, -a.cos() as f32];
    let mode = p.e("mode").min(MODES.len() - 1);
    let ec = p.color("edgeColor");
    let thr = (fin(p.f("threshold"), 0.0).clamp(0.0, 100.0) / 100.0) as f32;
    let kind = p.e("edgeType");
    let lc = p.color("lightColor").map(|v| v.clamp(0.0, 100.0));
    let seed = fin(p.f("seed"), 0.0).max(0.0) as u32;
    // Brightness, softened (one channel: the single-channel blur).
    let mut l: Vec<f32> = par::map(w * h, |i| luma(straight(frame.pixels[i])));
    if width > 0.05 {
        majestic_core::blur::gaussian1(&mut l, w, h, width, width);
    }
    // RGB or Chroma edges: the slopes of each channel (or of its colour difference) apart.
    let channels: Option<[Vec<[f32; 2]>; 3]> = (kind > 0 && matches!(mode, 0 | 4 | 5)).then(|| {
        [0, 1, 2].map(|c| {
            let mut plane: Vec<f32> = par::map(w * h, |i| {
                let q = straight(frame.pixels[i]);
                if kind == 2 { q[c] - luma(q) } else { q[c] }
            });
            if width > 0.05 {
                majestic_core::blur::gaussian1(&mut plane, w, h, width, width);
            }
            sobel_all(&plane, w, h, gain)
        })
    });
    // Double Edges: the edges of the edge image, so every edge becomes two parallel lines.
    let grads = sobel_all(&l, w, h, gain);
    let grads = if mode == 6 {
        let mut edges1: Vec<f32> = par::map(w * h, |i| (grads[i][0] * grads[i][0] + grads[i][1] * grads[i][1]).sqrt());
        let second = fin(p.f("doubleWidth"), 0.0).clamp(0.0, 200.0) * s;
        if second > 0.05 {
            majestic_core::blur::gaussian1(&mut edges1, w, h, second, second);
        }
        sobel_all(&edges1, w, h, gain)
    } else {
        grads
    };
    if mode == 9 {
        // Pencil strokes along the contours: noise smeared along the tangent, kept where the
        // edges are strong or the picture is dark.
        // Directions and strokes at half size on large frames, then scaled up (pencil lines
        // about two pixels wide at 1080p).
        let half = w >= 512 && h >= 288;
        let l1: Vec<[f32; 1]> = par::map(w * h, |i| [l[i]]);
        let (lb, bw, bh) = if half { majestic_core::stylize::halve(&l1, w, h) } else { (l1, w, h) };
        let k = if half { 0.5 } else { 1.0 };
        let lflat: Vec<f32> = par::map(lb.len(), |i| lb[i][0]);
        let dir = majestic_core::stylize::orientation(&lflat, bw, bh, 2);
        let len = (fin(p.f("strokeLength"), 8.0).clamp(1.0, 100.0) * s * k) as f32;
        let n = ((len / 1.5) as usize).clamp(2, 6);
        let frame_no = if p.b("jitter") { (fin(time, 0.0) * 24.0).floor() as i64 as u32 } else { 0 };
        let noise: Vec<[f32; 1]> = par::map(bw * bh, |i| [majestic_core::noise::unit(majestic_core::noise::hash2((i % bw) as u32, (i / bw) as u32, 0x5e7c ^ frame_no ^ seed.wrapping_mul(0x9e37_79b9)))]);
        let small = majestic_core::stylize::smear(&noise, bw, bh, &dir, len, n);
        let lines = if half { majestic_core::stylize::double(&small, bw, bh, w, h) } else { small };
        let density = (fin(p.f("density"), 50.0).clamp(0.0, 100.0) / 100.0) as f32;
        let paper = p.color("paper");
        par::each(frame.pixels, |i, px| {
            let g = grads[i];
            let mag = (((g[0] * g[0] + g[1] * g[1]).sqrt() - thr).max(0.0) * strength * 3.0).min(1.0);
            let dark = (1.0 - l[i]).clamp(0.0, 1.0);
            // How much ink this pixel wants; the stroke texture decides where it goes.
            let want = (mag + dark * dark * density * 0.8).min(1.0);
            let stroke = ((lines[i][0] - (1.0 - want * 0.5 - 0.25)) * 8.0).clamp(0.0, 1.0) * want.sqrt();
            let before = straight(*px);
            let out = [0, 1, 2].map(|k| paper[k] + (ec[k] * 0.25 - paper[k]) * stroke);
            let al = px[3];
            for k in 0..3 {
                px[k] = (before[k] + (out[k] - before[k]) * mix) * al;
            }
        });
        return Ok(());
    }
    let shine = (fin(p.f("shininess"), 24.0).clamp(1.0, 200.0)) as f32;
    let spec = (fin(p.f("specular"), 80.0).clamp(0.0, 400.0) / 100.0) as f32;
    // Light 45° up towards Light Angle; the half vector between it and the viewer (0, 0, 1).
    let lz = std::f32::consts::FRAC_1_SQRT_2;
    let light3 = [ld[0] * lz, ld[1] * lz, lz];
    let hv = {
        let v = [light3[0], light3[1], light3[2] + 1.0];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|c| c / n)
    };
    // Glass and Distort read the picture shifted by the slope.
    let src = matches!(mode, 7 | 8).then(|| Padded::of(w, h, frame.pixels, Edge::Repeat));
    let shift = strength * 12.0 * s as f32 * (fin(p.f("distort"), 100.0).clamp(-2000.0, 2000.0) / 100.0) as f32;
    let spread = (fin(p.f("dispersion"), 0.0).clamp(-200.0, 200.0) / 100.0) as f32;
    let wrap = match p.e("wrap") {
        1 => Wrap::Tile,
        2 => Wrap::Reflect,
        _ => Wrap::No,
    };
    let one_way = p.b("oneWay");
    let sides = [p.color("topColor"), p.color("rightColor"), p.color("bottomColor"), p.color("leftColor")];
    let (ts, tc) = (fin(p.f("turnColors"), 0.0) as f32).to_radians().sin_cos();
    let sat = (fin(p.f("saturation"), 100.0).clamp(0.0, 1000.0) / 100.0) as f32;
    let weight = ["redWeight", "greenWeight", "blueWeight"].map(|id| (fin(p.f(id), 100.0).clamp(0.0, 1000.0) / 100.0) as f32);
    let oc = p.color("offsetColor");
    let add = [oc[0], oc[1], oc[2]];
    let shaded = sat != 1.0 || weight != [1.0; 3];
    // Plain edges: nothing but the strength of the slope.
    if mode == 0 && channels.is_none() && !shaded && add == [0.0; 3] {
        par::each(frame.pixels, |i, px| {
            let g = grads[i];
            let v = (((g[0] * g[0] + g[1] * g[1]).sqrt() - thr).max(0.0) * strength).min(1.0);
            let before = straight(*px);
            let al = px[3];
            for k in 0..3 {
                px[k] = (before[k] + (v - before[k]) * mix) * al;
            }
        });
        return Ok(());
    }
    let across = move |g: [f32; 2]| {
        let v = g[0] * ld[0] + g[1] * ld[1];
        if one_way { v.max(0.0) } else { v.abs() }
    };
    par::rows(frame.pixels, w, |y0, band| {
        for (i, px) in band.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let g = grads[y * w + x];
            let mag = ((g[0] * g[0] + g[1] * g[1]).sqrt() - thr).max(0.0) * strength;
            // The edge strength of each colour channel.
            let edge: [f32; 3] = match &channels {
                Some(planes) => [0, 1, 2].map(|c| {
                    let g = planes[c][y * w + x];
                    let m = if mode == 5 { across(g) } else { (g[0] * g[0] + g[1] * g[1]).sqrt() };
                    (m - thr).max(0.0) * strength
                }),
                None => [if mode == 5 { (across(g) - thr).max(0.0) * strength } else { mag }; 3],
            };
            let before = straight(*px);
            let out: [f32; 3] = match mode {
                0 => edge.map(|v| v.min(1.0)),
                1 => {
                    let t = mag.clamp(0.0, 1.0);
                    [0, 1, 2].map(|k| before[k] + (ec[k] - before[k]) * t)
                }
                2 | 3 => {
                    // Slopes facing the light are lit: brightness rises towards the light.
                    let e = 0.5 + (g[0] * ld[0] + g[1] * ld[1]) * strength;
                    let lit = [0, 1, 2].map(|k| if e > 0.5 { 0.5 + (e - 0.5) * lc[k] } else { e });
                    if mode == 2 { lit.map(|v| v.max(0.0)) } else { [0, 1, 2].map(|k| (before[k] * 2.0 * lit[k]).max(0.0)) }
                }
                5 => edge.map(|v| v.min(1.0)),
                6 => [mag.min(1.0); 3],
                7 | 8 => {
                    let read = |k: f32| {
                        let (fx, fy) = (x as f32 + 0.5 - g[0] * shift * k, y as f32 + 0.5 - g[1] * shift * k);
                        src.as_ref().map_or(*px, |sp| sp.at(wrap.fold(fx, w as f32), wrap.fold(fy, h as f32)))
                    };
                    let mut c = straight(read(1.0));
                    if spread != 0.0 {
                        c[0] = straight(read(1.0 - spread / 2.0))[0];
                        c[2] = straight(read(1.0 + spread / 2.0))[2];
                    }
                    if mode == 7 {
                        // Glass: plus a highlight where the slope faces the light.
                        let hl = ((g[0] * ld[0] + g[1] * ld[1]) * strength * 2.0).max(0.0);
                        [0, 1, 2].map(|k| c[k] + hl * lc[k])
                    } else {
                        c
                    }
                }
                11 => {
                    // The way the edge faces (towards the darker side), turned.
                    let len = (g[0] * g[0] + g[1] * g[1]).sqrt().max(1e-6);
                    let (nx, ny) = (-g[0] / len, -g[1] / len);
                    let (nx, ny) = (nx * tc + ny * ts, ny * tc - nx * ts);
                    let wt = [(-ny).max(0.0), nx.max(0.0), ny.max(0.0), (-nx).max(0.0)].map(|v| v * v);
                    let m = mag.min(1.0);
                    [0, 1, 2].map(|k| (0..4).map(|j| wt[j] * sides[j][k]).sum::<f32>() * m)
                }
                10 => {
                    // Height = brightness × Strength × 8; normal (−gx, −gy, 1) normalised.
                    let k = strength * 8.0;
                    let nn = [-g[0] * k, -g[1] * k, 1.0];
                    let nl = (nn[0] * nn[0] + nn[1] * nn[1] + 1.0).sqrt();
                    let n3 = nn.map(|c| c / nl);
                    let diff = (n3[0] * light3[0] + n3[1] * light3[1] + n3[2] * light3[2]).max(0.0);
                    let sp = (n3[0] * hv[0] + n3[1] * hv[1] + n3[2] * hv[2]).max(0.0).powf(shine) * spec;
                    [0, 1, 2].map(|k| (before[k] * (0.35 + 0.9 * diff * lc[k]) + sp * lc[k]).max(0.0))
                }
                _ => edge.map(|v| (1.0 - v).clamp(0.0, 1.0)),
            };
            let out = if shaded {
                let c = [0, 1, 2].map(|k| out[k] * weight[k]);
                let l = luma(c);
                c.map(|v| (l + (v - l) * sat).max(0.0))
            } else {
                out
            };
            let out = if add == [0.0; 3] { out } else { [0, 1, 2].map(|k| (out[k] + add[k]).max(0.0)) };
            let al = px[3];
            for k in 0..3 {
                px[k] = (before[k] + (out[k] - before[k]) * mix) * al;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
