//! # effectcraft-helper-majestic
//!
//! The Majestic VFX effects as a **native EffectCraft effect helper**: the same Rust code as the
//! `.wasm` plug-ins, compiled to machine code and run outside EffectCraft's WebAssembly
//! interpreter.
//!
//! * **Speed.** The plug-ins run in a sandboxed interpreter (wasmi, about a billion WebAssembly
//!   instructions a second, one core). Here the same code runs as optimised machine code, and
//!   wide blurs and other row-parallel work use every core (see [`majestic_core::par`]).
//! * **Same effects, same ids.** Each effect is described with the manifest of its plug-in, so
//!   a project saved with one opens with the other, and both give the same picture.
//! * **Light past the layer's edge.** Plug-ins can't grow a layer's buffer; helpers can ask for
//!   transparent padding before each render. The effects that draw
//!   past the picture (glows, rays, blurs, shadows) ask for as much as they reach, so nothing is
//!   cut off at the edge of a logo or a small solid (see `padding.rs`).
//! * **Other frames.** M_FlowMotionBlur, M_FlowRetime and M_GlitchJitter are helper only (no
//!   `.wasm`): they read frames at any time (the glitch's Time operator jumps several frames),
//!   and the Flow effects, through a layer parameter, another layer's frames, which is how they
//!   work on adjustment layers (EffectCraft gives an adjustment layer no frames at other
//!   times). M_Looks is helper only too: it reads `.cube` files.
//!
//! ## Protocol
//!
//! EffectCraft starts the helper with `--effectcraft-helper` and talks JSON lines over
//! stdin/stdout (replies prefixed with `@ec-helper `); pixels go through a shared "frame
//! exchange" file instead of the pipe. See `docs/external-helpers.md` in EffectCraft. This
//! helper answers `hello`, `describe`, `padding`, `render`, `destroy`, `ping` and `shutdown`.
//! During a render it may ask `input_at` (the layer at another time), `layer_input` (the layer
//! chosen in a layer parameter, at any time) and `params_at` (the parameters at another time). While it waits for an answer EffectCraft may send another
//! `render` or `padding` (when producing the answer needs this helper too); those are served
//! completely, nested up to 16 deep, before waiting on.
//!
//! The frames `input_at` returns are in their own extent; they are resampled onto the render's
//! grid exactly as EffectCraft does for ABI 2 plug-ins (bilinear, transparent outside).
//!
//! Installed as `effectcraft-helper-majestic-time(.exe)` (the same program under another name)
//! it serves only the time effects, M_FlowMotionBlur and M_FlowRetime: that is how the Standard
//! install, whose other effects are WebAssembly plug-ins, gets the two effects a plug-in can't
//! do, without offering any effect twice.
//!
//! Other commands: `--bench [W H]` times every effect at its defaults on a test picture,
//! `--stress` and `--audit` look for crashes and for mistakes that never crash (see their
//! modules), `--worst` lists the slowest settings, `--list` prints the effects, `--version` the
//! version.

mod alloc;
mod audit;
mod padding;

use std::fs::{File, OpenOptions};
use std::io::{BufRead, Lines, Read, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use majestic_core::params::{EffectDef, Params, VERSION, flat_len, manifest_json, with};
use majestic_core::time::TimeHost;
use majestic_core::{Error, Frame, Px};
use serde_json::{Value, json};

type RenderFn = fn(&mut Frame, &Params, f64) -> Result<(), Error>;
type TimeFn = fn(&mut Frame, &Params, f64, &mut dyn TimeHost) -> Result<(), Error>;

/// What an effect needs to render.
#[global_allocator]
static ALLOC: alloc::Reuse = alloc::Reuse;

#[derive(Clone, Copy)]
enum Kind {
    /// The current frame only.
    Still(RenderFn),
    /// Frames and parameters at any time.
    Time(TimeFn),
}

struct Effect {
    def: &'static EffectDef,
    kind: Kind,
    padding: Option<padding::PadFn>,
    /// No WebAssembly plug-in exists for it (it needs frames at other times, or files): the
    /// Standard install's second copy of this program serves it.
    helper_only: bool,
}

/// The most padding asked for (EffectCraft's own limit is 4096).
const MAX_PADDING: f64 = 2048.0;
/// How deep EffectCraft may nest renders inside a callback (its own limit).
const MAX_DEPTH: usize = 16;
/// The largest image read from the exchange file.
const MAX_IMAGE: usize = 1 << 28;

fn effects() -> Vec<Effect> {
    macro_rules! fx {
        ($c:ident) => {
            Effect {
                def: &$c::DEF,
                kind: Kind::Still($c::render),
                padding: None,
                helper_only: false,
            }
        };
        ($c:ident, $pad:expr) => {
            Effect {
                def: &$c::DEF,
                kind: Kind::Still($c::render),
                padding: Some($pad),
                helper_only: false,
            }
        };
    }
    vec![
        fx!(majestic_bloom_glow, padding::bloom),
        fx!(majestic_light_rays, padding::light_rays),
        fx!(majestic_neon_edges, padding::neon),
        fx!(majestic_camera_flare),
        fx!(majestic_speed_blur, padding::speed),
        fx!(majestic_noise_warp),
        fx!(majestic_chroma_split),
        fx!(majestic_emulsion_grain),
        fx!(majestic_lens_vignette),
        fx!(majestic_color_ramp),
        fx!(majestic_pattern_maker),
        fx!(majestic_shape_reveal),
        fx!(majestic_noise_reveal),
        fx!(majestic_tile_scatter),
        fx!(majestic_blowout_fade),
        fx!(majestic_color_tweak),
        fx!(majestic_tone_map),
        fx!(majestic_lens_warp),
        fx!(majestic_kaleido),
        fx!(majestic_half_tone),
        fx!(majestic_mosaic),
        fx!(majestic_edge_style),
        fx!(majestic_shake, padding::shake),
        fx!(majestic_blur, padding::blur),
        fx!(majestic_sharpen),
        fx!(majestic_glint, padding::glint),
        fx!(majestic_glow_fx, padding::glow),
        fx!(majestic_film_damage),
        fx!(majestic_video_damage),
        fx!(majestic_pixel_sort),
        fx!(majestic_dissolve),
        fx!(majestic_wipe_shapes),
        fx!(majestic_swish_pan),
        fx!(majestic_lightning),
        fx!(majestic_sparkles),
        fx!(majestic_grid),
        fx!(majestic_light_leak),
        fx!(majestic_drop_shadow, padding::drop_shadow),
        fx!(majestic_paint_style),
        fx!(majestic_textures),
        fx!(majestic_clouds_fx),
        fx!(majestic_aurora),
        fx!(majestic_scramble),
        fx!(majestic_vintage_color),
        fx!(majestic_light_dissolve),
        fx!(majestic_motion_transition),
        fx!(majestic_defocus, padding::defocus),
        fx!(majestic_edge_blur),
        fx!(majestic_warp_tools),
        fx!(majestic_zebra),
        fx!(majestic_lighting),
        fx!(majestic_bokeh_lights),
        fx!(majestic_caustics),
        fx!(majestic_dust),
        fx!(majestic_muzzle_flash),
        fx!(majestic_shape),
        fx!(majestic_grunge),
        fx!(majestic_matte_ops, padding::matte),
        fx!(majestic_luna),
        fx!(majestic_prism_lens),
        fx!(majestic_point_gradient),
        fx!(majestic_laser_beam),
        fx!(majestic_night_sky),
        fx!(majestic_color_space),
        Effect {
            def: &majestic_flow_motion_blur::DEF,
            kind: Kind::Time(majestic_flow_motion_blur::render),
            padding: None,
            helper_only: true,
        },
        // Helper only since 1.10.0: its Time operator jumps several frames.
        Effect {
            def: &majestic_glitch_jitter::DEF,
            kind: Kind::Time(majestic_glitch_jitter::render),
            padding: None,
            helper_only: true,
        },
        Effect {
            def: &majestic_flow_retime::DEF,
            kind: Kind::Time(majestic_flow_retime::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: it reads the layer at other times.
        Effect {
            def: &majestic_time_tools::DEF,
            kind: Kind::Time(majestic_time_tools::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: it reads the layer at other times.
        Effect {
            def: &majestic_deflicker::DEF,
            kind: Kind::Time(majestic_deflicker::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: it reads the layer at other times.
        Effect {
            def: &majestic_feedback::DEF,
            kind: Kind::Time(majestic_feedback::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: it reads the layer at other times.
        Effect {
            def: &majestic_edit_tools::DEF,
            kind: Kind::Time(majestic_edit_tools::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: they read another layer, or the parameters or the layer at other times.
        Effect {
            def: &majestic_layer_mix::DEF,
            kind: Kind::Time(majestic_layer_mix::render),
            padding: None,
            helper_only: true,
        },
        Effect {
            def: &majestic_mo_curves::DEF,
            kind: Kind::Time(majestic_mo_curves::render),
            padding: None,
            helper_only: true,
        },
        Effect {
            def: &majestic_clean_plate::DEF,
            kind: Kind::Time(majestic_clean_plate::render),
            padding: None,
            helper_only: true,
        },
        Effect {
            def: &majestic_tracked_whip::DEF,
            kind: Kind::Time(majestic_tracked_whip::render),
            padding: None,
            helper_only: true,
        },
        Effect {
            def: &majestic_depth_fx::DEF,
            kind: Kind::Time(majestic_depth_fx::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: it reads .cube files.
        Effect {
            def: &majestic_lut_stack::DEF,
            kind: Kind::Still(majestic_lut_stack::render),
            padding: None,
            helper_only: true,
        },
        // Helper only: its LUT tool reads a .cube file, which a WebAssembly plug-in can't.
        Effect {
            def: &majestic_looks::DEF,
            kind: Kind::Still(majestic_looks::render),
            padding: None,
            helper_only: true,
        },
    ]
}

/// The name under which this same program serves the helper-only effects alone. The Standard
/// install puts the other effects in WebAssembly plug-ins and adds this copy of the helper for
/// M_FlowMotionBlur, M_FlowRetime and M_Looks (so no effect is offered twice). The name is
/// from when only the time effects needed it; it stays so updates replace the same file.
const TIME_ONLY: &str = "effectcraft-helper-majestic-time";

/// The effects this copy of the program serves: all of them, or only the time effects when it
/// is installed as [`TIME_ONLY`].
fn served() -> Vec<Effect> {
    let exe = std::env::current_exe().ok();
    served_as(exe.as_ref().and_then(|p| p.file_stem()?.to_str()))
}

/// [`served`] for a program named `stem` (its file name without `.exe`).
fn served_as(stem: Option<&str>) -> Vec<Effect> {
    let time_only = stem.is_some_and(|s| s.eq_ignore_ascii_case(TIME_ONLY));
    let all = effects();
    if time_only {
        all.into_iter()
            .filter(|e| e.helper_only)
            .collect()
    } else {
        all
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--effectcraft-helper") => {
            let fx = served();
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            match Session::new(stdin.lock(), stdout.lock(), &fx).run() {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("majestic helper: {e}");
                    1
                }
            }
        }
        Some("--bench") => {
            let w = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(1920);
            let h = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1080);
            bench(&served(), w, h);
            0
        }
        Some("--check") => {
            let only = args.get(1).map(String::as_str);
            check(&served(), only, args.get(2).map(String::as_str));
            0
        }
        Some("--stress") => {
            let cases = args.get(1).and_then(|v| v.parse().ok());
            let names = args.get(if cases.is_some() { 2 } else { 1 }..).unwrap_or_default();
            i32::from(stress::stress(&served(), cases.unwrap_or(400), names) > 0)
        }
        Some("--audit") => {
            let tries = args.get(1).and_then(|v| v.parse().ok());
            let names = args.get(if tries.is_some() { 2 } else { 1 }..).unwrap_or_default();
            audit::audit(&served(), tries.unwrap_or(60), names);
            0
        }
        Some("--worst") => {
            let ms = args.get(1).and_then(|v| v.parse().ok());
            let names = args.get(if ms.is_some() { 2 } else { 1 }..).unwrap_or_default();
            stress::worst(&served(), ms.unwrap_or(60.0), names);
            0
        }
        Some("--list") => {
            for e in served() {
                let needs = match e.kind {
                    Kind::Still(_) if e.helper_only => "  (helper only)",
                    Kind::Still(_) => "",
                    Kind::Time(_) => "  (frames at any time; helper only)",
                };
                println!("{:<18} {}{needs}", e.def.name, e.def.id);
            }
            0
        }
        Some("--version") => {
            println!("effectcraft-helper-majestic {VERSION}");
            0
        }
        _ => {
            eprintln!(
                "effectcraft-helper-majestic {VERSION}: the Majestic VFX effects as an EffectCraft effect helper.\n\
                 EffectCraft starts it itself (Effect > Scan for Effect Helpers).\n\
                 Other uses: --bench [W H] | --check [M_Name] | --stress [cases] [M_Name ...] | --worst [ms] [M_Name ...] | --audit [tries] [M_Name ...] | --list | --version"
            );
            2
        }
    };
    std::process::exit(code);
}

/// Send one reply line.
fn reply(out: &mut impl Write, v: &Value) -> Result<(), String> {
    writeln!(out, "@ec-helper {v}")
        .and_then(|_| out.flush())
        .map_err(|e| format!("stdout: {e}"))
}

fn error(message: impl Into<String>) -> Value {
    json!({"op": "error", "message": message.into()})
}

/// What to do after a request.
enum Step {
    Reply(Value),
    Quiet,
    Shutdown,
}

/// Where an image is in the exchange file, and where it sits in its layer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ImageRef {
    offset: u64,
    width: usize,
    height: usize,
    /// Buffer position of layer pixel (0, 0).
    origin: [f64; 2],
    /// Buffer pixels per layer pixel.
    scale: f64,
}

impl ImageRef {
    fn parse(v: &Value) -> Option<ImageRef> {
        let width = usize::try_from(v["width"].as_u64()?).ok()?;
        let height = usize::try_from(v["height"].as_u64()?).ok()?;
        width.checked_mul(height).filter(|n| *n <= MAX_IMAGE)?;
        let origin = match v["origin"].as_array() {
            Some(a) => [
                a.first().and_then(Value::as_f64).unwrap_or(0.0),
                a.get(1).and_then(Value::as_f64).unwrap_or(0.0),
            ],
            None => [0.0, 0.0],
        };
        let scale = v["scale"]
            .as_f64()
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        Some(ImageRef {
            offset: v["offset"].as_u64()?,
            width,
            height,
            origin: if origin.iter().all(|o| o.is_finite()) {
                origin
            } else {
                [0.0, 0.0]
            },
            scale,
        })
    }

    fn len(&self) -> usize {
        self.width * self.height
    }
}

/// The bytes of `pixels`, as the exchange file holds them: four native-endian `f32`s per
/// pixel, which is exactly how a `[f32; 4]` lies in memory (no padding).
fn as_bytes(pixels: &[Px]) -> &[u8] {
    // SAFETY: `[f32; 4]` is 16 bytes with no padding, every byte of it is initialised, and u8
    // has no alignment requirement; the length is the slice's size in bytes.
    unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), std::mem::size_of_val(pixels)) }
}

fn as_bytes_mut(pixels: &mut [Px]) -> &mut [u8] {
    // SAFETY: as in `as_bytes`; also any bit pattern is a valid f32, so whatever is read into
    // these bytes leaves valid pixels.
    unsafe {
        std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), std::mem::size_of_val(pixels))
    }
}

/// An image of the exchange file, copied straight into pixel memory: through a memory map of
/// its part of the file, in bands of rows on every core (at 4K an image is 133 MB; a read call
/// and then a conversion pass took a large share of each frame). Plain file reads if the part
/// can't be mapped.
fn read_image(mut file: &File, r: &ImageRef) -> Result<Vec<Px>, String> {
    if r.len() == 0 {
        return Ok(vec![]);
    }
    // SAFETY: EffectCraft doesn't touch an image while it waits for the helper's answer (the
    // protocol is one request at a time), so the mapped bytes don't change under the copy; the
    // map is dropped before this returns.
    let map = unsafe {
        memmap2::MmapOptions::new()
            .offset(r.offset)
            .len(r.len() * 16)
            .map(file)
    };
    match map {
        Ok(map) => {
            // SAFETY: any bit pattern is a valid `[f32; 4]`; `align_to` only yields aligned ones.
            let (before, src, _) = unsafe { map.align_to::<Px>() };
            if before.is_empty() && src.len() == r.len() {
                return Ok(majestic_core::par::to_vec(src));
            }
            Err("a misplaced image".into())
        }
        Err(_) => {
            let mut pixels = vec![[0.0f32; 4]; r.len()];
            file.seek(SeekFrom::Start(r.offset))
                .and_then(|_| file.read_exact(as_bytes_mut(&mut pixels)))
                .map_err(|e| format!("reading an image: {e}"))?;
            Ok(pixels)
        }
    }
}

/// Runs `f` on the image's own memory in the exchange file, so the frame is neither copied in nor
/// out; `None` when that part can't be mapped (the caller then copies).
fn in_place<T>(file: &File, r: &ImageRef, f: impl FnOnce(&mut [Px]) -> T) -> Option<T> {
    if r.len() == 0 {
        return None;
    }
    // SAFETY: as in `read_image`: EffectCraft waits for the answer and touches nothing meanwhile.
    let mut map = unsafe { memmap2::MmapOptions::new().offset(r.offset).len(r.len() * 16).map_mut(file) }.ok()?;
    // SAFETY: any bit pattern is a valid `[f32; 4]`; `align_to_mut` only yields aligned ones.
    let (before, pixels, after) = unsafe { map.align_to_mut::<Px>() };
    (before.is_empty() && after.is_empty()).then(|| f(pixels))
}

/// The result into its place in the exchange file, through a memory map as in [`read_image`].
fn write_image(mut file: &File, r: &ImageRef, pixels: &[Px]) -> Result<(), String> {
    if pixels.is_empty() {
        return Ok(());
    }
    // SAFETY: as in `read_image`: nothing else writes this part of the file meanwhile.
    let map = unsafe {
        memmap2::MmapOptions::new()
            .offset(r.offset)
            .len(std::mem::size_of_val(pixels))
            .map_mut(file)
    };
    match map {
        Ok(mut map) => {
            let dst: &mut [u8] = &mut map;
            majestic_core::par::copy(dst, as_bytes(pixels));
            Ok(())
        }
        Err(_) => file
            .seek(SeekFrom::Start(r.offset))
            .and_then(|_| file.write_all(as_bytes(pixels)))
            .map_err(|e| format!("writing the frame: {e}")),
    }
}

/// Bilinear sample at buffer point `(x, y)` (pixel centres at `i + 0.5`), transparent outside:
/// EffectCraft's `Image::sample_bilinear`.
fn sample_bilinear(px: &[Px], w: usize, h: usize, x: f64, y: f64) -> Px {
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = ((fx - x0) as f32, (fy - y0) as f32);
    let get = |xx: f64, yy: f64| -> Px {
        if xx < 0.0 || yy < 0.0 || xx >= w as f64 || yy >= h as f64 {
            return [0.0; 4];
        }
        px.get(yy as usize * w + xx as usize)
            .copied()
            .unwrap_or([0.0; 4])
    };
    let (a, b, c, d) = (
        get(x0, y0),
        get(x0 + 1.0, y0),
        get(x0, y0 + 1.0),
        get(x0 + 1.0, y0 + 1.0),
    );
    let mut o = [0.0; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bot = c[i] + (d[i] - c[i]) * tx;
        o[i] = top + (bot - top) * ty;
    }
    o
}

/// An image (`src`, placed by `r`) resampled onto the grid of `grid`: EffectCraft's
/// `PluginImage::on_grid`, so the helper's neighbours match the plug-in's.
fn on_grid(src: Vec<Px>, r: &ImageRef, grid: &ImageRef) -> Vec<Px> {
    if r.width == grid.width
        && r.height == grid.height
        && r.origin == grid.origin
        && r.scale == grid.scale
    {
        // Already on the grid (the usual case): the image itself, not a copy.
        return src;
    }
    let k = r.scale / grid.scale.max(1e-9);
    let mut out = vec![[0.0f32; 4]; grid.len()];
    // Rows in parallel; each output pixel is one bilinear read, as before.
    majestic_core::par::rows(&mut out, grid.width, |y0, band| {
        for (i, row) in band.chunks_exact_mut(grid.width).enumerate() {
            let ly = ((y0 + i) as f64 + 0.5 - grid.origin[1]) * k + r.origin[1];
            for (x, o) in row.iter_mut().enumerate() {
                let lx = (x as f64 + 0.5 - grid.origin[0]) * k + r.origin[0];
                *o = sample_bilinear(&src, r.width, r.height, lx, ly);
            }
        }
    });
    out
}

/// One conversation with EffectCraft: the request lines, the reply stream and the exchange
/// file.
struct Session<'a, R: BufRead, W: Write> {
    input: Lines<R>,
    out: W,
    frames: Option<File>,
    effects: &'a [Effect],
}

impl<'a, R: BufRead, W: Write> Session<'a, R, W> {
    fn new(input: R, out: W, effects: &'a [Effect]) -> Self {
        Session {
            input: input.lines(),
            out,
            frames: None,
            effects,
        }
    }

    /// The next non-empty request line, or `None` when stdin closes.
    fn next_line(&mut self) -> Result<Option<String>, String> {
        for line in self.input.by_ref() {
            let line = line.map_err(|e| format!("stdin: {e}"))?;
            if !line.trim().is_empty() {
                return Ok(Some(line));
            }
        }
        Ok(None)
    }

    /// Answer EffectCraft's requests until it says `shutdown` or closes stdin.
    fn run(&mut self) -> Result<(), String> {
        while let Some(line) = self.next_line()? {
            let req: Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(e) => {
                    reply(&mut self.out, &error(format!("bad request: {e}")))?;
                    continue;
                }
            };
            match self.handle(&req, 0)? {
                Step::Reply(a) => reply(&mut self.out, &a)?,
                Step::Quiet => {}
                Step::Shutdown => return Ok(()),
            }
        }
        Ok(())
    }

    /// One request (at callback nesting `depth`). `Err` only when the connection is broken.
    fn handle(&mut self, req: &Value, depth: usize) -> Result<Step, String> {
        Ok(match req["op"].as_str().unwrap_or("") {
            "hello" => {
                let path = req["frames"].as_str().unwrap_or("");
                Step::Reply(match OpenOptions::new().read(true).write(true).open(path) {
                    Ok(f) => {
                        self.frames = Some(f);
                        let name = if self.effects.iter().all(|e| e.helper_only) {
                            "Majestic VFX Time"
                        } else {
                            "Majestic VFX"
                        };
                        json!({"op": "hello", "version": 1, "name": name, "helper_version": VERSION, "loads": []})
                    }
                    Err(e) => error(format!("can't open the frame exchange file: {e}")),
                })
            }
            "describe" => Step::Reply(describe(self.effects)),
            "load" => Step::Reply(error("the Majestic VFX helper does not load files")),
            "padding" => Step::Reply(padding(self.effects, req)),
            "render" => Step::Reply(match self.render(req, depth) {
                Ok(()) => json!({"op": "done"}),
                Err(Failure::Render(e)) => error(e),
                Err(Failure::Connection(e)) => return Err(e),
            }),
            "ping" => Step::Reply(json!({"op": "pong"})),
            "destroy" => Step::Quiet,
            "shutdown" => Step::Shutdown,
            other => Step::Reply(error(format!("unknown op `{other}`"))),
        })
    }

    /// Ask EffectCraft something during a render and wait for its answer, serving whatever it
    /// sends in between (renders it needs for the answer).
    fn call(&mut self, ask: &Value, depth: usize) -> Result<Value, String> {
        reply(&mut self.out, ask)?;
        loop {
            let Some(line) = self.next_line()? else {
                return Err("stdin closed while waiting for an answer".into());
            };
            let req: Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(e) => {
                    reply(&mut self.out, &error(format!("bad request: {e}")))?;
                    continue;
                }
            };
            match req["op"].as_str().unwrap_or("") {
                "image" | "params" | "error" => return Ok(req),
                _ if depth + 1 > MAX_DEPTH => {
                    reply(&mut self.out, &error("renders nested too deeply"))?;
                }
                _ => match self.handle(&req, depth + 1)? {
                    Step::Reply(a) => reply(&mut self.out, &a)?,
                    Step::Quiet => {}
                    Step::Shutdown => return Err("shutdown during a render".into()),
                },
            }
        }
    }

    /// The effect's input at layer time `t`, on `grid`; `None` when EffectCraft has none.
    fn input_at(
        &mut self,
        t: f64,
        grid: &ImageRef,
        depth: usize,
    ) -> Result<Option<Vec<Px>>, String> {
        if !t.is_finite() {
            return Ok(None);
        }
        let answer = self.call(&json!({"op": "input_at", "time": t}), depth)?;
        self.answer_image(&answer, grid)
    }

    /// The layer chosen in layer parameter `param` at layer time `t`, on `grid`; `None` when
    /// none is chosen or EffectCraft has nothing there.
    fn layer_input(
        &mut self,
        param: &str,
        t: f64,
        grid: &ImageRef,
        depth: usize,
    ) -> Result<Option<Vec<Px>>, String> {
        if !t.is_finite() {
            return Ok(None);
        }
        let ask = json!({"op": "layer_input", "param": param, "time": t});
        let answer = self.call(&ask, depth)?;
        self.answer_image(&answer, grid)
    }

    /// The pixels of an `image` answer, resampled onto `grid`.
    fn answer_image(&mut self, answer: &Value, grid: &ImageRef) -> Result<Option<Vec<Px>>, String> {
        if answer["op"] != "image" {
            return Ok(None);
        }
        let Some(r) = ImageRef::parse(&answer["image"]) else {
            return Ok(None);
        };
        let Some(file) = self.frames.as_mut() else {
            return Ok(None);
        };
        // A frame that can't be read is a missing frame, not a broken connection.
        Ok(read_image(file, &r).ok().map(|px| on_grid(px, &r, grid)))
    }

    /// The effect's flattened parameter values at layer time `t`.
    fn params_at(&mut self, t: f64, depth: usize) -> Result<Option<Vec<f64>>, String> {
        if !t.is_finite() {
            return Ok(None);
        }
        let answer = self.call(&json!({"op": "params_at", "time": t}), depth)?;
        Ok(answer["values"]
            .get(0)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()))
    }

    /// Render one frame in place in the exchange file.
    fn render(&mut self, req: &Value, depth: usize) -> Result<(), Failure> {
        let id = req["effect"].as_str().unwrap_or("");
        let e = find(self.effects, id)
            .ok_or_else(|| Failure::Render(format!("unknown effect `{id}`")))?;
        let grid = ImageRef::parse(&req["frame"]).ok_or(Failure::Render("bad frame".into()))?;
        let time = req["time"]
            .as_f64()
            .filter(|t| t.is_finite())
            .unwrap_or(0.0);
        let flat = flat(req);
        if flat.len() < flat_len(e.def.params) {
            return Err(Failure::Render(format!(
                "{} expects {} parameter values, got {}",
                e.def.name,
                flat_len(e.def.params),
                flat.len()
            )));
        }
        // The text parameters' strings, in declaration order (M_Looks' LUT path).
        let texts: Vec<String> = req["texts"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect())
            .unwrap_or_default();
        let fps = req["frame_rate"]
            .as_f64()
            .filter(|f| f.is_finite() && *f > 0.0)
            .unwrap_or(30.0);
        let range = req["frame_range"].as_array().and_then(|a| {
            let (s, e) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
            (s.is_finite() && e.is_finite() && e > s).then_some((s, e))
        });
        let file = self
            .frames
            .as_mut()
            .ok_or(Failure::Render("render before hello".into()))?;
        // Its own handle, as a time effect uses the session while it works on the frame.
        let file = file.try_clone().map_err(|e| Failure::Render(format!("the frame exchange file: {e}")))?;
        let mut broken = None;
        let mut run = |pixels: &mut [Px]| {
            let (scale, time) = majestic_core::sane(grid.scale, time);
            let mut frame = Frame { width: grid.width, height: grid.height, pixels, scale };
            let params = Params::with_texts(e.def.params, &flat, &texts);
            catch_unwind(AssertUnwindSafe(|| match e.kind {
                Kind::Still(f) => f(&mut frame, &params, time),
                Kind::Time(f) => {
                    let mut host = Host { session: &mut *self, grid, depth, fps, range, broken: None };
                    let r = f(&mut frame, &params, time, &mut host);
                    broken = host.broken.take();
                    r
                }
            }))
        };
        // On the frame where it is (EffectCraft stacks whatever the effect asks for after it), or
        // on a copy that is written back.
        let result = match in_place(&file, &grid, &mut run) {
            Some(result) => outcome(e, result),
            None => {
                let mut pixels = read_image(&file, &grid).map_err(Failure::Render)?;
                let result = run(&mut pixels);
                outcome(e, result).and_then(|()| write_image(&file, &grid, &pixels).map_err(Failure::Render))
            }
        };
        match broken {
            Some(e) => Err(Failure::Connection(e)),
            None => result,
        }
    }
}

/// What a render's result means for the reply.
fn outcome(e: &Effect, result: std::thread::Result<Result<(), Error>>) -> Result<(), Failure> {
    match result {
        Ok(Ok(())) => Ok(()),
        // A message is for the user (EffectCraft shows it on the effect).
        Ok(Err(Error::Message(m))) => Err(Failure::Render(m.to_string())),
        Ok(Err(err)) => Err(Failure::Render(format!("{}: {err:?}", e.def.name))),
        Err(_) => Err(Failure::Render(format!("{} failed (internal error)", e.def.name))),
    }
}

/// Why a render failed: the effect (an error reply, the helper carries on) or the connection
/// (the helper stops).
enum Failure {
    Render(String),
    Connection(String),
}

/// What a time effect asks for, answered through the session's callbacks.
struct Host<'s, 'a, R: BufRead, W: Write> {
    session: &'s mut Session<'a, R, W>,
    grid: ImageRef,
    depth: usize,
    fps: f64,
    range: Option<(f64, f64)>,
    /// The first broken-connection error (the render then fails and the helper stops).
    broken: Option<String>,
}

impl<R: BufRead, W: Write> TimeHost for Host<'_, '_, R, W> {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        if self.broken.is_some() {
            return None;
        }
        match self.session.input_at(t, &self.grid, self.depth) {
            Ok(px) => px,
            Err(e) => {
                self.broken = Some(e);
                None
            }
        }
    }

    /// Reads and uses each frame on a second thread while EffectCraft makes the next one. It
    /// leaves the images of this render alone until the render ends, and stacks new ones after.
    fn frames(&mut self, times: &[f64], use_frame: &mut (dyn FnMut(usize, Option<Vec<Px>>) -> bool + Send)) {
        let Some(file) = self.session.frames.as_ref().and_then(|f| f.try_clone().ok()) else { return };
        let grid = self.grid;
        std::thread::scope(|s| {
            // No room in between: at most one frame waits, still in the exchange file.
            let (to, from) = std::sync::mpsc::sync_channel::<(usize, Option<ImageRef>)>(0);
            let worker = s.spawn(move || {
                for (i, image) in from {
                    let px = image.and_then(|r| Some(on_grid(read_image(&file, &r).ok()?, &r, &grid)));
                    if !use_frame(i, px) {
                        break;
                    }
                }
            });
            for (i, t) in times.iter().enumerate() {
                let image = if t.is_finite() && self.broken.is_none() {
                    match self.session.call(&json!({"op": "input_at", "time": t}), self.depth) {
                        Ok(answer) if answer["op"] == "image" => ImageRef::parse(&answer["image"]),
                        Ok(_) => None,
                        Err(e) => {
                            self.broken = Some(e);
                            None
                        }
                    }
                } else {
                    None
                };
                // The worker has seen enough.
                if to.send((i, image)).is_err() {
                    break;
                }
            }
            drop(to);
            if let Err(panic) = worker.join() {
                std::panic::resume_unwind(panic);
            }
        });
    }

    fn layer_at(&mut self, param: &str, t: f64) -> Option<Vec<Px>> {
        if self.broken.is_some() {
            return None;
        }
        match self.session.layer_input(param, t, &self.grid, self.depth) {
            Ok(px) => px,
            Err(e) => {
                self.broken = Some(e);
                None
            }
        }
    }

    fn params_at(&mut self, t: f64) -> Option<Vec<f64>> {
        if self.broken.is_some() {
            return None;
        }
        match self.session.params_at(t, self.depth) {
            Ok(v) => v,
            Err(e) => {
                self.broken = Some(e);
                None
            }
        }
    }

    fn frame_rate(&self) -> f64 {
        self.fps
    }

    fn frame_range(&self) -> Option<(f64, f64)> {
        self.range
    }
}

fn describe(effects: &[Effect]) -> Value {
    let mut list = vec![];
    let mut errors = vec![];
    for e in effects {
        match serde_json::from_str::<Value>(&manifest_json(e.def)) {
            Ok(manifest) => {
                list.push(json!({"manifest": manifest, "padding": e.padding.is_some()}))
            }
            Err(err) => errors.push(format!("{}: {err}", e.def.name)),
        }
    }
    json!({"op": "effects", "effects": list, "errors": errors})
}

fn find<'a>(effects: &'a [Effect], id: &str) -> Option<&'a Effect> {
    effects.iter().find(|e| e.def.id == id)
}

/// The flattened parameter values (JSON numbers; anything else becomes NaN, which every
/// effect treats as "use the default").
fn flat(req: &Value) -> Vec<f64> {
    req["flat"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
        .unwrap_or_default()
}

fn padding(effects: &[Effect], req: &Value) -> Value {
    let pixels = (|| {
        let e = find(effects, req["effect"].as_str()?)?;
        let pad = e.padding?;
        let flat = flat(req);
        if flat.len() < flat_len(e.def.params) {
            return None;
        }
        let scale = req["scale"]
            .as_f64()
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        let side = |i: usize| req["layer_size"][i].as_f64().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1920.0) * scale;
        let px = pad(&Params::new(e.def.params, &flat), padding::Layer { w: side(0), h: side(1), scale });
        // In steps, so that wide blurs, worked out on smaller copies, don't shimmer while an
        // animated setting changes the room.
        px.is_finite()
            .then(|| (px.clamp(0.0, MAX_PADDING).ceil() as u64).next_multiple_of(16))
    })()
    .unwrap_or(0);
    json!({"op": "padding", "pixels": pixels})
}

/// A test picture: black, with white bars and a soft disc (as `tools/bench` uses), moved
/// `shift` pixels to the right.
fn test_picture(w: usize, h: usize, shift: f64) -> Vec<Px> {
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f64 - shift) / w as f64, y as f64 / h as f64);
            let bars = (0.3..0.7).contains(&v)
                && ((u * 14.0) as usize).is_multiple_of(2)
                && (0.15..0.85).contains(&u);
            let d = ((u - 0.5).powi(2) * 3.0 + (v - 0.5).powi(2)).sqrt();
            let val = if bars {
                1.0
            } else {
                (0.2 - d).max(0.0) as f32 * 2.0
            };
            px.push([val, val, val, 1.0]);
        }
    }
    px
}

/// [`test_picture`], drawn once and then copied, so the bench times the effect and not the
/// drawing of its input.
///
/// The time it takes is added to [`HOST_NANOS`]: it's the host's work, not the effect's.
fn bench_frame(w: usize, h: usize, shift: f64) -> Vec<Px> {
    let t = std::time::Instant::now();
    let px = drawn_frame(w, h, shift);
    HOST_NANOS.fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    px
}

/// Time spent in [`bench_frame`] so far.
static HOST_NANOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether the effect refuses to work with these settings, as those do that need a layer chosen.
fn needs_layer(e: &Effect, flat: &[f64]) -> bool {
    let (w, h) = (64, 36);
    let mut px = test_picture(w, h, 0.0);
    let mut frame = Frame { width: w, height: h, pixels: &mut px, scale: 1.0 };
    let params = Params::new(e.def.params, flat);
    let done = match e.kind {
        Kind::Still(f) => f(&mut frame, &params, 0.5),
        Kind::Time(f) => f(&mut frame, &params, 0.55, &mut BenchHost { w, h, flat: flat.to_vec() }),
    };
    matches!(done, Err(majestic_core::Error::Message(_)))
}

/// Milliseconds `f` takes, without the frames it asks the bench's host for.
fn effect_ms(f: impl FnOnce()) -> f64 {
    let host = || HOST_NANOS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6;
    let (t, before) = (std::time::Instant::now(), host());
    f();
    (t.elapsed().as_secs_f64() * 1000.0 - (host() - before)).max(0.0)
}

fn drawn_frame(w: usize, h: usize, shift: f64) -> Vec<Px> {
    use std::sync::Mutex;
    static DRAWN: Mutex<Vec<(usize, usize, f64, Vec<Px>)>> = Mutex::new(Vec::new());
    let mut d = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = d.iter().find(|f| (f.0, f.1, f.2) == (w, h, shift)) {
        return f.3.clone();
    }
    let px = test_picture(w, h, shift);
    d.push((w, h, shift, px.clone()));
    px
}

/// The bench's stand-in for EffectCraft: a source moving 6 px a frame at 30 fps for 10 s.
struct BenchHost {
    w: usize,
    h: usize,
    flat: Vec<f64>,
}

impl TimeHost for BenchHost {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        Some(bench_frame(self.w, self.h, (t * 30.0).round() * 6.0))
    }
    /// Any layer parameter: the same moving picture, a little behind.
    fn layer_at(&mut self, _: &str, t: f64) -> Option<Vec<Px>> {
        Some(bench_frame(self.w, self.h, (t * 30.0).round() * 6.0 - 40.0))
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        Some(self.flat.clone())
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        Some((0.0, 10.0))
    }
}

/// Prints a checksum of every effect's picture at its defaults, at each popup option, with each
/// checkbox flipped and with all sliders half way: run it before and after a speed-up and
/// compare the two lists to see that no picture changed. `only` limits it to one effect name;
/// with a folder in `save`, each picture is also written there as raw 32-bit RGBA floats.
fn check(effects: &[Effect], only: Option<&str>, save: Option<&str>) {
    use majestic_core::params::Kind as P;
    let (w, h) = (640usize, 360usize);
    // Coloured, textured and partly transparent, unlike the bench's grey card.
    let mut picture = test_picture(w, h, 0.0);
    for (i, p) in picture.iter_mut().enumerate() {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        let a = if y > 300.0 { 0.0 } else if x > 560.0 { 0.5 } else { 1.0 };
        let t = 0.25 + 0.2 * (x * 0.05).sin() * (y * 0.07).cos();
        *p = [(p[0] * 0.7 + t) * a, (p[1] * 0.6 + t * 0.5) * a, (p[2] * 0.4 + 0.5 - t) * a, a];
    }
    for e in effects.iter().filter(|e| only.is_none_or(|n| n == e.def.name)) {
        let has = |id: &str| e.def.params.iter().any(|p| p.id == id);
        let mut base: Vec<(&str, Vec<f64>)> = vec![];
        if has("progress") {
            base.push(("progress", vec![45.0]));
        }
        for p in e.def.params.iter().filter(|p| matches!(p.kind, P::Layer)) {
            base.push((p.id, vec![1.0]));
        }
        let mut cases: Vec<(String, Vec<(&str, Vec<f64>)>)> = vec![("defaults".into(), vec![])];
        let mut middle = vec![];
        for p in e.def.params {
            match p.kind {
                P::Popup { options, default } => {
                    for i in (0..options.len()).filter(|i| *i != default as usize) {
                        cases.push((format!("{}={i}", p.id), vec![(p.id, vec![i as f64])]));
                    }
                }
                P::Checkbox { default } => {
                    let v = if default { 0.0 } else { 1.0 };
                    cases.push((format!("{}={v}", p.id), vec![(p.id, vec![v])]));
                }
                P::Slider { slider_min, slider_max, decimals, .. } if p.id != "progress" => {
                    let k = 10f64.powi(i32::from(decimals));
                    middle.push((p.id, vec![((slider_min + slider_max) / 2.0 * k).round() / k]));
                }
                _ => {}
            }
        }
        cases.push(("middle".into(), middle));
        for (name, extra) in cases {
            let all: Vec<(&str, &[f64])> = base.iter().chain(&extra).map(|(k, v)| (*k, v.as_slice())).collect();
            let flat = with(e.def.params, [w as f64, h as f64], &all);
            let mut px = picture.clone();
            let mut frame = Frame { width: w, height: h, pixels: &mut px, scale: 1.0 };
            let params = Params::new(e.def.params, &flat);
            let ok = match e.kind {
                Kind::Still(f) => f(&mut frame, &params, 0.5),
                Kind::Time(f) => f(&mut frame, &params, 0.55, &mut BenchHost { w, h, flat: flat.clone() }),
            }
            .is_ok();
            let sum = px.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3));
            println!("{} {name} {sum:016x}{}", e.def.name, if ok { "" } else { " error" });
            if let Some(dir) = save {
                let bytes: Vec<u8> = px.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
                let file = std::path::Path::new(dir).join(format!("{} {name}.f32", e.def.name));
                if let Err(e) = std::fs::write(&file, bytes) {
                    println!("  can't write {}: {e}", file.display());
                }
            }
        }
    }
}

/// Time every effect at its defaults (transitions half way) on a `w × h` test picture.
fn bench(effects: &[Effect], w: usize, h: usize) {
    let picture = test_picture(w, h, 0.0);
    println!(
        "Majestic VFX native helper {VERSION}, {w} x {h}, {} threads",
        majestic_core::par::threads()
    );
    let mut total = 0.0;
    for e in effects {
        let progress: &[f64] = &[50.0];
        let mut set: Vec<(&str, &[f64])> = if e.def.params.iter().any(|p| p.id == "progress") {
            vec![("progress", progress)]
        } else {
            vec![]
        };
        // Where the effect needs one, layer parameters name a layer (the bench host serves any).
        let chosen: &[f64] = &[1.0];
        let needs = needs_layer(e, &with(e.def.params, [w as f64, h as f64], &set));
        for p in e.def.params.iter().take_while(|_| needs).filter(|p| matches!(p.kind, majestic_core::params::Kind::Layer)) {
            set.push((p.id, chosen));
        }
        let flat = with(e.def.params, [w as f64, h as f64], &set);
        let mut best = f64::MAX;
        let mut sum = 0u64;
        for _ in 0..3 {
            let mut px = picture.clone();
            let (t, host_before) = (Instant::now(), HOST_NANOS.load(std::sync::atomic::Ordering::Relaxed));
            let mut frame = Frame {
                width: w,
                height: h,
                pixels: &mut px,
                scale: 1.0,
            };
            let params = Params::new(e.def.params, &flat);
            let ok = match e.kind {
                Kind::Still(f) => f(&mut frame, &params, 0.5),
                Kind::Time(f) => {
                    let mut host = BenchHost {
                        w,
                        h,
                        flat: flat.clone(),
                    };
                    // Between two source frames at the default 50 %.
                    f(&mut frame, &params, 0.55, &mut host)
                }
            }
            .is_ok();
            let host = HOST_NANOS.load(std::sync::atomic::Ordering::Relaxed) - host_before;
            best = best.min(t.elapsed().as_secs_f64() - host as f64 / 1e9);
            // A checksum of the exact bits, to compare runs with different thread counts.
            sum = px.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| {
                (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3)
            });
            if !ok {
                println!("{:<18} failed", e.def.name);
            }
        }
        total += best;
        println!("{:<18} {:>7.1} ms   {sum:016x}", e.def.name, best * 1000.0);
    }
    println!("{:<18} {:>7.1} ms", "all", total * 1000.0);
}

mod stress;
#[cfg(test)]
mod tests;
