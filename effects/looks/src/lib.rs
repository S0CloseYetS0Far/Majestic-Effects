//! # M_Looks
//!
//! A look built from a stack of tools, as a camera crew builds one: changes to the scene, then
//! filters in front of the lens, the lens itself, the camera's sensor or film, and the grade
//! afterwards. Light passes through those in that order, so the effect runs them in that order:
//!
//! | Stage | Tools |
//! |---|---|
//! | 1 · Scene | Light Spot, Skin Soften |
//! | 2 · Filter | Mist, Grad Filter, Color Temp |
//! | 3 · Optics | Vignette, Chromatic Aberration, Lens Distortion, Edge Blur, Halation |
//! | 4 · Capture | Exposure, Highlight Roll-off, Film Curve, Grain |
//! | 5 · Grade | Lift Gamma Gain, Curves, Hue/Saturation, Color Range, Contrast, Teal & Orange, Sharpen, LUT |
//!
//! Every tool has an on/off checkbox (off by default: a new M_Looks changes nothing), a
//! **Strength** (0–100 %: the tool's result mixed with what came into it) and an **Order**
//! within its stage (ties keep the order above). Each stage has a checkbox that turns the whole
//! stage off. **Mix** blends the finished look with the original.
//!
//! It is helper only (the LUT tool reads a `.cube` file, which a WebAssembly plug-in can't).
//!
//! ## Light, then grading
//!
//! Stages 1–4 model light, so they work in **linear light**: footage is decoded from sRGB /
//! Rec. 709 encoding (`decode`, IEC 61966-2-1) first, unless *Footage* says the project already
//! works linearly (Linearize Working Space). Exposure is then a multiplication (`2^stops`),
//! glows add light, and filters multiply it, as in a camera. Stage 5 works on **encoded**
//! values, which is what grading controls and `.cube` LUTs are made for, then the result is
//! put back in the footage's encoding. Colours are straight (un-premultiplied) while they are
//! worked on, and blurs run on premultiplied copies, so transparent edges don't darken; alpha is
//! never changed.
//!
//! ## How it runs
//!
//! The tools that switched on are put in order and cut into passes. Tools that only need the
//! pixel itself (and its position) are **fused**: Light Spot, Grad Filter, Color Temp, Vignette,
//! Exposure, Highlight Roll-off, Film Curve, Lift Gamma Gain, Curves, Hue/Saturation, Color
//! Range, Contrast, Teal & Orange and the LUT, with the decode / encode steps between stages, run
//! one after another on each pixel in a single pass over the picture (on every core). Tools
//! that need neighbouring pixels (Skin Soften, Mist, Chromatic Aberration, Lens Distortion,
//! Edge Blur, Halation, Grain, Sharpen) each take their own pass between those. A tool that is
//! off, at 0 % or in a stage that is off costs nothing.
//!
//! ## The tools (the maths)
//!
//! Sizes in % are of the frame's height; sizes in px are layer pixels (scaled with the preview
//! resolution). `c` is a pixel's colour, `s` the tool's strength; every tool ends with
//! `c ← c + (tool(c) − c)·s`.
//!
//! * **Light Spot**: `c·2^(stops·w)`, with `w` 1 inside *Radius* and falling to 0 across
//!   *Feather* (smoothstep): light added to (or taken from) a round area of the scene.
//! * **Skin Soften**: `c + (blur(c) − c)·m`, where `m` is how much the pixel looks like skin
//!   (hue near orange, moderate saturation, not too dark; [`cm::skin`]) times an edge guard
//!   `exp(−(|blur(c) − c| / δ)²)` with `δ` from *Keep Detail*, so eyes, lashes and edges stay.
//! * **Mist** (a mist / diffusion filter): the highlights above *Threshold* (a soft knee on
//!   luminance), blurred over *Size*, added back times *Glow*; and *Haze* mixes in the
//!   blurred picture itself, the slight loss of contrast such filters give.
//! * **Grad Filter** (graduated ND / colour): across a line through *Center* at *Angle*
//!   (0° = dark at the top), `t` = smoothstep of the signed distance over *Softness*; the dark
//!   side is multiplied by `2^(−density)` and by the *Color* (normalised to luminance 1, so a
//!   grey colour is a neutral ND).
//! * **Color Temp** (warming / cooling filter): per-channel gains `R·2^(0.35·k)`,
//!   `B·2^(−0.35·k)` for warmth `k` in −1…1, `G·2^(−0.25·t)` for tint `t` (+ magenta),
//!   divided by their luminance so the filter changes colour, not exposure.
//! * **Vignette**: the ellipse and falloff of M_LensVignette (frame corners at distance 1,
//!   smoothstep over *Size* ± *Feather*/2); `c·(1 − amount·v)`, light lost towards the corners.
//! * **Chromatic Aberration**: red is read from `c₀ + d·(1 − k·r²)` and blue from
//!   `c₀ + d·(1 + k·r²)` (`d` the offset from the frame centre, `r` its length over half the
//!   diagonal), so the colours split radially, by *Amount* px at the corners.
//! * **Lens Distortion**: radial, `r_src = r·(1 + k·r²)` with `k = −0.25·amount` (barrel for a
//!   positive amount, pincushion for a negative one), bilinear; *Scale to Fill* zooms by
//!   `1/(1 + k)` when the corners would read past the frame.
//! * **Edge Blur**: three blurs (σ = ⅓, ⅔ and 1 × *Blur*); a pixel at radius `r` (corners 1)
//!   reads `t = 3·smoothstep(start, 1, r)` of the way up that stack (linear between levels).
//! * **Tint** (Grade): source saturation, then black and white taken to two colours, scaled and
//!   offset.
//! * **Halation** (*Color Spread* lets red scatter wider and blue narrower; laid over with *Combine*: Add, Screen, or the halo alone): light scattered back from the film base around bright areas: the highlights
//!   above *Threshold*, blurred over *Size*, tinted *Color* (red-orange) and added times
//!   *Amount*.
//! * **Exposure**: `c·2^stops`.
//! * **Highlight Roll-off**: [`cm::rolloff`] on the brightest channel, the other two scaled by
//!   the same ratio (hue kept): slope 1 at the knee, the white point lands on 1.
//! * **Film Curve**: [`cm::Film`] per channel: an S in log exposure that keeps 18 % grey,
//!   lands *White Point* on 1 and compresses past it, with a toe crush.
//! * **Grain**: Gaussian white noise, blurred to *Size*, its strength restored (a blur of
//!   variance-1 noise over σ has variance `1/(4πσ²)`), mixed mono / colour by *Color*,
//!   weighted towards mid-tones (`4L(1 − L)` on encoded luma, tilted by *Balance*) and applied
//!   as exposure, `c·2^(n·amount)`, the way grain is density in film. A new pattern each frame
//!   (seeded by the time) unless *Animated* is off.
//! * **Lift Gamma Gain**: per channel `y = lift + x·(gain − lift)`, then `y^(1/gamma)`. Each
//!   wheel is a *Level* plus a colour push: *Hue* and *Amount* make an offset of luminance 0
//!   (the hue's colour minus its luma, scaled to a largest channel of 1).
//! * **Curves**: a monotone curve through five points ([`cm::Curve`]) for each of R, G, B,
//!   then the master curve on all three.
//! * **Hue/Saturation**: a rotation of the Cb–Cr plane (Rec. 709 Y′CbCr) by *Hue* and a scale by
//!   *Saturation*, luma kept exactly; *Vibrance* scales by `1 + v·(1 − S)`, more for dull
//!   colours than vivid ones.
//! * **Color Range**: the same, for one range of hues: weight `1 − smoothstep(w/2, w/2 + soft,
//!   |h − target|)` times a chroma guard (greys aren't a hue), plus *Lightness* on luma.
//! * **Contrast**: `pivot + (x − pivot)·contrast`.
//! * **Teal & Orange**: in the Cb–Cr plane each colour's angle is pulled by *Push* towards the
//!   orange hue (skin) or the teal one opposite it, whichever is nearer (*Balance* moves the
//!   border between the two), weighted by chroma; skin-side colours also gain a little
//!   saturation. Faces go warm, the rest cool.
//! * **Sharpen**: unsharp mask on luma, `c + (Y − blur(Y))·amount`, so edges sharpen without
//!   colour fringes.
//! * **LUT**: a `.cube` file ([`cube`]), applied to the encoded colour with tetrahedral
//!   interpolation.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod cm;
pub mod cube;

use std::sync::Arc;

use majestic_core::params::{
    AUTHOR, CATEGORY, EffectDef, ParamDef, Params, VERSION, angle, checkbox, color, point, popup,
    slider, text,
};
use majestic_core::{Error, Frame, Image, MAX_PIXELS, Px, blur, noise, par};

use cm::{Curve, Film};

macro_rules! tool_head {
    ($on:literal, $str:literal, $ord:literal, $name:literal, $order:expr, $count:expr) => {
        [
            checkbox($on, $name, false),
            slider($str, concat!($name, ": Strength"), 100.0, 0.0, 100.0, 0.0, 100.0, 0),
            slider($ord, concat!($name, ": Order"), $order, 1.0, $count, 1.0, $count, 0),
        ]
    };
}

/// `a` followed by `b` (the parameter table is built from small arrays; `C` must be `A + B`,
/// checked when it is evaluated, at compile time).
const fn cat<const A: usize, const B: usize, const C: usize>(a: [ParamDef; A], b: [ParamDef; B]) -> [ParamDef; C] {
    assert!(A + B == C, "cat: C must be A + B");
    let mut out = [checkbox("x", "x", false); C];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    let mut j = 0;
    while j < B {
        out[A + j] = b[j];
        j += 1;
    }
    out
}

/// Curve points: output % at input 0, 25, 50, 75, 100 %.
macro_rules! curve {
    ($p:literal, $n:literal) => {
        [
            slider(concat!($p, "0"), concat!("Curves: ", $n, " 0%"), 0.0, -50.0, 150.0, 0.0, 100.0, 1),
            slider(concat!($p, "1"), concat!("Curves: ", $n, " 25%"), 25.0, -50.0, 150.0, 0.0, 100.0, 1),
            slider(concat!($p, "2"), concat!("Curves: ", $n, " 50%"), 50.0, -50.0, 150.0, 0.0, 100.0, 1),
            slider(concat!($p, "3"), concat!("Curves: ", $n, " 75%"), 75.0, -50.0, 150.0, 0.0, 100.0, 1),
            slider(concat!($p, "4"), concat!("Curves: ", $n, " 100%"), 100.0, -50.0, 150.0, 0.0, 100.0, 1),
        ]
    };
}

const GLOBAL: [ParamDef; 2] = [
    slider("mix", "Mix", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
    popup(
        "footage",
        "Footage",
        &["Gamma-encoded (sRGB, Rec. 709)", "Linear (Linearize Working Space on)"],
        0,
    ),
];

const SCENE: [ParamDef; 15] = cat::<1, 14, 15>(
    [checkbox("sceneOn", "[1] SCENE: stage on", true)],
    cat::<7, 7, 14>(
        cat::<3, 4, 7>(
            tool_head!("spotOn", "spotStr", "spotOrd", "Light Spot", 1.0, 2.0),
            [
                point("spotCenter", "Light Spot: Center", [0.5, 0.5]),
                slider("spotRadius", "Light Spot: Radius %", 35.0, 1.0, 300.0, 1.0, 150.0, 1),
                slider("spotFeather", "Light Spot: Feather %", 60.0, 0.0, 300.0, 0.0, 150.0, 1),
                slider("spotStops", "Light Spot: Exposure (stops)", 0.7, -4.0, 4.0, -2.0, 2.0, 2),
            ],
        ),
        cat::<3, 4, 7>(
            tool_head!("skinOn", "skinStr", "skinOrd", "Skin Soften", 2.0, 2.0),
            [
                slider("skinRadius", "Skin Soften: Radius (px)", 5.0, 0.5, 60.0, 0.5, 20.0, 1),
                slider("skinDetail", "Skin Soften: Keep Detail", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
                slider("skinRange", "Skin Soften: Skin Range", 100.0, 0.0, 200.0, 0.0, 200.0, 0),
                checkbox("skinShow", "Skin Soften: Show Skin Mask", false),
            ],
        ),
    ),
);

const FILTER: [ParamDef; 22] = cat::<1, 21, 22>(
    [checkbox("filterOn", "[2] FILTER: stage on", true)],
    cat::<7, 14, 21>(
        cat::<3, 4, 7>(
            tool_head!("mistOn", "mistStr", "mistOrd", "Mist", 1.0, 3.0),
            [
                slider("mistThreshold", "Mist: Threshold", 70.0, 0.0, 100.0, 0.0, 100.0, 0),
                slider("mistSize", "Mist: Size %", 4.0, 0.1, 40.0, 0.5, 15.0, 1),
                slider("mistGlow", "Mist: Glow", 60.0, 0.0, 300.0, 0.0, 200.0, 0),
                slider("mistHaze", "Mist: Haze", 15.0, 0.0, 100.0, 0.0, 100.0, 0),
            ],
        ),
        cat::<8, 6, 14>(
            cat::<3, 5, 8>(
                tool_head!("gradOn", "gradStr", "gradOrd", "Grad Filter", 2.0, 3.0),
                [
                    angle("gradAngle", "Grad Filter: Angle", 0.0),
                    point("gradCenter", "Grad Filter: Center", [0.5, 0.45]),
                    slider("gradSoftness", "Grad Filter: Softness %", 40.0, 0.5, 300.0, 1.0, 150.0, 1),
                    slider("gradDensity", "Grad Filter: Density (stops)", 1.0, -4.0, 4.0, -2.0, 3.0, 2),
                    color("gradColor", "Grad Filter: Color", [1.0, 1.0, 1.0, 1.0]),
                ],
            ),
            cat::<3, 3, 6>(
                tool_head!("tempOn", "tempStr", "tempOrd", "Color Temp", 3.0, 3.0),
                [
                    slider("tempWarmth", "Color Temp: Warmth", 25.0, -100.0, 100.0, -100.0, 100.0, 0),
                    slider("tempTint", "Color Temp: Tint (+ magenta)", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
                    slider("tempPreserve", "Color Temp: Keep Brightness", 100.0, 0.0, 100.0, 0.0, 100.0, 0),
                ],
            ),
        ),
    ),
);

const OPTICS: [ParamDef; 33] = cat::<1, 32, 33>(
    [checkbox("opticsOn", "[3] OPTICS: stage on", true)],
    cat::<14, 18, 32>(
        cat::<7, 7, 14>(
            cat::<3, 4, 7>(
                tool_head!("vigOn", "vigStr", "vigOrd", "Vignette", 1.0, 5.0),
                [
                    slider("vigAmount", "Vignette: Amount", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
                    slider("vigSize", "Vignette: Size", 80.0, 1.0, 300.0, 10.0, 150.0, 1),
                    slider("vigFeather", "Vignette: Feather", 70.0, 0.0, 300.0, 0.0, 150.0, 1),
                    slider("vigRoundness", "Vignette: Roundness", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
                ],
            ),
            cat::<3, 4, 7>(
                tool_head!("caOn", "caStr", "caOrd", "Chromatic Aberration", 2.0, 5.0),
                [
                    slider("caAmount", "Chromatic Aberration: Amount (px)", 3.0, 0.0, 60.0, 0.0, 20.0, 1),
                    slider("caStart", "Chromatic Aberration: Start", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
                    point("caCenter", "Chromatic Aberration: Center", [0.5, 0.5]),
                    checkbox("caGreen", "Chromatic Aberration: Green-Magenta", false),
                ],
            ),
        ),
        cat::<5, 13, 18>(
            cat::<3, 2, 5>(
                tool_head!("distOn", "distStr", "distOrd", "Lens Distortion", 3.0, 5.0),
                [
                    slider("distAmount", "Lens Distortion: Amount (+ barrel)", 15.0, -100.0, 100.0, -100.0, 100.0, 0),
                    checkbox("distFill", "Lens Distortion: Scale to Fill", true),
                ],
            ),
            cat::<5, 8, 13>(
                cat::<3, 2, 5>(
                    tool_head!("edgeOn", "edgeStr", "edgeOrd", "Edge Blur", 4.0, 5.0),
                    [
                        slider("edgeBlur", "Edge Blur: Blur %", 0.6, 0.0, 10.0, 0.0, 3.0, 2),
                        slider("edgeStart", "Edge Blur: Start", 45.0, 0.0, 100.0, 0.0, 100.0, 0),
                    ],
                ),
                cat::<3, 5, 8>(
                    tool_head!("halOn", "halStr", "halOrd", "Halation", 5.0, 5.0),
                    [
                        slider("halThreshold", "Halation: Threshold", 65.0, 0.0, 100.0, 0.0, 100.0, 0),
                        slider("halSize", "Halation: Size %", 0.8, 0.05, 10.0, 0.1, 4.0, 2),
                        slider("halAmount", "Halation: Amount", 80.0, 0.0, 300.0, 0.0, 200.0, 0),
                        color("halColor", "Halation: Color", [1.0, 0.3, 0.08, 1.0]),
                        slider("halSpread", "Halation: Edge Only", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
                    ],
                ),
            ),
        ),
    ),
);

const CAPTURE: [ParamDef; 25] = cat::<1, 24, 25>(
    [checkbox("captureOn", "[4] CAPTURE: stage on", true)],
    cat::<9, 15, 24>(
        cat::<4, 5, 9>(
            cat::<3, 1, 4>(
                tool_head!("expoOn", "expoStr", "expoOrd", "Exposure", 1.0, 4.0),
                [slider("expoStops", "Exposure: Stops", 0.0, -6.0, 6.0, -3.0, 3.0, 2)],
            ),
            cat::<3, 2, 5>(
                tool_head!("rollOn", "rollStr", "rollOrd", "Highlight Roll-off", 2.0, 4.0),
                [
                    slider("rollKnee", "Highlight Roll-off: Knee", 70.0, 0.0, 99.0, 30.0, 99.0, 0),
                    slider("rollWhite", "Highlight Roll-off: White Point (stops)", 2.0, 0.0, 8.0, 0.0, 6.0, 2),
                ],
            ),
        ),
        cat::<6, 9, 15>(
            cat::<3, 3, 6>(
                tool_head!("filmOn", "filmStr", "filmOrd", "Film Curve", 3.0, 4.0),
                [
                    slider("filmContrast", "Film Curve: Contrast", 1.4, 1.0, 3.0, 1.0, 2.5, 2),
                    slider("filmToe", "Film Curve: Toe", 20.0, 0.0, 100.0, 0.0, 100.0, 0),
                    slider("filmWhite", "Film Curve: White Point (stops)", 2.5, 0.0, 8.0, 0.0, 6.0, 2),
                ],
            ),
            cat::<3, 6, 9>(
                tool_head!("grainOn", "grainStr", "grainOrd", "Grain", 4.0, 4.0),
                [
                    slider("grainAmount", "Grain: Amount", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
                    slider("grainSize", "Grain: Size (px)", 1.2, 0.3, 8.0, 0.5, 4.0, 2),
                    slider("grainBalance", "Grain: Balance (+ highlights)", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
                    slider("grainColor", "Grain: Color", 25.0, 0.0, 100.0, 0.0, 100.0, 0),
                    checkbox("grainAnimated", "Grain: Animated", true),
                    slider("grainSeed", "Grain: Seed", 0.0, 0.0, 1000.0, 0.0, 100.0, 0),
                ],
            ),
        ),
    ),
);

const GRADE_A: [ParamDef; 33] = cat::<1, 32, 33>(
    [checkbox("gradeOn", "[5] GRADE: stage on", true)],
    cat::<12, 20, 32>(
        cat::<3, 9, 12>(
            tool_head!("lggOn", "lggStr", "lggOrd", "Lift Gamma Gain", 1.0, 8.0),
            [
                angle("liftHue", "Lift: Hue", 200.0),
                slider("liftAmount", "Lift: Color", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
                slider("liftLevel", "Lift: Level", 0.0, -50.0, 50.0, -20.0, 20.0, 1),
                angle("gammaHue", "Gamma: Hue", 30.0),
                slider("gammaAmount", "Gamma: Color", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
                slider("gammaLevel", "Gamma: Level", 0.0, -100.0, 100.0, -50.0, 50.0, 1),
                angle("gainHue", "Gain: Hue", 40.0),
                slider("gainAmount", "Gain: Color", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
                slider("gainLevel", "Gain: Level", 100.0, 0.0, 400.0, 50.0, 200.0, 1),
            ],
        ),
        cat::<3, 17, 20>(
            tool_head!("curveOn", "curveStr", "curveOrd", "Curves", 2.0, 8.0),
            cat::<10, 7, 17>(
                cat::<5, 5, 10>(curve!("curveM", "Master"), curve!("curveR", "Red")),
                cat::<5, 2, 7>(
                    curve!("curveG", "Green"),
                    [
                        // Blue's 0 % and 25 % here; its other points start GRADE_B.
                        slider("curveB0", "Curves: Blue 0%", 0.0, -50.0, 150.0, 0.0, 100.0, 1),
                        slider("curveB1", "Curves: Blue 25%", 25.0, -50.0, 150.0, 0.0, 100.0, 1),
                    ],
                ),
            ),
        ),
    ),
);

const GRADE_B: [ParamDef; 39] = cat::<3, 36, 39>(
    [
        slider("curveB2", "Curves: Blue 50%", 50.0, -50.0, 150.0, 0.0, 100.0, 1),
        slider("curveB3", "Curves: Blue 75%", 75.0, -50.0, 150.0, 0.0, 100.0, 1),
        slider("curveB4", "Curves: Blue 100%", 100.0, -50.0, 150.0, 0.0, 100.0, 1),
    ],
    cat::<15, 21, 36>(
        cat::<6, 9, 15>(
            cat::<3, 3, 6>(
                tool_head!("hsOn", "hsStr", "hsOrd", "Hue/Saturation", 3.0, 8.0),
                [
                    angle("hsHue", "Hue/Saturation: Hue", 0.0),
                    slider("hsSat", "Hue/Saturation: Saturation", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
                    slider("hsVibrance", "Hue/Saturation: Vibrance", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
                ],
            ),
            cat::<3, 6, 9>(
                tool_head!("rngOn", "rngStr", "rngOrd", "Color Range", 4.0, 8.0),
                [
                    angle("rngHue", "Color Range: Target Hue", 30.0),
                    slider("rngWidth", "Color Range: Width (deg)", 40.0, 2.0, 180.0, 5.0, 120.0, 0),
                    slider("rngSoftness", "Color Range: Softness (deg)", 20.0, 0.0, 90.0, 0.0, 60.0, 0),
                    angle("rngShift", "Color Range: Hue Shift", 0.0),
                    slider("rngSat", "Color Range: Saturation", 100.0, 0.0, 300.0, 0.0, 200.0, 0),
                    slider("rngLight", "Color Range: Lightness", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
                ],
            ),
        ),
        cat::<10, 11, 21>(
            cat::<5, 5, 10>(
                cat::<3, 2, 5>(
                    tool_head!("contOn", "contStr", "contOrd", "Contrast", 5.0, 8.0),
                    [
                        slider("contAmount", "Contrast: Amount", 100.0, 0.0, 300.0, 50.0, 200.0, 0),
                        slider("contPivot", "Contrast: Pivot", 46.0, 0.0, 100.0, 0.0, 100.0, 0),
                    ],
                ),
                cat::<3, 2, 5>(
                    tool_head!("toOn", "toStr", "toOrd", "Teal & Orange", 6.0, 8.0),
                    [
                        slider("toPush", "Teal & Orange: Push", 40.0, 0.0, 100.0, 0.0, 100.0, 0),
                        slider("toBalance", "Teal & Orange: Balance (+ orange)", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
                    ],
                ),
            ),
            cat::<5, 6, 11>(
                cat::<3, 2, 5>(
                    tool_head!("sharpOn", "sharpStr", "sharpOrd", "Sharpen", 7.0, 8.0),
                    [
                        slider("sharpRadius", "Sharpen: Radius (px)", 1.0, 0.3, 6.0, 0.3, 4.0, 2),
                        slider("sharpAmount", "Sharpen: Amount", 60.0, 0.0, 300.0, 0.0, 200.0, 0),
                    ],
                ),
                cat::<3, 3, 6>(
                    tool_head!("lutOn", "lutStr", "lutOrd", "LUT", 8.0, 8.0),
                    [
                        text("lutFile", "LUT: .cube File", ""),
                        popup("lutSpace", "LUT: Input", &["Encoded (most LUTs)", "Linear"], 0),
                        checkbox("lutClamp", "LUT: Clamp Input 0-1", true),
                    ],
                ),
            ),
        ),
    ),
);

const N_BASE: usize = 2 + 15 + 22 + 33 + 25 + 33 + 39;
const N_PARAMS: usize = N_BASE + 18;

pub const PARAMS: &[ParamDef] = &{
    let a = cat::<2, 15, 17>(GLOBAL, SCENE);
    let b = cat::<17, 22, 39>(a, FILTER);
    let c = cat::<39, 33, 72>(b, OPTICS);
    let d = cat::<72, 25, 97>(c, CAPTURE);
    let e = cat::<97, 33, 130>(d, GRADE_A);
    let f = cat::<130, 39, N_BASE>(e, GRADE_B);
    // Added later, so they sit at the end of the table.
    // Added in 1.24.
    let g = cat::<N_BASE, 10, { N_BASE + 10 }>(
        f,
        cat::<1, 9, 10>(
            [popup("halCombine", "Halation: Combine", &["Add", "Screen", "Halation Only"], 0)],
            cat::<3, 6, 9>(
                tool_head!("tintOn", "tintStr", "tintOrd", "Tint", 8.0, 8.0),
                [
                    color("tintLights", "Tint: Lights", [1.0, 1.0, 1.0, 1.0]),
                    color("tintDarks", "Tint: Darks", [0.0, 0.0, 0.0, 1.0]),
                    slider("tintSat", "Tint: Source Saturation %", 100.0, -200.0, 800.0, 0.0, 200.0, 0),
                    slider("tintScale", "Tint: Scale Lights %", 100.0, 0.0, 1000.0, 0.0, 200.0, 0),
                    slider("tintOffset", "Tint: Offset Darks %", 0.0, -800.0, 200.0, -50.0, 50.0, 1),
                    slider("halColorSpread", "Halation: Color Spread %", 0.0, 0.0, 500.0, 0.0, 200.0, 0),
                ],
            ),
        ),
    );
    cat::<{ N_BASE + 10 }, 8, N_PARAMS>(
        g,
        [
            slider("skinShine", "Skin Soften: Reduce Shine %", 0.0, 0.0, 100.0, 0.0, 100.0, 0),
            slider("skinShineSat", "Skin Soften: Shine Saturation %", 100.0, 0.0, 400.0, 0.0, 200.0, 0),
            slider("skinShineThr", "Skin Soften: Shine Threshold %", 90.0, 0.0, 100.0, 0.0, 100.0, 0),
            slider("skinShadow", "Skin Soften: Soften Shadows %", 0.0, -100.0, 100.0, -100.0, 100.0, 0),
            slider("skinShadowThr", "Skin Soften: Shadow Threshold %", 60.0, 0.0, 100.0, 0.0, 100.0, 0),
            slider("halInner", "Halation: Inside Softness %", 0.0, 0.0, 10.0, 0.0, 3.0, 2),
            slider("halBand", "Halation: Edge Band Width %", 0.0, 0.0, 20.0, 0.0, 5.0, 2),
            slider("halFalloff", "Halation: Edge Band Falloff %", 50.0, 0.0, 100.0, 0.0, 100.0, 0),
        ],
    )
};

pub const DEF: EffectDef = EffectDef {
    id: "com.majestic.looks",
    name: "M_Looks",
    category: CATEGORY,
    version: VERSION,
    author: AUTHOR,
    description: "Build a look from a stack of tools in five stages: Scene, Filter, Optics, Capture and Grade (exposure, mist, halation, film curve, grain, lift/gamma/gain, curves, LUT...). Native helper only.",
    params: PARAMS,
};

// ------------------------------------------------------------------ the stack

/// The five stages, in the order light meets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Scene,
    Filter,
    Optics,
    Capture,
    Grade,
}

/// Every tool: its stage, its id prefix (`<id>On`, `<id>Str`, `<id>Ord`) and its place in the
/// stage (ties in Order keep this order).
pub const TOOLS: &[(Stage, &str)] = &[
    (Stage::Scene, "spot"),
    (Stage::Scene, "skin"),
    (Stage::Filter, "mist"),
    (Stage::Filter, "grad"),
    (Stage::Filter, "temp"),
    (Stage::Optics, "vig"),
    (Stage::Optics, "ca"),
    (Stage::Optics, "dist"),
    (Stage::Optics, "edge"),
    (Stage::Optics, "hal"),
    (Stage::Capture, "expo"),
    (Stage::Capture, "roll"),
    (Stage::Capture, "film"),
    (Stage::Capture, "grain"),
    (Stage::Grade, "lgg"),
    (Stage::Grade, "curve"),
    (Stage::Grade, "hs"),
    (Stage::Grade, "rng"),
    (Stage::Grade, "cont"),
    (Stage::Grade, "to"),
    (Stage::Grade, "sharp"),
    (Stage::Grade, "lut"),
    (Stage::Grade, "tint"),
];

fn stage_on(p: &Params, s: Stage) -> bool {
    p.b(match s {
        Stage::Scene => "sceneOn",
        Stage::Filter => "filterOn",
        Stage::Optics => "opticsOn",
        Stage::Capture => "captureOn",
        Stage::Grade => "gradeOn",
    })
}

fn id(prefix: &str, suffix: &str) -> String {
    format!("{prefix}{suffix}")
}

/// The tools to run, in order, with their strengths (0–1): the ones switched on, in a stage
/// that is on, at a strength above 0; stages in order, tools by Order within each.
pub fn plan(p: &Params) -> Vec<(Stage, &'static str, f32)> {
    let mut out: Vec<(Stage, f64, usize, &'static str, f32)> = vec![];
    for (i, &(stage, t)) in TOOLS.iter().enumerate() {
        if !stage_on(p, stage) || !p.b(&id(t, "On")) {
            continue;
        }
        let s = (p.f(&id(t, "Str")) / 100.0) as f32;
        if s <= 0.0 {
            continue;
        }
        out.push((stage, p.f(&id(t, "Ord")).round(), i, t, s.min(1.0)));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    out.into_iter().map(|(s, _, _, t, k)| (s, t, k)).collect()
}

// ------------------------------------------------------------------ per-pixel tools

/// A tool that needs only the pixel and its position, ready to run.
#[derive(Clone, Debug)]
enum Point {
    /// Linear → encoded (into Grade) and back.
    Encode,
    Decode,
    Spot { c: [f32; 2], r0: f32, r1: f32, stops: f32 },
    Grad { c: [f32; 2], n: [f32; 2], half: f32, factor: [f32; 3] },
    Temp { gain: [f32; 3] },
    Vig { c: [f32; 2], inv: [f32; 2], curve: majestic_lens_vignette::Falloff, amount: f32 },
    Expo { gain: f32 },
    Roll { k: f32, w: f32 },
    Film(Film),
    Lgg { lift: [f32; 3], gain: [f32; 3], inv_gamma: [f32; 3] },
    Curves { rgb: [Curve; 3], master: Curve },
    Hs { sin: f32, cos: f32, sat: f32, vib: f32 },
    Range { hue: f32, width: f32, soft: f32, shift: f32, sat: f32, light: f32 },
    Contrast { k: f32, pivot: f32 },
    TealOrange { orange: f32, push: f32, border: f32 },
    Tint { lo: [f32; 3], hi: [f32; 3], sat: f32, scale: f32, offset: f32 },
    Lut { lut: Arc<cube::Lut>, linear: bool, clamp: bool },
}

/// The colour push of a lift / gamma / gain wheel: the hue's colour minus its luma, scaled to a
/// largest channel of 1 (luminance 0: it tints without brightening).
fn wheel(hue_deg: f32) -> [f32; 3] {
    let c = cm::hue_rgb(hue_deg);
    let y = cm::luma(c);
    let d = [c[0] - y, c[1] - y, c[2] - y];
    let m = d.iter().fold(0.0f32, |a, v| a.max(v.abs())).max(1e-6);
    [d[0] / m, d[1] / m, d[2] / m]
}

impl Point {
    #[inline]
    fn run(&self, c: [f32; 3], x: f32, y: f32) -> [f32; 3] {
        match self {
            Point::Encode => [cm::encode(c[0]), cm::encode(c[1]), cm::encode(c[2])],
            Point::Decode => [cm::decode(c[0]), cm::decode(c[1]), cm::decode(c[2])],
            Point::Spot { c: o, r0, r1, stops } => {
                let d = ((x - o[0]).powi(2) + (y - o[1]).powi(2)).sqrt();
                let w = 1.0 - cm::smoothstep(*r0, *r1, d);
                let g = (stops * w).exp2();
                [c[0] * g, c[1] * g, c[2] * g]
            }
            Point::Grad { c: o, n, half, factor } => {
                // Signed distance along the normal (towards the dense side), over the softness.
                let d = (x - o[0]) * n[0] + (y - o[1]) * n[1];
                let t = cm::smoothstep(-half, *half, d);
                [
                    c[0] * (1.0 + (factor[0] - 1.0) * t),
                    c[1] * (1.0 + (factor[1] - 1.0) * t),
                    c[2] * (1.0 + (factor[2] - 1.0) * t),
                ]
            }
            Point::Temp { gain } => [c[0] * gain[0], c[1] * gain[1], c[2] * gain[2]],
            Point::Vig { c: o, inv, curve, amount } => {
                let (nx, ny) = ((x - o[0]) * inv[0], (y - o[1]) * inv[1]);
                let v = curve.at((nx * nx + ny * ny).sqrt());
                let g = 1.0 - amount * v;
                [c[0] * g, c[1] * g, c[2] * g]
            }
            Point::Expo { gain } => [c[0] * gain, c[1] * gain, c[2] * gain],
            Point::Roll { k, w } => {
                let m = c[0].max(c[1]).max(c[2]);
                if m <= *k {
                    return c;
                }
                let r = cm::rolloff(m, *k, *w) / m;
                [c[0] * r, c[1] * r, c[2] * r]
            }
            Point::Film(f) => [f.at(c[0]), f.at(c[1]), f.at(c[2])],
            Point::Lgg { lift, gain, inv_gamma } => {
                let mut o = [0.0f32; 3];
                for i in 0..3 {
                    let v = lift[i] + c[i] * (gain[i] - lift[i]);
                    o[i] = if v > 0.0 { majestic_core::fast::min(v.powf(inv_gamma[i]), 65_504.0) } else { v };
                }
                o
            }
            Point::Curves { rgb, master } => [
                master.at(rgb[0].at(c[0])),
                master.at(rgb[1].at(c[1])),
                master.at(rgb[2].at(c[2])),
            ],
            Point::Hs { sin, cos, sat, vib } => {
                let s = if *vib != 0.0 {
                    let (_, hs) = cm::hue_sat(c);
                    sat * (1.0 + vib * (1.0 - hs.clamp(0.0, 1.0)))
                } else {
                    *sat
                }
                .max(0.0);
                let v = cm::to_ycc(c);
                let (cb, cr) = (v[1] * cos - v[2] * sin, v[1] * sin + v[2] * cos);
                cm::from_ycc([v[0], cb * s, cr * s])
            }
            Point::Range { hue, width, soft, shift, sat, light } => {
                let (h, s) = cm::hue_sat(c);
                let d = cm::angle_diff(h, *hue).abs();
                let w = (1.0 - cm::smoothstep(width / 2.0, width / 2.0 + soft.max(0.5), d))
                    * cm::smoothstep(0.03, 0.15, s);
                if w <= 0.0 {
                    return c;
                }
                let mut o = cm::rotate_sat(c, shift * w, 1.0 + (sat - 1.0) * w);
                let l = light * 0.5 * w;
                for v in &mut o {
                    *v += l;
                }
                o
            }
            Point::Contrast { k, pivot } => [
                pivot + (c[0] - pivot) * k,
                pivot + (c[1] - pivot) * k,
                pivot + (c[2] - pivot) * k,
            ],
            Point::TealOrange { orange, push, border } => {
                let v = cm::to_ycc(c);
                let len = (v[1] * v[1] + v[2] * v[2]).sqrt();
                if len < 1e-5 {
                    return c;
                }
                let ang = v[2].atan2(v[1]).to_degrees();
                let teal = orange + 180.0;
                let to_orange = cm::angle_diff(*orange, ang);
                let (target_diff, warm) = if to_orange.abs() <= *border {
                    (to_orange, true)
                } else {
                    (cm::angle_diff(teal, ang), false)
                };
                let w = cm::smoothstep(0.005, 0.06, len) * push;
                let a = (ang + target_diff * w).to_radians();
                let l2 = len * if warm { 1.0 + 0.15 * w } else { 1.0 };
                cm::from_ycc([v[0], l2 * a.cos(), l2 * a.sin()])
            }
            Point::Tint { lo, hi, sat, scale, offset } => {
                let l = cm::luma(c);
                [0, 1, 2].map(|i| {
                    let v = l + (c[i] - l) * sat;
                    let v = lo[i] + (hi[i] - lo[i]) * v;
                    v * scale + offset * (1.0 - v).max(0.0)
                })
            }
            Point::Lut { lut, linear, clamp } => {
                let mut i = if *linear { [cm::decode(c[0]), cm::decode(c[1]), cm::decode(c[2])] } else { c };
                if *clamp {
                    for v in &mut i {
                        *v = v.clamp(0.0, 1.0);
                    }
                }
                let o = lut.at(i);
                if *linear { [cm::encode(o[0]), cm::encode(o[1]), cm::encode(o[2])] } else { o }
            }
        }
    }
}

// ------------------------------------------------------------------ neighbourhood tools

#[derive(Clone, Debug)]
enum Spatial {
    /// `tone`: reduce shine, shine saturation, shine threshold, soften shadows, shadow threshold.
    Skin { sigma: f32, delta: f32, range: f32, show: bool, tone: [f32; 5] },
    Mist { thr: f32, sigma: f32, glow: f32, haze: f32 },
    Ca { k: f32, start: f32, c: [f32; 2], green: bool },
    Dist { k: f32, zoom: f32 },
    Edge { sigma: f32, start: f32 },
    /// `band`: inside softness sigma, edge band sigma (both px, 0 = off) and the band's exponent.
    Halation { thr: f32, sigma: f32, amount: f32, color: [f32; 3], edge: f32, combine: usize, spread: f32, band: [f32; 3] },
    Grain { amount: f32, sigma: f32, balance: f32, color: f32, seed: u32 },
    Sharpen { sigma: f32, amount: f32 },
}

/// One step of the plan.
#[derive(Clone, Debug)]
enum Step {
    Point(Point, f32),
    Spatial(Spatial, f32),
}

/// Straight colour plus alpha, while the look is worked on.
type Work = Vec<Px>;

/// A Gaussian blur kept at the pyramid level it was computed on, read back by bilinear
/// interpolation at full-resolution points.
///
/// A wide blur doesn't need full resolution: the image is halved `l` times until the blur is
/// about a pixel wide there ([`majestic_core::glow::level_for`]), blurred by what is left once
/// the resampling's own blur is taken off, `σ_l = sqrt(σ²/4^l − resample_variance(l))` (the same
/// sum M_BloomGlow uses), and read where it is needed. Reading a level-`l` image bilinearly is
/// the same tent filter the 2× upsampling uses, so no full-size copy of the blur is made. The
/// first halving reads the working picture directly through a mapping (premultiply, or the
/// highlight pass), so no full-size intermediate is made either.
struct Low {
    img: Image,
    inv: f32,
}

impl Low {
    /// The blurred value at full-resolution point `(fx, fy)` (pixel centres at `i + 0.5`).
    #[inline]
    fn at(&self, fx: f32, fy: f32) -> Px {
        let (w, h) = (self.img.width, self.img.height);
        if w == 0 || h == 0 {
            return [0.0; 4];
        }
        let x = (fx * self.inv - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (fy * self.inv - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let d = &self.img.data;
        let (Some(a), Some(b), Some(c), Some(e)) = (
            d.get(y0 * w + x0),
            d.get(y0 * w + x1),
            d.get(y1 * w + x0),
            d.get(y1 * w + x1),
        ) else {
            return [0.0; 4];
        };
        let (wa, wb, wc, we) = ((1.0 - tx) * (1.0 - ty), tx * (1.0 - ty), (1.0 - tx) * ty, tx * ty);
        [
            a[0] * wa + b[0] * wb + c[0] * wc + e[0] * we,
            a[1] * wa + b[1] * wb + c[1] * wc + e[1] * we,
            a[2] * wa + b[2] * wb + c[2] * wc + e[2] * we,
            a[3] * wa + b[3] * wb + c[3] * wc + e[3] * we,
        ]
    }
}

/// `f` of every pixel of `w`, blurred by σ px (see [`Low`]).
fn low_blur(w: &[Px], width: usize, height: usize, sigma: f32, f: impl Fn(Px) -> Px + Sync) -> Low {
    let s = f64::from(sigma.max(0.0));
    let l = majestic_core::glow::levels(&[s], width, height).first().copied().unwrap_or(0);
    let mut img = if l == 0 {
        let mut full = Image::new(width, height);
        par::rows(&mut full.data, width.max(1), |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                if let Some(p) = w.get(y0 * width + i) {
                    *o = f(*p);
                }
            }
        });
        full
    } else {
        let mut cur = majestic_core::pyramid::down2_map(w, width, height, &f);
        for k in 2..=l {
            cur = majestic_core::pyramid::down_to(&cur, k);
        }
        cur
    };
    let v = if l == 0 {
        s * s
    } else {
        (s * s / 4f64.powi(l as i32) - majestic_core::pyramid::resample_variance(l)).max(0.0)
    };
    if v > 0.0 {
        blur::gaussian(&mut img, v.sqrt(), v.sqrt());
    }
    Low { img, inv: 1.0 / (1u32 << l) as f32 }
}

/// Premultiplied, for blurring colour.
#[inline]
fn premul(p: Px) -> Px {
    [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]
}

/// The straight colour of a premultiplied blurred value.
#[inline]
fn straight(q: Px) -> [f32; 3] {
    if q[3] > 1e-6 { [q[0] / q[3], q[1] / q[3], q[2] / q[3]] } else { [0.0; 3] }
}

/// The light above `thr` (a soft knee of 25 % on luminance), premultiplied: what glows.
fn bright(thr: f32) -> impl Fn(Px) -> Px + Sync {
    let knee = (thr * 0.25).max(1e-4);
    move |p: Px| {
        let l = cm::luma([p[0], p[1], p[2]]);
        let b = majestic_core::color::soft_threshold(l, thr, knee);
        let k = if l > 1e-6 { b / l } else { 0.0 } * p[3];
        [p[0] * k, p[1] * k, p[2] * k, 0.0]
    }
}

/// Bilinear read of channel `ch` of straight colour `w` at `(fx, fy)` (pixel centres at
/// `i + 0.5`), edges repeated.
#[inline]
fn read(w: &[Px], width: usize, height: usize, fx: f32, fy: f32, ch: usize) -> f32 {
    let x = (fx - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (fy - 0.5).clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (tx, ty) = (x - x0 as f32, y - y0 as f32);
    let g = |xx: usize, yy: usize| w.get(yy * width + xx).map_or(0.0, |p| p[ch]);
    let top = g(x0, y0) + (g(x1, y0) - g(x0, y0)) * tx;
    let bot = g(x0, y1) + (g(x1, y1) - g(x0, y1)) * tx;
    top + (bot - top) * ty
}

/// Run one neighbourhood tool on `w` (strength `s`); `encoded` says whether `w` holds encoded
/// values (Grade) or linear light.
fn run_spatial(op: &Spatial, s: f32, w: &mut Work, width: usize, height: usize, encoded: bool) {
    let n = width * height;
    if n == 0 {
        return;
    }
    let half_diag = 0.5 * ((width * width + height * height) as f32).sqrt();
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let mix = |o: &mut Px, v: [f32; 3]| {
        for i in 0..3 {
            o[i] += (v[i] - o[i]) * s;
        }
    };
    // Full-resolution point of pixel `i` of a band starting at row `y0`.
    let at = |y0: usize, i: usize| ((i % width) as f32 + 0.5, (y0 + i / width) as f32 + 0.5);
    match op {
        Spatial::Skin { sigma, delta, range, show, tone } => {
            let b = low_blur(w, width, height, *sigma, premul);
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let q = straight(b.at(x, y));
                    let enc = |v: f32| if encoded { v } else { cm::encode(v) };
                    let m = (cm::skin([enc(o[0]), enc(o[1]), enc(o[2])]) * range).min(1.0);
                    let d = ((q[0] - o[0]).abs() + (q[1] - o[1]).abs() + (q[2] - o[2]).abs()) / 3.0;
                    let k = m * majestic_core::fast::exp(-(d / delta).powi(2));
                    if *show {
                        let v = if encoded { k } else { cm::decode(k) };
                        *o = [v, v, v, o[3]];
                    } else {
                        let mut v = [o[0] + (q[0] - o[0]) * k, o[1] + (q[1] - o[1]) * k, o[2] + (q[2] - o[2]) * k];
                        let [shine, sat, hi, shadow, lo] = *tone;
                        if shine != 0.0 || sat != 1.0 || shadow != 0.0 {
                            v = skin_tone(v, m, encoded, [shine, sat, hi, shadow, lo]);
                        }
                        mix(o, v);
                    }
                }
            });
        }
        Spatial::Mist { thr, sigma, glow, haze } => {
            let g = low_blur(w, width, height, *sigma, bright(*thr));
            let b = (*haze > 0.0).then(|| low_blur(w, width, height, *sigma, premul));
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let q = g.at(x, y);
                    let a = o[3].max(1e-6);
                    let mut v = [o[0], o[1], o[2]];
                    if let Some(b) = &b {
                        let bp = straight(b.at(x, y));
                        for k in 0..3 {
                            v[k] += (bp[k] - v[k]) * haze;
                        }
                    }
                    for k in 0..3 {
                        v[k] += q[k] / a * glow;
                    }
                    mix(o, v);
                }
            });
        }
        Spatial::Ca { k, start, c, green } => {
            let src = w.clone();
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let (dx, dy) = (x - c[0], y - c[1]);
                    let r = (dx * dx + dy * dy).sqrt() / half_diag;
                    let sh = k * cm::smoothstep(*start, 1.0, r) * r * r;
                    let v = if *green {
                        // Green against magenta: green moves, red and blue stay.
                        let g = read(&src, width, height, c[0] + dx * (1.0 + sh), c[1] + dy * (1.0 + sh), 1);
                        [o[0], g, o[2]]
                    } else {
                        [
                            read(&src, width, height, c[0] + dx * (1.0 - sh), c[1] + dy * (1.0 - sh), 0),
                            o[1],
                            read(&src, width, height, c[0] + dx * (1.0 + sh), c[1] + dy * (1.0 + sh), 2),
                        ]
                    };
                    mix(o, v);
                }
            });
        }
        Spatial::Dist { k, zoom } => {
            let src = w.clone();
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let (dx, dy) = ((x - cx) * zoom, (y - cy) * zoom);
                    let r2 = (dx * dx + dy * dy) / (half_diag * half_diag);
                    let f = 1.0 + k * r2;
                    let (sx, sy) = (cx + dx * f, cy + dy * f);
                    mix(o, [
                        read(&src, width, height, sx, sy, 0),
                        read(&src, width, height, sx, sy, 1),
                        read(&src, width, height, sx, sy, 2),
                    ]);
                }
            });
        }
        Spatial::Edge { sigma, start } => {
            let levels = [
                low_blur(w, width, height, sigma / 3.0, premul),
                low_blur(w, width, height, sigma * 2.0 / 3.0, premul),
                low_blur(w, width, height, *sigma, premul),
            ];
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let r = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / half_diag;
                    let t = 3.0 * cm::smoothstep(*start, 1.0, r);
                    if t <= 0.0 {
                        continue;
                    }
                    let lv = (t.floor() as usize).min(2);
                    let f = t - lv as f32;
                    let a = if lv == 0 { [o[0], o[1], o[2]] } else { straight(levels[lv - 1].at(x, y)) };
                    let b = straight(levels[lv].at(x, y));
                    mix(o, [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]);
                }
            });
        }
        Spatial::Halation { thr, sigma, amount, color, edge, combine, spread, band } => {
            let [inner, band_sigma, power] = *band;
            // Edge Band: only the rim of a bright area gives light back.
            let rim: Option<Vec<Px>> = (band_sigma > 0.0).then(|| {
                let t = *thr;
                let cover = low_blur(w, width, height, band_sigma, move |p| [if cm::luma([p[0], p[1], p[2]]) > t { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
                let mut out = w.to_vec();
                par::rows(&mut out, width, |y0, rows| {
                    for (i, p) in rows.iter_mut().enumerate() {
                        let (x, y) = at(y0, i);
                        let k = ((1.0 - cover.at(x, y)[0]) * 2.0).clamp(0.0, 1.0).powf(power);
                        p[0] *= k;
                        p[1] *= k;
                        p[2] *= k;
                    }
                });
                out
            });
            let light: &[Px] = rim.as_deref().unwrap_or(w);
            // Inside Softness: the picture as it is now, blurred, for the bright areas.
            let soft = (inner > 0.0).then(|| low_blur(w, width, height, inner, premul));
            let g = low_blur(light, width, height, *sigma, bright(*thr));
            // Color Spread: red scatters wider than green, blue narrower.
            let other = (*spread > 0.0).then(|| [sigma * (1.0 + spread), sigma / (1.0 + spread)].map(|s| low_blur(light, width, height, s, bright(*thr))));
            // "Edge Only": the glow minus a share of the highlight itself, so it rings the
            // bright area instead of filling it.
            let core = (*edge > 0.0).then(|| low_blur(light, width, height, sigma * 0.2, bright(*thr)));
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let q = g.at(x, y);
                    let a = o[3].max(1e-6);
                    let mut l = cm::luma([q[0], q[1], q[2]]);
                    let mut wide = other.as_ref().map(|[r, b]| {
                        let (r, b) = (r.at(x, y), b.at(x, y));
                        [cm::luma([r[0], r[1], r[2]]), l, cm::luma([b[0], b[1], b[2]])]
                    });
                    if let Some(c) = &core {
                        let c = c.at(x, y);
                        let less = edge * cm::luma([c[0], c[1], c[2]]);
                        l = (l - less).max(0.0);
                        wide = wide.map(|v| v.map(|v| (v - less).max(0.0)));
                    }
                    let add = l / a * amount;
                    if let Some(b) = &soft {
                        let m = ((cm::luma([o[0], o[1], o[2]]) / thr.max(1e-4) - 0.75) * 4.0).clamp(0.0, 1.0);
                        if m > 0.0 {
                            let q = straight(b.at(x, y));
                            for c in 0..3 {
                                o[c] += (q[c] - o[c]) * m;
                            }
                        }
                    }
                    let v = [0, 1, 2].map(|c| {
                        let g = color[c] * wide.map_or(add, |v| v[c] / a * amount);
                        match combine {
                            1 => o[c] + g * (1.0 - o[c]).max(0.0),
                            2 => g,
                            _ => o[c] + g,
                        }
                    });
                    mix(o, v);
                }
            });
        }
        Spatial::Grain { amount, sigma, balance, color, seed } => {
            // Four noise channels (R, G, B, mono), blurred to the grain size, their standard
            // deviation restored to 1: a Gaussian blur of unit white noise leaves variance
            // 1/(4πσ²) (for σ ≳ 0.7 px), so scale by sqrt(4π)·σ.
            let mut nimg = Image::new(width, height);
            par::rows(&mut nimg.data, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = ((i % width) as u32, (y0 + i / width) as u32);
                    for (c, v) in o.iter_mut().enumerate() {
                        *v = noise::white_gauss(x, y, seed.wrapping_add((c as u32).wrapping_mul(0x9E37_79B9)));
                    }
                }
            });
            let restore = if *sigma > 0.35 {
                blur::gaussian(&mut nimg, f64::from(*sigma), f64::from(*sigma));
                (4.0 * std::f32::consts::PI).sqrt() * sigma.max(0.7)
            } else {
                1.0
            };
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let Some(nz) = nimg.data.get(y0 * width + i) else { continue };
                    let l = cm::luma([o[0], o[1], o[2]]);
                    let le = if encoded { l } else { cm::encode(l.max(0.0)) }.clamp(0.0, 1.0);
                    let wgt = (4.0 * le * (1.0 - le) * (1.0 + balance * (le - 0.5) * 2.0)).max(0.0);
                    let mut v = [o[0], o[1], o[2]];
                    for k in 0..3 {
                        let n = (nz[3] + (nz[k] - nz[3]) * color) * restore;
                        let e = (n * amount * wgt).exp2();
                        v[k] = if encoded {
                            // On encoded values: the same density change, in encoded terms.
                            cm::encode(cm::decode(v[k]) * e)
                        } else {
                            v[k] * e
                        };
                    }
                    mix(o, v);
                }
            });
        }
        Spatial::Sharpen { sigma, amount } => {
            let b = low_blur(w, width, height, *sigma, premul);
            par::rows(w, width, |y0, band| {
                for (i, o) in band.iter_mut().enumerate() {
                    let (x, y) = at(y0, i);
                    let q = straight(b.at(x, y));
                    let d = (cm::luma([o[0], o[1], o[2]]) - cm::luma(q)) * amount;
                    mix(o, [o[0] + d, o[1] + d, o[2] + d]);
                }
            });
        }
    }
}

// ------------------------------------------------------------------ building the steps

fn deg(p: &Params, id: &str) -> f32 {
    p.f(id) as f32
}

fn pct(p: &Params, id: &str) -> f32 {
    (p.f(id) / 100.0) as f32
}

/// *Reduce Shine* and *Soften Shadows* on a skin pixel, weighted by the skin mask `m`.
fn skin_tone(v: [f32; 3], m: f32, encoded: bool, [shine, sat, hi, shadow, lo]: [f32; 5]) -> [f32; 3] {
    let l = cm::luma(v).max(0.0);
    let le = if encoded { l } else { cm::encode(l) };
    let over = (le - hi).max(0.0);
    let to = (le - over * shine * m + (lo - le).max(0.0) * shadow * m).max(0.0);
    let gain = if le <= 1e-5 {
        1.0
    } else if encoded {
        to / le
    } else {
        cm::decode(to) / l.max(1e-6)
    };
    let shiny = (over / (1.0 - hi).max(0.05)).min(1.0) * m;
    let s = 1.0 + (sat - 1.0) * shiny;
    let nl = l * gain;
    v.map(|c| (nl + (c * gain - nl) * s).max(0.0))
}

/// The step for tool `t`, or `None` when it would do nothing (a neutral setting) or can't run.
fn step(
    t: &str,
    p: &Params,
    frame: &Frame,
    time: f64,
) -> Result<Option<Step>, Error> {
    let (w, h) = (frame.width as f32, frame.height as f32);
    let px = |v: f64| (v * frame.scale) as f32;
    let of_h = |id: &str| (p.f(id) / 100.0) as f32 * h;
    let size = [frame.width as f64, frame.height as f64];
    let pt = |id: &str| {
        let v = p.point(id, size);
        [v[0] as f32, v[1] as f32]
    };
    let lin_thr = |id: &str| cm::decode(pct(p, id));
    let point = |q: Point| Some(Step::Point(q, 0.0));
    let spatial = |q: Spatial| Some(Step::Spatial(q, 0.0));
    Ok(match t {
        "spot" => {
            let stops = p.f("spotStops") as f32;
            let r = of_h("spotRadius");
            let f = of_h("spotFeather");
            (stops != 0.0).then_some(()).and_then(|_| point(Point::Spot { c: pt("spotCenter"), r0: r, r1: r + f.max(0.5), stops }))
        }
        "skin" => spatial(Spatial::Skin {
            sigma: px(p.f("skinRadius")).max(0.3),
            // Keep Detail 100 %: only differences under ~2 % are smoothed; 0 %: up to ~30 %.
            delta: 0.02 + 0.3 * (1.0 - pct(p, "skinDetail")).powi(2),
            range: pct(p, "skinRange"),
            show: p.b("skinShow"),
            tone: [pct(p, "skinShine"), pct(p, "skinShineSat"), pct(p, "skinShineThr"), pct(p, "skinShadow"), pct(p, "skinShadowThr")],
        }),
        "mist" => spatial(Spatial::Mist {
            thr: lin_thr("mistThreshold"),
            sigma: of_h("mistSize").max(0.3),
            glow: pct(p, "mistGlow"),
            haze: pct(p, "mistHaze"),
        }),
        "grad" => {
            let a = deg(p, "gradAngle").to_radians();
            // Angle 0: the dense side is up (−y on screen).
            let n = [a.sin(), -a.cos()];
            let col = p.color("gradColor");
            let l = cm::luma([col[0], col[1], col[2]]).max(1e-4);
            let nd = (-(p.f("gradDensity") as f32)).exp2();
            let factor = [col[0] / l * nd, col[1] / l * nd, col[2] / l * nd];
            point(Point::Grad { c: pt("gradCenter"), n, half: of_h("gradSoftness").max(0.5) / 2.0, factor })
        }
        "temp" => {
            let k = pct(p, "tempWarmth");
            let t = pct(p, "tempTint");
            let mut g = [(0.35 * k).exp2(), (-0.25 * t).exp2(), (-0.35 * k).exp2()];
            let keep = pct(p, "tempPreserve");
            let l = cm::luma(g);
            let norm = 1.0 + (1.0 / l - 1.0) * keep;
            for v in &mut g {
                *v *= norm;
            }
            point(Point::Temp { gain: g })
        }
        "vig" => {
            let (sx, sy) = majestic_lens_vignette::axes(f64::from(w), f64::from(h), p.f("vigRoundness") / 100.0);
            let curve = majestic_lens_vignette::Falloff::new(false, p.f("vigSize") / 100.0, p.f("vigFeather") / 100.0);
            point(Point::Vig {
                c: [w / 2.0, h / 2.0],
                inv: [(1.0 / sx) as f32, (1.0 / sy) as f32],
                curve,
                amount: pct(p, "vigAmount"),
            })
        }
        "ca" => {
            let half_diag = 0.5 * (w * w + h * h).sqrt();
            let k = px(p.f("caAmount")) / half_diag.max(1.0);
            (k > 0.0).then_some(()).and_then(|_| {
                spatial(Spatial::Ca { k, start: pct(p, "caStart"), c: pt("caCenter"), green: p.b("caGreen") })
            })
        }
        "dist" => {
            let k = -0.25 * pct(p, "distAmount");
            // Corners (r = 1) read from r = 1 + k: past the frame when k > 0; zoom so they don't.
            let zoom = if p.b("distFill") && k > 0.0 { 1.0 / (1.0 + k) } else { 1.0 };
            (k != 0.0).then_some(()).and_then(|_| spatial(Spatial::Dist { k, zoom }))
        }
        "edge" => {
            let sigma = of_h("edgeBlur");
            (sigma > 0.05).then_some(()).and_then(|_| spatial(Spatial::Edge { sigma, start: pct(p, "edgeStart") }))
        }
        "hal" => {
            let c = p.color("halColor");
            spatial(Spatial::Halation {
                thr: lin_thr("halThreshold"),
                sigma: of_h("halSize").max(0.3),
                amount: pct(p, "halAmount"),
                color: [c[0], c[1], c[2]],
                edge: pct(p, "halSpread"),
                combine: p.e("halCombine"),
                spread: pct(p, "halColorSpread"),
                band: [
                    // Both are % of the height; a band thinner than a third of a pixel still counts.
                    if pct(p, "halInner") > 0.0 { of_h("halInner").max(0.3) } else { 0.0 },
                    if pct(p, "halBand") > 0.0 { of_h("halBand").max(0.3) } else { 0.0 },
                    2f32.powf((0.5 - pct(p, "halFalloff")) * 4.0),
                ],
            })
        }
        "expo" => {
            let s = p.f("expoStops") as f32;
            (s != 0.0).then_some(()).and_then(|_| point(Point::Expo { gain: s.exp2() }))
        }
        "roll" => point(Point::Roll {
            k: cm::decode(pct(p, "rollKnee")),
            w: (p.f("rollWhite") as f32).exp2(),
        }),
        "film" => point(Point::Film(Film::new(
            p.f("filmContrast") as f32,
            (p.f("filmWhite") as f32).exp2(),
            pct(p, "filmToe"),
        ))),
        "grain" => {
            let amount = pct(p, "grainAmount") * 0.6;
            let seed_frame = if p.b("grainAnimated") { (time * 1000.0).round() as i64 as u32 } else { 0 };
            let seed = noise::hash32(seed_frame ^ (p.f("grainSeed") as u32).wrapping_mul(0x85EB_CA6B));
            (amount > 0.0).then_some(()).and_then(|_| {
                spatial(Spatial::Grain {
                    amount,
                    sigma: px(p.f("grainSize")) * 0.5,
                    balance: pct(p, "grainBalance"),
                    color: pct(p, "grainColor"),
                    seed,
                })
            })
        }
        "lgg" => {
            let (wl, wm, wg) = (wheel(deg(p, "liftHue")), wheel(deg(p, "gammaHue")), wheel(deg(p, "gainHue")));
            let (al, am, ag) = (pct(p, "liftAmount"), pct(p, "gammaAmount"), pct(p, "gainAmount"));
            let (ll, lm, lg) = (pct(p, "liftLevel"), pct(p, "gammaLevel"), pct(p, "gainLevel"));
            let mut lift = [0.0f32; 3];
            let mut gain = [0.0f32; 3];
            let mut inv_gamma = [0.0f32; 3];
            for i in 0..3 {
                lift[i] = ll + 0.2 * al * wl[i];
                gain[i] = lg * (1.0 + 0.5 * ag * wg[i]);
                inv_gamma[i] = 1.0 / ((2.0 * lm).exp2() * (0.6 * am * wm[i]).exp2());
            }
            point(Point::Lgg { lift, gain, inv_gamma })
        }
        "curve" => {
            let pts = |pre: &str| {
                let mut y = [0.0f32; 5];
                for (i, v) in y.iter_mut().enumerate() {
                    *v = pct(p, &format!("{pre}{i}"));
                }
                Curve::new(y)
            };
            let rgb = [pts("curveR"), pts("curveG"), pts("curveB")];
            let master = pts("curveM");
            let neutral = master.is_identity() && rgb.iter().all(Curve::is_identity);
            (!neutral).then_some(()).and_then(|_| point(Point::Curves { rgb, master }))
        }
        "hs" => {
            let (sin, cos) = deg(p, "hsHue").to_radians().sin_cos();
            point(Point::Hs { sin, cos, sat: pct(p, "hsSat"), vib: pct(p, "hsVibrance") })
        }
        "rng" => point(Point::Range {
            hue: deg(p, "rngHue").rem_euclid(360.0),
            width: p.f("rngWidth") as f32,
            soft: p.f("rngSoftness") as f32,
            shift: deg(p, "rngShift"),
            sat: pct(p, "rngSat"),
            light: pct(p, "rngLight"),
        }),
        "cont" => point(Point::Contrast { k: pct(p, "contAmount"), pivot: pct(p, "contPivot") }),
        "to" => {
            // The border between the orange and the teal side: 90° from orange, moved up to
            // ±60° by Balance.
            point(Point::TealOrange {
                orange: cm::hue_angle_ycc(30.0).to_degrees(),
                push: pct(p, "toPush"),
                border: 90.0 + 60.0 * pct(p, "toBalance"),
            })
        }
        "tint" => {
            let rgb = |id: &str| {
                let c = p.color(id);
                [c[0], c[1], c[2]]
            };
            point(Point::Tint { lo: rgb("tintDarks"), hi: rgb("tintLights"), sat: pct(p, "tintSat"), scale: pct(p, "tintScale"), offset: pct(p, "tintOffset") })
        }
        "sharp" => spatial(Spatial::Sharpen { sigma: px(p.f("sharpRadius")).max(0.3), amount: pct(p, "sharpAmount") }),
        "lut" => {
            let lut = cube::load(p.text("lutFile")).map_err(Error::Message)?;
            point(Point::Lut { lut, linear: p.e("lutSpace") == 1, clamp: p.b("lutClamp") })
        }
        _ => None,
    })
}

/// The steps of the look: the plan's tools with their strengths, and the encode / decode steps
/// around the Grade stage.
fn steps(p: &Params, frame: &Frame, time: f64) -> Result<Vec<Step>, Error> {
    let linear_footage = p.e("footage") == 1;
    let plan = plan(p);
    let mut out = vec![];
    if !linear_footage && plan.iter().any(|t| t.0 != Stage::Grade) {
        out.push(Step::Point(Point::Decode, 1.0));
    }
    let mut encoded = !linear_footage && !plan.iter().any(|t| t.0 != Stage::Grade);
    for (stage, t, s) in plan {
        if stage == Stage::Grade && !encoded {
            out.push(Step::Point(Point::Encode, 1.0));
            encoded = true;
        }
        if let Some(st) = step(t, p, frame, time)? {
            out.push(match st {
                Step::Point(q, _) => Step::Point(q, s),
                Step::Spatial(q, _) => Step::Spatial(q, s),
            });
        }
    }
    // Back to the footage's encoding.
    match (linear_footage, encoded) {
        (true, true) => out.push(Step::Point(Point::Decode, 1.0)),
        (false, false) if !out.is_empty() => out.push(Step::Point(Point::Encode, 1.0)),
        _ => {}
    }
    Ok(out)
}

/// Run a batch of per-pixel steps over the picture, one pass.
fn run_points(batch: &[(Point, f32)], w: &mut Work, width: usize) {
    if batch.is_empty() {
        return;
    }
    par::rows(w, width, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let (x, y) = ((i % width) as f32 + 0.5, (y0 + i / width) as f32 + 0.5);
            let mut c = [o[0], o[1], o[2]];
            for (q, s) in batch {
                let v = q.run(c, x, y);
                if *s >= 1.0 {
                    c = v;
                } else {
                    for k in 0..3 {
                        c[k] += (v[k] - c[k]) * s;
                    }
                }
            }
            o[0] = c[0];
            o[1] = c[1];
            o[2] = c[2];
        }
    });
}

pub fn render(frame: &mut Frame, p: &Params, time: f64) -> Result<(), Error> {
    let (width, height) = (frame.width, frame.height);
    if width == 0 || height == 0 {
        return Ok(());
    }
    if width.saturating_mul(height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    let mix = (p.f("mix") / 100.0) as f32;
    if mix <= 0.0 {
        return Ok(());
    }
    let steps = steps(p, frame, time)?;
    if steps.is_empty() {
        return Ok(());
    }
    // Straight colour to work on (rows on every core).
    let mut w: Work = vec![[0.0; 4]; frame.pixels.len()];
    {
        let src = &*frame.pixels;
        par::rows(&mut w, width, |y0, band| {
            for (i, o) in band.iter_mut().enumerate() {
                if let Some(q) = src.get(y0 * width + i) {
                    let c = majestic_core::color::unpremultiply(*q);
                    *o = [c[0], c[1], c[2], q[3]];
                }
            }
        });
    }
    let mut encoded = p.e("footage") == 0;
    let mut batch: Vec<(Point, f32)> = vec![];
    for st in steps {
        match st {
            Step::Point(q, s) => {
                match q {
                    Point::Encode => encoded = true,
                    Point::Decode => encoded = false,
                    _ => {}
                }
                batch.push((q, s));
            }
            Step::Spatial(q, s) => {
                run_points(&batch, &mut w, width);
                batch.clear();
                run_spatial(&q, s, &mut w, width, height, encoded);
            }
        }
    }
    run_points(&batch, &mut w, width);
    // Premultiply, keep alpha, guard against anything non-finite, and Mix.
    let wr = &w;
    par::rows(frame.pixels, width, |y0, band| {
        for (i, o) in band.iter_mut().enumerate() {
            let Some(v) = wr.get(y0 * width + i) else { continue };
            let a = o[3];
            for k in 0..3 {
                let n = v[k] * a;
                let n = if n.is_finite() { n } else { o[k] };
                o[k] += (n - o[k]) * mix;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests;
