//! Parameter tables.
//!
//! Each effect declares its parameters once, as a `&[ParamDef]`. From that one table:
//!
//! * [`manifest_json`] writes the JSON manifest EffectCraft reads when it loads the plug-in
//!   (names, defaults, ranges: what Effect Controls shows, and what gets keyframed and saved
//!   in `.ecproj` files);
//! * [`Params`] reads the values EffectCraft passes to each render. EffectCraft flattens the
//!   values into `f64`s **in declaration order** (a slider, angle, checkbox or popup takes one,
//!   a point two, a colour four), so reading by id through the same table can't get the order
//!   wrong.
//!
//! Every parameter is animatable in EffectCraft: keyframes and expressions are evaluated by the
//! host, and the plug-in just receives this frame's values.

/// What kind of control a parameter is, with its default and range.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// A number with a valid range (`min`..`max`) and a usually narrower slider range.
    Slider {
        default: f64,
        min: f64,
        max: f64,
        slider_min: f64,
        slider_max: f64,
        decimals: u8,
    },
    /// Degrees.
    Angle {
        default: f64,
    },
    Checkbox {
        default: bool,
    },
    /// One of `options`; the value is the 0-based index.
    Popup {
        options: &'static [&'static str],
        default: u32,
    },
    /// A position. The default is a fraction of the layer size (`[0.5, 0.5]` = centre); values
    /// arrive in buffer pixels.
    Point {
        default: [f64; 2],
    },
    /// RGBA, 0–1.
    Color {
        default: [f64; 4],
    },
    /// Another layer of the composition (plug-in API 2: native helpers only, WebAssembly
    /// plug-ins can't declare it). The value is the layer's id, or −1 for none.
    Layer,
    /// A line of text (plug-in API 2, helpers only), such as a file path. It takes no slot in
    /// the flat values: EffectCraft passes the strings of all text parameters separately, in
    /// declaration order (`texts`).
    Text {
        default: &'static str,
    },
}

impl Kind {
    /// How many `f64`s the host passes for this kind.
    pub const fn width(&self) -> usize {
        match self {
            Kind::Point { .. } => 2,
            Kind::Color { .. } => 4,
            Kind::Text { .. } => 0,
            _ => 1,
        }
    }

    /// Whether the kind needs plug-in API 2 (a native helper).
    pub const fn needs_api2(&self) -> bool {
        matches!(self, Kind::Layer | Kind::Text { .. })
    }
}

/// One parameter: a stable id (saved in projects: never rename it once released), the name
/// Effect Controls shows, and its kind.
#[derive(Clone, Copy, Debug)]
pub struct ParamDef {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
}

/// A slider parameter.
// One argument per manifest field keeps the parameter tables readable as one line each.
#[allow(clippy::too_many_arguments)]
pub const fn slider(
    id: &'static str,
    name: &'static str,
    default: f64,
    min: f64,
    max: f64,
    slider_min: f64,
    slider_max: f64,
    decimals: u8,
) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Slider {
            default,
            min,
            max,
            slider_min,
            slider_max,
            decimals,
        },
    }
}
pub const fn angle(id: &'static str, name: &'static str, default: f64) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Angle { default },
    }
}
pub const fn checkbox(id: &'static str, name: &'static str, default: bool) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Checkbox { default },
    }
}
pub const fn popup(
    id: &'static str,
    name: &'static str,
    options: &'static [&'static str],
    default: u32,
) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Popup { options, default },
    }
}
pub const fn point(id: &'static str, name: &'static str, default: [f64; 2]) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Point { default },
    }
}
pub const fn text(id: &'static str, name: &'static str, default: &'static str) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Text { default },
    }
}

pub const fn layer(id: &'static str, name: &'static str) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Layer,
    }
}
pub const fn color(id: &'static str, name: &'static str, default: [f64; 4]) -> ParamDef {
    ParamDef {
        id,
        name,
        kind: Kind::Color { default },
    }
}

/// Several parameter tables as one, in order (`N` is their total length).
pub const fn join<const N: usize>(parts: &[&[ParamDef]]) -> [ParamDef; N] {
    let mut out = [checkbox("", "", false); N];
    let (mut n, mut i) = (0, 0);
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[n] = parts[i][j];
            n += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(n == N, "join: N is not the total length");
    out
}

/// The effect itself.
#[derive(Clone, Copy, Debug)]
pub struct EffectDef {
    /// Stable reverse-domain id. EffectCraft saves effects in projects by this id, so it must
    /// never change once people use the effect.
    pub id: &'static str,
    /// Display name (Effect menu, Effects & Presets, Effect Controls).
    pub name: &'static str,
    /// Effects & Presets category.
    pub category: &'static str,
    pub version: &'static str,
    pub author: &'static str,
    pub description: &'static str,
    pub params: &'static [ParamDef],
}

/// The pack's category in Effects & Presets and the Effect menu.
pub const CATEGORY: &str = "Majestic VFX";
/// Version of every Majestic VFX plug-in.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "Majestic VFX";

/// Total number of `f64`s the host passes for `params`.
pub fn flat_len(params: &[ParamDef]) -> usize {
    params.iter().map(|p| p.kind.width()).sum()
}

/// A JSON string literal.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON number (JSON has no NaN or infinity; those become 0).
fn json_num(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0".to_string()
    }
}

fn json_param(p: &ParamDef) -> String {
    let head = format!(
        "{{\"id\": {}, \"name\": {}",
        json_str(p.id),
        json_str(p.name)
    );
    let rest = match p.kind {
        Kind::Slider {
            default,
            min,
            max,
            slider_min,
            slider_max,
            decimals,
        } => format!(
            ", \"type\": \"slider\", \"default\": {}, \"min\": {}, \"max\": {}, \"sliderMin\": {}, \"sliderMax\": {}, \"decimals\": {decimals}",
            json_num(default),
            json_num(min),
            json_num(max),
            json_num(slider_min),
            json_num(slider_max)
        ),
        Kind::Angle { default } => {
            format!(", \"type\": \"angle\", \"default\": {}", json_num(default))
        }
        Kind::Checkbox { default } => format!(", \"type\": \"checkbox\", \"default\": {default}"),
        Kind::Popup { options, default } => {
            let opts: Vec<String> = options.iter().map(|o| json_str(o)).collect();
            format!(
                ", \"type\": \"popup\", \"options\": [{}], \"default\": {default}",
                opts.join(", ")
            )
        }
        Kind::Point { default } => format!(
            ", \"type\": \"point\", \"default\": [{}, {}]",
            json_num(default[0]),
            json_num(default[1])
        ),
        Kind::Color { default } => {
            let c: Vec<String> = default.iter().map(|v| json_num(*v)).collect();
            format!(", \"type\": \"color\", \"default\": [{}]", c.join(", "))
        }
        Kind::Layer => ", \"type\": \"layer\"".to_string(),
        Kind::Text { default } => format!(", \"type\": \"text\", \"default\": {}", json_str(default)),
    };
    format!("{head}{rest}}}")
}

/// The plug-in API a manifest needs: 2 when a parameter is a layer or text (helpers only),
/// else 1.
pub fn api(fx: &EffectDef) -> u32 {
    if fx.params.iter().any(|p| p.kind.needs_api2()) {
        2
    } else {
        1
    }
}

/// The JSON manifest of `fx` (EffectCraft plug-in API 1, or 2 with a layer parameter).
pub fn manifest_json(fx: &EffectDef) -> String {
    let params: Vec<String> = fx
        .params
        .iter()
        .map(|p| format!("    {}", json_param(p)))
        .collect();
    format!(
        "{{\n  \"api\": {},\n  \"id\": {},\n  \"name\": {},\n  \"category\": {},\n  \"version\": {},\n  \"author\": {},\n  \"description\": {},\n  \"params\": [\n{}\n  ]\n}}",
        api(fx),
        json_str(fx.id),
        json_str(fx.name),
        json_str(fx.category),
        json_str(fx.version),
        json_str(fx.author),
        json_str(fx.description),
        params.join(",\n")
    )
}

/// The rules EffectCraft 0.24 checks when it loads a manifest (its `PluginManifest::validate`),
/// repeated here so `cargo test` catches a bad table before EffectCraft refuses the plug-in.
pub fn validate(fx: &EffectDef) -> Result<(), String> {
    let ok_id = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !ok_id(fx.id) || fx.id.starts_with("ec.") {
        return Err(format!("bad effect id `{}`", fx.id));
    }
    if fx.name.trim().is_empty() || fx.category.trim().is_empty() {
        return Err("an effect needs a name and a category".into());
    }
    // EffectCraft: 256 parameters for plug-in API 1, 1024 for API 2.
    let most = if api(fx) >= 2 { 1024 } else { 256 };
    if fx.params.len() > most {
        return Err(format!("at most {most} parameters"));
    }
    let mut seen: Vec<&str> = vec![];
    for p in fx.params {
        if p.id.is_empty()
            || !p.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || seen.contains(&p.id)
        {
            return Err(format!("bad or duplicate parameter id `{}`", p.id));
        }
        seen.push(p.id);
        if p.name.trim().is_empty() {
            return Err(format!("parameter `{}` has no name", p.id));
        }
        match p.kind {
            Kind::Slider {
                default,
                min,
                max,
                slider_min,
                slider_max,
                ..
            } => {
                let all = [default, min, max, slider_min, slider_max];
                if all.iter().any(|v| !v.is_finite())
                    || min > max
                    || slider_min > slider_max
                    || default < min
                    || default > max
                {
                    return Err(format!(
                        "slider `{}` needs min ≤ default ≤ max and sliderMin ≤ sliderMax",
                        p.id
                    ));
                }
                if slider_min < min || slider_max > max {
                    return Err(format!(
                        "slider `{}`: slider range outside the valid range",
                        p.id
                    ));
                }
            }
            Kind::Popup { options, default }
                if options.is_empty()
                    || default as usize >= options.len()
                    || options.iter().any(|o| o.trim().is_empty()) =>
            {
                return Err(format!(
                    "popup `{}` needs options and a default in range",
                    p.id
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// This frame's parameter values, read by id.
pub struct Params<'a> {
    defs: &'a [ParamDef],
    flat: &'a [f64],
    /// The strings of the text parameters, in declaration order.
    texts: &'a [String],
}

impl<'a> Params<'a> {
    pub fn new(defs: &'a [ParamDef], flat: &'a [f64]) -> Params<'a> {
        Params {
            defs,
            flat,
            texts: &[],
        }
    }

    /// With the text parameters' strings (helpers get them from EffectCraft as `texts`).
    pub fn with_texts(defs: &'a [ParamDef], flat: &'a [f64], texts: &'a [String]) -> Params<'a> {
        Params { defs, flat, texts }
    }

    /// A text parameter's string (its default when the host passed none).
    pub fn text(&self, id: &str) -> &str {
        let mut k = 0;
        for d in self.defs {
            if let Kind::Text { default } = d.kind {
                if d.id == id {
                    return self.texts.get(k).map_or(default, String::as_str);
                }
                k += 1;
            }
        }
        ""
    }

    /// The values with the first one of `id` replaced (see [`Params::with_flat`]).
    pub fn flat_with(&self, id: &str, value: f64) -> Vec<f64> {
        let mut v = self.flat.to_vec();
        if let Some(o) = self.find(id).and_then(|(_, at)| v.get_mut(at)) {
            *o = value;
        }
        v
    }

    /// The values with point `id` moved to `to` (buffer pixels).
    pub fn flat_with_point(&self, id: &str, to: [f64; 2]) -> Vec<f64> {
        let mut v = self.flat.to_vec();
        if let Some(o) = self.find(id).and_then(|(_, at)| v.get_mut(at..at + 2)) {
            o.copy_from_slice(&to);
        }
        v
    }

    /// The same parameters with other values.
    pub fn with_flat<'b>(&'b self, flat: &'b [f64]) -> Params<'b> {
        Params { defs: self.defs, flat, texts: self.texts }
    }

    /// The definition of `id` and the index of its first value.
    fn find(&self, id: &str) -> Option<(&ParamDef, usize)> {
        let mut at = 0;
        for d in self.defs {
            if d.id == id {
                return Some((d, at));
            }
            at += d.kind.width();
        }
        None
    }

    /// Value `i` of parameter `id`, when the host passed it and it is finite.
    fn raw(&self, id: &str, i: usize) -> Option<f64> {
        let (_, at) = self.find(id)?;
        self.flat.get(at + i).copied().filter(|v| v.is_finite())
    }

    /// A slider, clamped to its valid range, or an angle.
    pub fn f(&self, id: &str) -> f64 {
        let Some((d, _)) = self.find(id) else {
            return 0.0;
        };
        match d.kind {
            Kind::Slider {
                default, min, max, ..
            } => self.raw(id, 0).unwrap_or(default).clamp(min, max),
            Kind::Angle { default } => self.raw(id, 0).unwrap_or(default).clamp(-1e7, 1e7),
            _ => self.raw(id, 0).unwrap_or(0.0),
        }
    }

    pub fn b(&self, id: &str) -> bool {
        match self.find(id) {
            Some((
                ParamDef {
                    kind: Kind::Checkbox { default },
                    ..
                },
                _,
            )) => self.raw(id, 0).map_or(*default, |v| v != 0.0),
            _ => false,
        }
    }

    /// A popup's 0-based index, always one of its options.
    pub fn e(&self, id: &str) -> usize {
        match self.find(id) {
            Some((
                ParamDef {
                    kind: Kind::Popup { options, default },
                    ..
                },
                _,
            )) => {
                let v = self
                    .raw(id, 0)
                    .map_or(*default as usize, |v| v.round().max(0.0) as usize);
                if v < options.len() {
                    v
                } else {
                    *default as usize
                }
            }
            _ => 0,
        }
    }

    /// A point in buffer pixels. `size` (buffer width, height) turns the default fraction into
    /// pixels when the host didn't pass a value.
    pub fn point(&self, id: &str, size: [f64; 2]) -> [f64; 2] {
        let fallback = match self.find(id) {
            Some((
                ParamDef {
                    kind: Kind::Point { default },
                    ..
                },
                _,
            )) => [default[0] * size[0], default[1] * size[1]],
            _ => [size[0] * 0.5, size[1] * 0.5],
        };
        match (self.raw(id, 0), self.raw(id, 1)) {
            // Further out than any layer reaches; past that, sums of `f32`s lose the pixel.
            (Some(x), Some(y)) => [x.clamp(-1e6, 1e6), y.clamp(-1e6, 1e6)],
            _ => fallback,
        }
    }

    /// The layer chosen in layer parameter `id`, `None` when none is (its value is −1).
    pub fn layer(&self, id: &str) -> Option<u64> {
        match self.find(id) {
            Some((
                ParamDef {
                    kind: Kind::Layer, ..
                },
                _,
            )) => self
                .raw(id, 0)
                .filter(|v| *v >= 0.0 && *v < 9.0e15)
                .map(|v| v as u64),
            _ => None,
        }
    }

    /// A colour as RGBA `f32` (each value within ±10⁶).
    pub fn color(&self, id: &str) -> [f32; 4] {
        let default = match self.find(id) {
            Some((
                ParamDef {
                    kind: Kind::Color { default },
                    ..
                },
                _,
            )) => *default,
            _ => [1.0; 4],
        };
        let mut out = [0.0f32; 4];
        for (i, o) in out.iter_mut().enumerate() {
            // Clamped so a huge value can't become an infinite f32.
            *o = self.raw(id, i).unwrap_or(default[i]).clamp(-1e6, 1e6) as f32;
        }
        out
    }
}

/// The flattened default values of `params`, as EffectCraft would pass them on a layer of
/// `size` buffer pixels (tests use this).
pub fn defaults(params: &[ParamDef], size: [f64; 2]) -> Vec<f64> {
    let mut v = vec![];
    for p in params {
        match p.kind {
            Kind::Slider { default, .. } | Kind::Angle { default } => v.push(default),
            Kind::Checkbox { default } => v.push(if default { 1.0 } else { 0.0 }),
            Kind::Popup { default, .. } => v.push(default as f64),
            Kind::Point { default } => v.extend([default[0] * size[0], default[1] * size[1]]),
            Kind::Color { default } => v.extend(default),
            Kind::Layer => v.push(-1.0),
            Kind::Text { .. } => {}
        }
    }
    v
}

/// [`defaults`] with some values replaced: `(id, values)` pairs.
pub fn with(params: &[ParamDef], size: [f64; 2], set: &[(&str, &[f64])]) -> Vec<f64> {
    let mut v = defaults(params, size);
    for (id, vals) in set {
        let mut at = 0;
        for p in params {
            if p.id == *id {
                for (i, x) in vals.iter().enumerate().take(p.kind.width()) {
                    if let Some(slot) = v.get_mut(at + i) {
                        *slot = *x;
                    }
                }
            }
            at += p.kind.width();
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFS: &[ParamDef] = &[
        slider("radius", "Radius", 10.0, 0.0, 100.0, 0.0, 50.0, 1),
        point("center", "Center", [0.5, 0.25]),
        popup("mode", "Mode", &["A", "B \"quoted\""], 1),
        color("tint", "Tint", [1.0, 0.5, 0.25, 1.0]),
        checkbox("on", "On", true),
    ];
    const FX: EffectDef = EffectDef {
        id: "org.test.fx",
        name: "M_Test",
        category: CATEGORY,
        version: VERSION,
        author: AUTHOR,
        description: "Line\nbreak",
        params: DEFS,
    };

    #[test]
    fn far_out_points_scales_and_times_are_brought_into_range() {
        let mut flat = with(DEFS, [100.0, 80.0], &[]);
        flat[1] = 1e300;
        flat[2] = -1e300;
        assert_eq!(Params::new(DEFS, &flat).point("center", [100.0, 80.0]), [1e6, -1e6]);
        assert_eq!(crate::sane(f64::INFINITY, f64::NAN), (1.0, 0.0));
        assert_eq!(crate::sane(1e9, -1e300), (100.0, -1e7));
        assert_eq!(crate::sane(0.5, 3.0), (0.5, 3.0));
    }

    #[test]
    fn text_parameters_take_no_flat_slot_and_need_api_2() {
        const T: &[ParamDef] = &[
            slider("a", "A", 1.0, 0.0, 2.0, 0.0, 2.0, 1),
            text("path", "Path", "none.cube"),
            checkbox("b", "B", false),
            text("note", "Note", ""),
        ];
        const TFX: EffectDef = EffectDef { params: T, ..FX };
        validate(&TFX).unwrap();
        assert_eq!(flat_len(T), 2, "only the slider and the checkbox");
        let v: serde_json::Value = serde_json::from_str(&manifest_json(&TFX)).unwrap();
        assert_eq!(v["api"], 2);
        assert_eq!(v["params"][1]["type"], "text");
        assert_eq!(v["params"][1]["default"], "none.cube");
        let flat = [1.5, 1.0];
        let texts = vec![r"C:\luts\film.cube".to_string(), "hi".to_string()];
        let p = Params::with_texts(T, &flat, &texts);
        assert_eq!(p.text("path"), r"C:\luts\film.cube");
        assert_eq!(p.text("note"), "hi");
        assert!(p.b("b") && (p.f("a") - 1.5).abs() < 1e-12, "the flat values still line up");
        // Without texts from the host: the defaults.
        assert_eq!(Params::new(T, &flat).text("path"), "none.cube");
    }

    #[test]
    fn manifest_is_valid_json_in_declaration_order() {
        let text = manifest_json(&FX);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["api"], 1);
        assert_eq!(v["category"], "Majestic VFX");
        let ids: Vec<&str> = v["params"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["radius", "center", "mode", "tint", "on"]);
        assert_eq!(v["params"][2]["options"][1], "B \"quoted\"");
        assert_eq!(v["params"][0]["sliderMax"], 50.0);
        validate(&FX).unwrap();
    }

    #[test]
    fn values_are_read_by_id_with_safe_fallbacks() {
        let flat = with(
            DEFS,
            [200.0, 100.0],
            &[("radius", &[500.0]), ("mode", &[7.0])],
        );
        assert_eq!(flat_len(DEFS), flat.len());
        let p = Params::new(DEFS, &flat);
        assert_eq!(p.f("radius"), 100.0, "clamped to the valid range");
        assert_eq!(p.point("center", [200.0, 100.0]), [100.0, 25.0]);
        assert_eq!(
            p.e("mode"),
            1,
            "an out-of-range popup index falls back to the default"
        );
        assert_eq!(p.color("tint"), [1.0, 0.5, 0.25, 1.0]);
        assert!(p.b("on"));
        // A short parameter list (a malformed call) falls back to the defaults.
        let p = Params::new(DEFS, &[f64::NAN]);
        assert_eq!(p.f("radius"), 10.0);
        assert_eq!(p.point("center", [8.0, 8.0]), [4.0, 2.0]);
        assert_eq!(p.f("missing"), 0.0);
    }

    #[test]
    fn validation_rejects_what_effectcraft_rejects() {
        const BAD_SLIDER: &[ParamDef] = &[slider("r", "R", 200.0, 0.0, 100.0, 0.0, 100.0, 1)];
        assert!(
            validate(&EffectDef {
                params: BAD_SLIDER,
                ..FX
            })
            .is_err()
        );
        const BAD_POPUP: &[ParamDef] = &[popup("m", "M", &["A"], 3)];
        assert!(
            validate(&EffectDef {
                params: BAD_POPUP,
                ..FX
            })
            .is_err()
        );
        assert!(
            validate(&EffectDef {
                id: "ec.reserved",
                ..FX
            })
            .is_err()
        );
        const DUP: &[ParamDef] = &[checkbox("a", "A", false), checkbox("a", "B", false)];
        assert!(validate(&EffectDef { params: DUP, ..FX }).is_err());
    }
}
