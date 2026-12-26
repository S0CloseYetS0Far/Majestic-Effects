//! # M_FlowMotionBlur
//!
//! Motion blur for footage that was shot (or rendered) without enough of it: the effect works out
//! how every pixel moves between this frame and the frames around it, then smears each pixel
//! along its own path as a camera shutter would have. Still parts stay sharp; fast parts blur
//! more.
//!
//! It runs in the **native helper** (EffectCraft starts it; the installer sets that up). It asks
//! EffectCraft for the layer's previous and next frames (`input_at`), the same frames a
//! WebAssembly ABI 2 plug-in would get.
//!
//! **Adjustment layers.** EffectCraft gives an adjustment layer no frames at other times: its
//! input is the composition below, rendered for the current time only, so no effect on it can
//! see motion by itself. *Motion Source* fixes that: pick the clip (a footage layer or precomp
//! below), and the vectors are tracked on that layer's own frames (`layer_input`), then used to
//! blur the adjustment layer's picture. EffectCraft hands the chosen layer over centred on this
//! one and without its Transform, so it lines up with the picture below when the clip fills the
//! composition (the usual case for footage); a scaled or moved clip is better blurred with the
//! effect on the clip itself. With no Motion Source on an adjustment layer the effect leaves the
//! picture unchanged and shows why (⚠ after its name in Effect Controls). On an ordinary layer
//! Motion Source can also take the vectors from another layer, for example a clean plate.
//!
//! Frames beyond 4K UHD are tracked one pyramid level coarser
//! ([`majestic_core::flow::MAX_FLOW_PIXELS`]), so very large working frames stay fast.
//!
//! ## How it works
//!
//! 1. **Motion vectors.** Dense optical flow from this frame to the next one (`F⁺`) and to the
//!    previous one (`F⁻`), by coarse-to-fine Lucas–Kanade (see [`majestic_core::flow`], which
//!    explains the method). *Vector Detail* picks the resolution the vectors are refined to
//!    (Half is four times cheaper than Full and usually indistinguishable), *Vector Smoothness*
//!    the size of the window each vector is fitted over (larger = steadier, softer), and
//!    *Motion Limit* the longest vector kept (it tames the odd wild vector on flashes or cuts).
//! 2. **One frame of motion.** EffectCraft gives the frames one frame either side of a frame
//!    boundary, or the two that bracket a time between frames. Each vector is rescaled to one
//!    frame's motion: `F · step / gap`, where `gap` is how far that neighbour is and `step` one
//!    frame ([`Neighbours::frame_step`]). At the first or last frame of the layer, where one
//!    neighbour is missing, the other one's motion is mirrored (`F⁻ ≈ −F⁺`).
//! 3. **Shutter.** A shutter open for `s = Shutter Angle / 360°` of a frame, centred on this
//!    frame, records at pixel `x` everything that passes over it: the point seen there a time
//!    `τ` after the centre was at `x − τ·F⁺` (`x − |τ|·F⁻` before it). The result averages the
//!    picture at those points for `τ` spread evenly over `[−s/2, s/2]`
//!    ([`majestic_core::flow::path_blur`]): about one sample per pixel of path (up to *Max
//!    Samples*), bilinear, so a 30 px streak takes 30 samples and a still pixel none. 180° is
//!    the classic film look; 360° blurs over the whole frame interval; above 360° exaggerates.
//! 4. **View.** *Motion Vectors* shows the vectors to the next frame instead, as colours:
//!    the hue is the direction (red = right, green-yellow = down, cyan = left, violet = up),
//!    the saturation the speed (full at 5 % of the frame's diagonal per frame), white still.
//!
//! The vectors come from the pictures alone, so they are estimates: on moderate motion the blur
//! is convincing; on very fast motion, flashes, or thin objects crossing busy backgrounds, the
//! edges of moving things can look cut or smeared into their surroundings, as with any
//! vector-based blur. Lower Shutter Angle or larger Vector Smoothness then helps.
//!
//! ## Parameters
//!
//! | id | name | default | |
//! |---|---|---|---|
//! | `shutter` | Shutter Angle | 180 | degrees of a frame the shutter is open, 0–1440 |
//! | `samples` | Max Samples | 32 | samples per pixel at most, 2–128 |
//! | `detail` | Vector Detail | Half | Full, Half or Quarter resolution vectors |
//! | `smoothness` | Vector Smoothness | 3 | window radius, 1–16 |
//! | `limit` | Motion Limit | 500 | longest vector in layer pixels per frame |
//! | `edges` | Edges | Repeat Edge Pixels | what blur samples read past the frame: also transparent, tiled or mirrored |
//! | `view` | View | Motion Blur | or Motion Vectors |
//! | `source` | Motion Source | None | the layer the vectors are tracked on (None = this layer) |
//! | `paths` | Motion Paths | Curved | Curved reads both neighbouring frames; Straight only the next one |
//! | `offset` | Shutter Offset % | 0 | moves the shutter later (+) or earlier (−); ±100 % opens or closes on this frame |
//! | `mixSource` | Mix With Source % | 0 | the sharp picture blended back |
//! | `output` | Output | Colour | or Black And White |
//!
//! **Motion Paths.** Most of a frame's cost is EffectCraft rendering the neighbouring frames
//! for the effect (at 4K about as long as the frame itself, each). *Curved* reads both and
//! tracks the motion to each, so a curved or accelerating path bends (step 1). *Straight*
//! reads only the next frame and takes the motion behind as the mirror of the motion ahead,
//! `F⁻ = −F⁺` (straight, steady motion through the frame, as at a clip's first frame): one
//! neighbour and one flow fewer, about a third less time per frame, and a look that differs
//! only where motion curves or changes speed within a frame. At the last frame of a clip
//! (no next frame) it reads the previous one instead.

use majestic_core::cut::{self, Thumb};
use majestic_core::flow::{self, Flow, Settings};
use majestic_core::finish::FILTER;
use majestic_core::flowcache;
use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, join, layer, popup, slider,
};
use majestic_core::color::LUMA_709;
use majestic_core::sample::{Edge, Wrap, extended};
use majestic_core::time::{Neighbours, Side, TimeHost, neighbour_times};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px};

const OWN: &[ParamDef] = &[
    slider(
        "shutter",
        "Shutter Angle",
        180.0,
        0.0,
        1440.0,
        0.0,
        720.0,
        0,
    ),
    slider("samples", "Max Samples", 32.0, 2.0, 128.0, 4.0, 64.0, 0),
    popup("detail", "Vector Detail", &["Full", "Half", "Quarter"], 1),
    slider(
        "smoothness",
        "Vector Smoothness",
        3.0,
        1.0,
        16.0,
        1.0,
        10.0,
        0,
    ),
    slider("limit", "Motion Limit", 500.0, 0.0, 4000.0, 0.0, 1000.0, 0),
    popup("edges", "Edges", &["Transparent", "Repeat Edge Pixels", "Tile", "Reflect"], 1),
    popup("view", "View", &["Motion Blur", "Motion Vectors"], 0),
    layer("source", "Motion Source"),
    // Last, so projects saved before it keep every other value where it was.
    popup(
        "paths",
        "Motion Paths",
        &["Curved (Both Frames)", "Straight (Next Frame, Faster)"],
        0,
    ),
    slider("offset", "Shutter Offset %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
    slider("mixSource", "Mix With Source %", 0.0, 0.0, 100.0, 0.0, 100.0, 1),
];
/// The shared picture controls but *Mix With Source*, which is above.
/// Added in 1.24.
const MORE: &[ParamDef] = &[popup("output", "Output", &["Colour", "Black And White"], 0)];
pub const PARAMS: &[ParamDef] = &join::<{ OWN.len() + 3 + MORE.len() }>(&[OWN, &[FILTER[0], FILTER[1], FILTER[2]], MORE]);

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.flowmotionblur",
    name: "M_FlowMotionBlur",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Automatic motion blur: tracks every pixel between the neighbouring frames (optical flow) and blurs it along its path, with a shutter angle. On an adjustment layer, set Motion Source to the clip.",
    params: PARAMS,
};

/// Why nothing happens on an adjustment layer without a Motion Source (shown on the effect).
pub const NEEDS_SOURCE: &str = "M_FlowMotionBlur: no other frames here. EffectCraft gives adjustment layers no frames at other times: set Motion Source to the clip below (or apply the effect to the clip itself).";

/// The motion from the current frame to `side`, rescaled to one frame (`step` seconds).
fn motion_to(
    cur: &flowcache::Keyed,
    side: Side,
    w: usize,
    h: usize,
    s: &Settings,
    time: f64,
    step: f64,
) -> Option<Flow> {
    let gap = (side.time - time).abs();
    if side.pixels.len() != w * h || gap.is_nan() || gap <= 0.0 {
        return None;
    }
    // From the cache when the same two pictures were tracked before (scrubbing back and forth,
    // or the next frame, which needs two of this frame's three pyramids).
    let f = flowcache::flow(cur, &flowcache::pyramid(side.pixels, w, h), s);
    Some(f.scaled((step / gap) as f32))
}

/// The motion to the next frame and to the previous one (one frame each), mirroring a missing
/// side. `None` when there is no other frame at all. The current frame's pyramid is built once
/// and shared by both directions.
pub fn motion(
    cur: &[majestic_core::Px],
    w: usize,
    h: usize,
    n: &Neighbours,
    time: f64,
    s: &Settings,
) -> Option<(Flow, Flow)> {
    let step = n.frame_step(time)?;
    // Another shot is no motion: the frames either side of a cut blur along their own side only.
    let here = Thumb::new(cur, w, h);
    let same = |side: &Side| !here.is_cut(&Thumb::new(side.pixels, w, h));
    let (next, prev) = (n.next.filter(same), n.prev.filter(same));
    if next.is_none() && prev.is_none() {
        return None;
    }
    let pc = flowcache::pyramid(cur, w, h);
    let ahead = next
        .and_then(|side| motion_to(&pc, side, w, h, s, time, step));
    let behind = prev
        .and_then(|side| motion_to(&pc, side, w, h, s, time, step));
    match (ahead, behind) {
        (Some(a), Some(b)) => Some((a, b)),
        (Some(a), None) => {
            let b = a.negated();
            Some((a, b))
        }
        (None, Some(b)) => Some((b.negated(), b)),
        (None, None) => None,
    }
}

/// Render at layer time `time`, reading the neighbouring frames from EffectCraft: this layer's
/// input, or with a Motion Source that layer's frames (the current one too, so the vectors are
/// tracked on one picture and applied to this one).
pub fn render(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    host: &mut dyn TimeHost,
) -> Result<(), Error> {
    let n = frame.width.saturating_mul(frame.height);
    if n == 0 {
        return Ok(());
    }
    let (tp, tn) = neighbour_times(time, host.frame_rate());
    let own = p.layer("source").is_none();
    let fetch = |host: &mut dyn TimeHost, t: f64| -> Option<Vec<Px>> {
        let px = if own {
            host.frame_at(t)
        } else {
            host.layer_at("source", t)
        };
        px.filter(|v| v.len() == n)
    };
    let cur = if own { None } else { fetch(host, time) };
    let (prev, next) = if p.e("paths") == 1 {
        // Straight: the next frame alone (the previous one only where there is no next, or it
        // is another shot).
        let from = cur.as_deref().unwrap_or(frame.pixels);
        let next = fetch(host, tn).filter(|v| !cut::between(from, v, frame.width, frame.height));
        let prev = if next.is_none() { fetch(host, tp) } else { None };
        (prev, next)
    } else if own {
        let mut got = [None, None];
        let settings = Settings::from_params(p.e("detail"), p.f("smoothness"), p.f("limit"), frame.scale);
        let (px, w, h) = (&*frame.pixels, frame.width, frame.height);
        host.frames(&[tp, tn], &mut |i, f| {
            got[i] = f.filter(|v| v.len() == n);
            if let (0, Some(f)) = (i, &got[0]) {
                // Half the tracking, in the cache by the time the next frame is here.
                flowcache::flow(&flowcache::pyramid(px, w, h), &flowcache::pyramid(f, w, h), &settings);
            }
            true
        });
        let [prev, next] = got;
        (prev, next)
    } else {
        (fetch(host, tp), fetch(host, tn))
    };
    if prev.is_none() && next.is_none() {
        return if own {
            Err(Error::Message(NEEDS_SOURCE))
        } else {
            Ok(())
        };
    }
    if !own && cur.is_none() {
        return Ok(());
    }
    fn side(time: f64, px: &Option<Vec<Px>>) -> Option<Side<'_>> {
        px.as_ref().map(|v| Side {
            time,
            pixels: v.as_slice(),
        })
    }
    let nb = Neighbours {
        prev: side(tp, &prev),
        next: side(tn, &next),
    };
    blur(frame, p, time, &nb, cur.as_deref())
}

/// The effect on `frame` with its neighbouring frames `n` given. The vectors are tracked from
/// `vectors_from` (the Motion Source's current frame, on the same grid) to the neighbours, or
/// from the frame itself when it is `None`.
pub fn blur(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    n: &Neighbours,
    vectors_from: Option<&[Px]>,
) -> Result<(), Error> {
    majestic_core::finish::filter(frame, p, time, |frame, p, time| smear(frame, p, time, n, vectors_from))?;
    if p.e("output") == 1 && p.e("view") == 0 {
        majestic_core::par::each(frame.pixels, |_, px| {
            let l = LUMA_709[0] * px[0] + LUMA_709[1] * px[1] + LUMA_709[2] * px[2];
            *px = [l, l, l, px[3]];
        });
    }
    Ok(())
}

/// [`flow::path_blur`] over the picture tiled or mirrored past the frame: it and the vectors are
/// grown by the longest streak (half a frame at most, for memory), blurred, and cut back.
fn wrapped_blur(img: &Image, ahead: &Flow, behind: &Flow, shutter: f32, samples: usize, wrap: Wrap) -> Vec<Px> {
    let (w, h) = (img.width, img.height);
    let longest = ahead.d.iter().chain(&behind.d).map(|v| v[0].abs().max(v[1].abs())).fold(0.0f32, f32::max);
    let reach = (0.5 * shutter * longest).ceil().max(0.0) as usize + 1;
    let (mx, my) = (reach.min(w / 2), reach.min(h / 2));
    let (bw, bh) = (w + 2 * mx, h + 2 * my);
    let grow = |f: &Flow| {
        let mut out = Flow::zero(bw, bh);
        for (y, row) in f.d.chunks_exact(w).enumerate() {
            let at = (y + my) * bw + mx;
            if let Some(o) = out.d.get_mut(at..at + w) {
                o.copy_from_slice(row);
            }
        }
        out
    };
    let big = extended(&img.data, w, h, mx, my, wrap);
    let out = flow::path_blur(&big, &grow(ahead), &grow(behind), shutter, samples, Edge::Repeat);
    out.chunks_exact(bw).skip(my).take(h).flat_map(|row| row[mx..mx + w].iter().copied()).collect()
}

fn smear(
    frame: &mut Frame,
    p: &Params,
    time: f64,
    n: &Neighbours,
    vectors_from: Option<&[Px]>,
) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return Ok(());
    }
    if w.saturating_mul(h) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let vectors = p.e("view") == 1;
    let shutter = (p.f("shutter") / 360.0) as f32;
    if !vectors && (shutter.is_nan() || shutter <= 0.0) {
        return Ok(());
    }
    let s = Settings::from_params(p.e("detail"), p.f("smoothness"), p.f("limit"), frame.scale);
    let from = vectors_from
        .filter(|v| v.len() == frame.pixels.len())
        .unwrap_or(frame.pixels);
    let Some((ahead, behind)) = motion(from, w, h, n, time, &s) else {
        return Ok(());
    };
    if vectors {
        let full = (0.05 * ((w * w + h * h) as f32).sqrt()).max(1.0);
        for (o, v) in frame.pixels.iter_mut().zip(&ahead.d) {
            *o = flow::vector_color(*v, full);
        }
        return Ok(());
    }
    let edge = if p.e("edges") == 1 {
        Edge::Repeat
    } else {
        Edge::Transparent
    };
    let keep = (p.f("mixSource") / 100.0).clamp(0.0, 1.0) as f32;
    if keep >= 1.0 {
        return Ok(());
    }
    // A shutter moved later spends more of its time on the motion ahead.
    let late = (p.f("offset") / 100.0).clamp(-1.0, 1.0) as f32;
    let (ahead, behind) = if late == 0.0 { (ahead, behind) } else { (ahead.scaled(1.0 + late), behind.scaled(1.0 - late)) };
    let img = Image::from_pixels(w, h, frame.pixels);
    let samples = p.f("samples").round().clamp(2.0, 128.0) as usize;
    let out = match p.e("edges") {
        v @ (2 | 3) if ahead.d.len() == w * h && behind.d.len() == w * h => {
            wrapped_blur(&img, &ahead, &behind, shutter, samples, Wrap::from_index(v - 1))
        }
        _ => flow::path_blur(&img, &ahead, &behind, shutter, samples, edge),
    };
    if keep > 0.0 {
        majestic_core::par::each(frame.pixels, |i, px| *px = majestic_core::color::mix(out[i], *px, keep));
    } else {
        majestic_core::par::copy(frame.pixels, &out);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
