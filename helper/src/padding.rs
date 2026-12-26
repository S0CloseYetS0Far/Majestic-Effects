//! How much empty room each effect asks EffectCraft to add around a layer, so that glows,
//! shadows, streaks and soft edges aren't cut off at the edge of a logo or a small picture.
//! (Text layers already have the whole frame, and full-size footage fills it.)
//!
//! Only effects whose picture doesn't otherwise depend on the size of the frame ask for room:
//! an effect that places things by the frame's size would look different with it.

use majestic_core::params::Params;

/// The layer a render is for: its size in buffer pixels, and the buffer's scale.
#[derive(Clone, Copy)]
pub struct Layer {
    pub w: f64,
    pub h: f64,
    pub scale: f64,
}

/// Padding in buffer pixels from the (unpadded) parameters.
pub type PadFn = fn(&Params, Layer) -> f64;

impl Layer {
    /// `pad` (buffer pixels), or less where the layer with its room would have more pixels than
    /// a 1080p frame: full-size footage gets none, where it would hardly be seen and would make
    /// every render slower.
    fn within(self, pad: f64) -> f64 {
        let area = (1920.0 * 1080.0 * self.scale * self.scale).max(self.w * self.h);
        // (w + 2p)(h + 2p) = area
        let half = (self.w + self.h) / 4.0;
        let room = (half * half + (area - self.w * self.h) / 4.0).max(0.0).sqrt() - half;
        pad.min(room.max(0.0))
    }

    /// [`Layer::within`] for a distance in full-size pixels.
    fn near(self, pad: f64) -> f64 {
        self.within(pad * self.scale)
    }

    /// From `c` to the farthest corner.
    fn corner(self, c: [f64; 2]) -> f64 {
        c[0].abs().max((self.w - c[0]).abs()).hypot(c[1].abs().max((self.h - c[1]).abs()))
    }
}

fn most(p: &Params, ids: &[&str]) -> f64 {
    ids.iter().map(|id| p.f(id)).fold(0.0, f64::max)
}

/// How much further than its Radius a glow's widest colour reaches, the longer way.
fn widest(p: &Params) -> f64 {
    most(p, &["widthX", "widthY"]) / 100.0 * most(p, &["widthRed", "widthGreen", "widthBlue"]) / 100.0
}

pub fn bloom(p: &Params, l: Layer) -> f64 {
    // The widest glow layer has σ = Radius / 3, so it fades out by about Radius. Reflected
    // edges mirror the picture where the buffer ends, so there it must end with the picture.
    if p.e("edgeMode") == 1 { 0.0 } else { l.near(p.f("radius") * widest(p)) }
}

pub fn neon(p: &Params, l: Layer) -> f64 {
    // (A full frame with room round it would have an edge to light up on every side.)
    l.near(p.f("radius") * widest(p) + p.f("width"))
}

/// Whether the effect leaves nothing past the layer's edges, both ways. (A repeated edge would
/// repeat the padding instead of the picture.)
fn clear_edges(p: &Params) -> bool {
    p.e("edges") == 0 && p.e("edgesY") <= 1
}

pub fn speed(p: &Params, l: Layer) -> f64 {
    if !clear_edges(p) {
        return 0.0;
    }
    match p.e("type") {
        0 => {
            let shift = ["redShift", "greenShift", "blueShift"].map(|id| (p.f("shift") + p.f(id)).abs()).into_iter().fold(0.0, f64::max);
            l.near(p.f("length") * most(p, &["redLength", "greenLength", "blueLength"]) / 100.0 + shift)
        }
        1 => {
            // Outwards by half the path, or not at all when it only trails inwards.
            let keep = 1.0 - (p.f("zoom") / 100.0).clamp(0.0, 0.95);
            l.within(l.corner(p.point("center", [l.w, l.h])) * (1.0 / keep - 1.0))
        }
        2 => l.within(l.corner(p.point("center", [l.w, l.h])) * p.f("spin").to_radians().clamp(0.0, 1.0)),
        _ => 0.0,
    }
}

pub fn drop_shadow(p: &Params, l: Layer) -> f64 {
    let turn = p.f("direction").to_radians();
    // σ = Softness / 2; Spread makes the faint outer part visible.
    let soft = p.f("softness") * if p.f("spread") > 0.0 { 2.0 } else { 1.5 };
    l.near(p.f("distance") * turn.sin().abs().max(turn.cos().abs()) + soft)
}

pub fn glow(p: &Params, l: Layer) -> f64 {
    let mode = p.e("mode");
    // Reflected edges end with the picture; noise and haze are placed by the frame, and would
    // slide as the room grows with an animated Radius.
    let placed = mode == 3 || p.f("atmosphere") > 0.0 || (mode == 7 && p.f("texture") > 0.0);
    if p.e("edgeMode") == 1 || placed {
        return 0.0;
    }
    let wide = match mode {
        5 => widest(p).max(1.0) * (p.f("fringe") / 100.0).max(1.0),
        7 => {
            let streaks = if p.f("streaks") > 0.0 { 4.0 } else { 0.0 };
            let after = if p.f("afterGlow") > 0.0 { 2.5 * p.f("afterWidth") / 100.0 } else { 0.0 };
            (most(p, &["stretchX", "stretchY"]) / 100.0 * widest(p).max(after)).max(streaks)
        }
        8 => widest(p) * (1.0 + p.f("halSpread") / 100.0),
        _ => widest(p),
    };
    l.near(p.f("radius") * wide)
}

pub fn glint(p: &Params, l: Layer) -> f64 {
    if p.f("atmosphere") > 0.0 {
        return 0.0;
    }
    let colors = if p.b("rainbow") { 100.0 } else { most(p, &["sizeRed", "sizeGreen", "sizeBlue"]) };
    let mut reach = most(p, &["sizeX", "sizeY", "sizeDiag1", "sizeDiag2"]) / 100.0 * colors / 100.0;
    if p.f("glareRays") >= 0.5 {
        reach = reach.max(p.f("glareLength") / 100.0 * colors / 100.0);
    }
    if p.f("halo") > 0.0 {
        reach = reach.max(p.f("haloSize") / 100.0 * 1.5);
    }
    l.near(p.f("length") * reach + p.f("glintBlur") * 1.5)
}

pub fn blur(p: &Params, l: Layer) -> f64 {
    if p.e("edges") != 0 {
        return 0.0;
    }
    let sizes: &[&str] = if p.e("mode") == 1 { &["red", "green", "blue", "alphaSize"] } else { &["size", "lumaSize", "alphaSize"] };
    let scales = most(p, &["scaleRed", "scaleGreen", "scaleBlue", "scaleAlpha", "scaleChroma", "scaleLuma"]) / 100.0;
    let shift = ["shiftRedX", "shiftRedY", "shiftGreenX", "shiftGreenY", "shiftBlueX", "shiftBlueY"].map(|id| p.f(id).abs()).into_iter().fold(0.0, f64::max);
    // σ = Size / 2.
    l.near(most(p, sizes) * most(p, &["widthX", "widthY"]) / 100.0 * scales.max(1.0) * 1.5 + shift)
}

pub fn defocus(p: &Params, l: Layer) -> f64 {
    // The focus band, Cat's Eye and the colour magnification go by the frame.
    let placed = p.e("focus") != 0 || p.f("catsEye") != 0.0 || p.f("chromaDistort") != 0.0;
    if p.e("edges") != 1 || placed {
        return 0.0;
    }
    l.near(p.f("radius") * (p.f("relHeight") / 100.0).max(1.0) * 1.1 + p.f("soften") * 1.5)
}

pub fn light_rays(p: &Params, l: Layer) -> f64 {
    if p.f("atmosphere") > 0.0 {
        return 0.0;
    }
    let long = p.f("length") / 100.0 * most(p, &["lengthRed", "lengthGreen", "lengthBlue"]) / 100.0;
    // Light at a distance d shines out to d / (1 − length).
    let past = 1.0 / (1.0 - long.clamp(0.0, 0.95)) - 1.0;
    l.within(l.corner(p.point("source", [l.w, l.h])) * past + p.f("blurRays") * 1.5 * l.scale)
}

pub fn matte(p: &Params, l: Layer) -> f64 {
    // Only a growing matte leaves the layer. Its noise is placed by the frame.
    if p.f("grow") <= 0.0 || p.f("noise") > 0.0 || p.b("invert") || p.e("output") == 1 {
        return 0.0;
    }
    l.near(p.f("grow") + p.f("softness") + p.f("postBlur") * 1.5)
}

pub fn shake(p: &Params, l: Layer) -> f64 {
    if !clear_edges(p) || p.b("cover") {
        return 0.0;
    }
    let of = |id: &str| p.f(id) / 100.0;
    let colors = most(p, &["redAmp", "greenAmp", "blueAmp"]) / 100.0 * (1.0 + of("rgbSplit"));
    let ways = most(p, &["ampX", "ampY"]) / 100.0 * (1.0 + of("drift"));
    let moved = (p.f("amplitude") * (1.2 * ways + of("rgbRandom")) + most(p, &["waveX", "waveY"])) * colors;
    let turn = (p.f("rotation") * 1.2 + p.f("waveTurn")).to_radians().clamp(0.0, 1.0);
    let grown = of("zoom") + of("waveZoom");
    l.near(of("amount") * (moved + l.corner(p.point("center", [l.w, l.h])) / l.scale * (turn + grown)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use majestic_core::params::with;

    fn ask(f: PadFn, def: &majestic_core::params::EffectDef, size: [f64; 2], set: &[(&str, &[f64])]) -> f64 {
        let flat = with(def.params, size, set);
        f(&Params::new(def.params, &flat), Layer { w: size[0], h: size[1], scale: 1.0 })
    }

    #[test]
    fn a_small_layer_gets_room_for_its_shadow() {
        let d = &majestic_drop_shadow::DEF;
        // 110 px down right (78 each way), 90 px soft.
        assert!((ask(drop_shadow, d, [320.0, 200.0], &[]) - 167.8).abs() < 0.1);
        // At most until it's as large as a 1080p frame; full-size footage gets none.
        let p = ask(drop_shadow, d, [1280.0, 720.0], &[("distance", &[2000.0])]);
        assert!(p > 200.0 && (1280.0 + 2.0 * p) * (720.0 + 2.0 * p) < 1.001 * 1920.0 * 1080.0, "{p}");
        assert_eq!(ask(drop_shadow, d, [1920.0, 1080.0], &[]), 0.0);
    }

    #[test]
    fn reflected_edges_get_no_room() {
        let d = &majestic_bloom_glow::DEF;
        assert!(ask(bloom, d, [320.0, 200.0], &[]) > 0.0);
        assert_eq!(ask(bloom, d, [320.0, 200.0], &[("edgeMode", &[1.0])]), 0.0);
    }

    #[test]
    fn full_size_footage_gets_no_room_from_any_effect() {
        for e in crate::effects() {
            let Some(f) = e.padding else { continue };
            for size in [[1920.0, 1080.0], [3840.0, 2160.0]] {
                assert_eq!(ask(f, e.def, size, &[]), 0.0, "{}", e.def.name);
                if e.def.params.iter().any(|p| p.id == "edges") {
                    assert_eq!(ask(f, e.def, size, &[("edges", &[0.0])]), 0.0, "{}", e.def.name);
                }
            }
        }
    }

    #[test]
    fn a_streak_has_room_for_every_colour() {
        let d = &majestic_speed_blur::DEF;
        let open = ("edges", &[0.0][..]);
        let p = ask(speed, d, [320.0, 200.0], &[open, ("length", &[100.0]), ("greenLength", &[150.0]), ("redShift", &[-80.0])]);
        assert_eq!(p, 230.0);
        // Vertical Edges of their own that repeat the picture.
        assert_eq!(ask(speed, d, [320.0, 200.0], &[open, ("edgesY", &[3.0])]), 0.0);
        assert_eq!(ask(speed, d, [320.0, 200.0], &[]), 0.0);
        // A full frame gets none for a zoom: it would render far slower for nothing.
        let zoom: &[(&str, &[f64])] = &[open, ("type", &[1.0]), ("zoom", &[50.0])];
        assert!(ask(speed, d, [320.0, 200.0], zoom) > 100.0);
        assert_eq!(ask(speed, d, [1920.0, 1080.0], zoom), 0.0);
    }

    #[test]
    fn every_rule_gives_a_usable_number() {
        for e in crate::effects() {
            let Some(f) = e.padding else { continue };
            for (i, p) in e.def.params.iter().enumerate() {
                let majestic_core::params::Kind::Slider { min, max, .. } = p.kind else { continue };
                for v in [min, max] {
                    let mut flat = with(e.def.params, [320.0, 200.0], &[]);
                    flat[crate::stress::at(e.def.params, i)] = v;
                    let pad = f(&Params::new(e.def.params, &flat), Layer { w: 320.0, h: 200.0, scale: 1.0 });
                    assert!(pad.is_finite() && pad >= 0.0, "{} {}={v}: {pad}", e.def.name, p.id);
                }
            }
        }
    }
}
