//! The EffectCraft WebAssembly plug-in ABI (versions 1 and 2).
//!
//! A plug-in module has no imports and exports:
//!
//! | export | signature | |
//! |---|---|---|
//! | `memory` | memory | shared with the host (Rust exports it automatically) |
//! | `ec_api_version` | `() -> i32` | `1` |
//! | `ec_manifest_ptr`, `ec_manifest_len` | `() -> i32` | the JSON manifest |
//! | `ec_alloc` | `(bytes: i32) -> i32` | a buffer of at least `bytes` bytes, 8-byte aligned |
//! | `ec_render` | `(pixels, width, height, params, nparams: i32, time, scale: f64) -> i32` | 0 = success |
//!
//! For every frame the host calls `ec_alloc` for one buffer, writes the parameters (`nparams`
//! little-endian `f64`s) and then the pixels (`width × height × 4` little-endian `f32`s) into it,
//! calls `ec_render` and reads the pixels back. Any non-zero return (or a trap) makes the host
//! keep the frame as it was.
//!
//! [`export_effect!`](crate::export_effect) writes all of these for an effect; [`render_entry`]
//! is the one place where the host's raw pointers become checked Rust slices.
//!
//! **ABI 2** (`ec_api_version` = 2) replaces `ec_render` with `ec_render2`, which takes the same
//! arguments plus the previous and next frames (`prev: i32, prev_time: f64, next: i32,
//! next_time: f64, flags: i32`; see [`crate::time`]). Effects that look at other frames use
//! [`export_effect2!`](crate::export_effect2) and [`render_entry2`]. Each module picks one ABI.

use crate::params::{EffectDef, Params, flat_len};
use crate::{Error, Frame};

/// Return codes of `ec_render`.
pub const OK: i32 = 0;
pub const BAD_ARGUMENTS: i32 = 1;
pub const RENDER_FAILED: i32 = 2;

/// The most bytes a wasm32 module can address.
const MAX_ADDRESSABLE: u64 = 1 << 32;

/// An effect's render function: process `frame` in place with this frame's `params` at layer
/// time `time` (seconds).
pub type RenderFn = fn(&mut Frame, &Params, f64) -> Result<(), Error>;

/// Turn the host's raw arguments into a [`Frame`] and [`Params`] and run `render`.
///
/// # Safety
///
/// `pixels` must point to `width × height` RGBA `f32` pixels and `params` to `nparams` `f64`s,
/// both inside the buffer this module's `ec_alloc` returned, as the ABI guarantees. Everything
/// else (negative or overflowing sizes, too few parameters, misaligned pointers) is checked
/// here and refused with an error code instead of being trusted.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_entry(
    fx: &EffectDef,
    render: RenderFn,
    pixels: usize,
    width: i32,
    height: i32,
    params: usize,
    nparams: i32,
    time: f64,
    scale: f64,
) -> i32 {
    // SAFETY: forwarded from this function's contract.
    unsafe {
        entry_with(
            fx, &render, pixels, width, height, params, nparams, time, scale,
        )
    }
}

/// The checks and slices shared by both ABIs.
///
/// # Safety
///
/// As [`render_entry`].
#[allow(clippy::too_many_arguments)]
unsafe fn entry_with(
    fx: &EffectDef,
    render: &dyn Fn(&mut Frame, &Params, f64) -> Result<(), Error>,
    pixels: usize,
    width: i32,
    height: i32,
    params: usize,
    nparams: i32,
    time: f64,
    scale: f64,
) -> i32 {
    let (Ok(w), Ok(h), Ok(np)) = (
        usize::try_from(width),
        usize::try_from(height),
        usize::try_from(nparams),
    ) else {
        return BAD_ARGUMENTS;
    };
    let Some(n) = w.checked_mul(h) else {
        return BAD_ARGUMENTS;
    };
    // A wasm32 module's whole memory is at most 4 GiB (EffectCraft caps it at 1 GiB), so a frame
    // that claims more pixels than fit in it is a broken call, not something to build a slice of.
    if (n as u64).saturating_mul(16) > MAX_ADDRESSABLE
        || (np as u64).saturating_mul(8) > MAX_ADDRESSABLE
    {
        return BAD_ARGUMENTS;
    }
    if np < flat_len(fx.params)
        || !pixels.is_multiple_of(4)
        || !params.is_multiple_of(8)
        || pixels == 0
        || params == 0
    {
        return BAD_ARGUMENTS;
    }
    // SAFETY: the host wrote `nparams` f64s at `params` and `n` pixels at `pixels` inside the
    // buffer `ec_alloc` gave it (the ABI contract); alignment was checked above.
    let flat: &[f64] = unsafe { core::slice::from_raw_parts(params as *const f64, np) };
    let px: &mut [[f32; 4]] =
        unsafe { core::slice::from_raw_parts_mut(pixels as *mut [f32; 4], n) };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let time = if time.is_finite() { time } else { 0.0 };
    let mut frame = Frame {
        width: w,
        height: h,
        pixels: px,
        scale,
    };
    let p = Params::new(fx.params, flat);
    match render(&mut frame, &p, time) {
        Ok(()) => OK,
        Err(_) => RENDER_FAILED,
    }
}

/// An ABI 2 effect's render function: as [`RenderFn`], plus the frames around this one.
pub type RenderFn2 = fn(&mut Frame, &Params, f64, &crate::time::Neighbours) -> Result<(), Error>;

/// [`render_entry`] for ABI 2 (`ec_render2`): the same checks, and the previous and next frames,
/// which the host always allocates (zeroed when absent) right after the current frame. `flags`
/// bit 0 says `prev` holds a real frame, bit 1 `next`.
///
/// # Safety
///
/// As [`render_entry`], and `prev` and `next` each point to `width × height` pixels inside the
/// same buffer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_entry2(
    fx: &EffectDef,
    render: RenderFn2,
    pixels: usize,
    width: i32,
    height: i32,
    params: usize,
    nparams: i32,
    time: f64,
    scale: f64,
    prev: usize,
    prev_time: f64,
    next: usize,
    next_time: f64,
    flags: i32,
) -> i32 {
    let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
        return BAD_ARGUMENTS;
    };
    let Some(n) = w.checked_mul(h) else {
        return BAD_ARGUMENTS;
    };
    if (n as u64).saturating_mul(16) > MAX_ADDRESSABLE {
        return BAD_ARGUMENTS;
    }
    let side = |ptr: usize, t: f64, bit: i32| -> Result<Option<crate::time::Side<'static>>, i32> {
        if flags & bit == 0 {
            return Ok(None);
        }
        if ptr == 0 || !ptr.is_multiple_of(4) || !t.is_finite() {
            return Err(BAD_ARGUMENTS);
        }
        // SAFETY: the host wrote `n` pixels at `ptr` inside the buffer `ec_alloc` gave it (the
        // ABI 2 contract); alignment was checked above. The slice lives for this call only.
        let px: &'static [[f32; 4]] =
            unsafe { core::slice::from_raw_parts(ptr as *const [f32; 4], n) };
        Ok(Some(crate::time::Side {
            time: t,
            pixels: px,
        }))
    };
    let (prev, next) = match (side(prev, prev_time, 1), side(next, next_time, 2)) {
        (Ok(p), Ok(q)) => (p, q),
        _ => return BAD_ARGUMENTS,
    };
    let around = crate::time::Neighbours { prev, next };
    let wrapped = |frame: &mut Frame, p: &Params, t: f64| render(frame, p, t, &around);
    // SAFETY: forwarded from this function's contract.
    unsafe {
        entry_with(
            fx, &wrapped, pixels, width, height, params, nparams, time, scale,
        )
    }
}

/// Write the `ec_*` exports for one effect: `export_effect!(DEF, render)` where `DEF` is the
/// effect's [`EffectDef`] and `render` its [`RenderFn`]. The exports only exist when compiling
/// for `wasm32` (native builds, such as `cargo test`, just test the render function).
#[macro_export]
macro_rules! export_effect {
    ($def:expr, $render:path) => {
        #[cfg(target_arch = "wasm32")]
        mod ec_exports {
            use std::cell::RefCell;
            use std::sync::OnceLock;

            /// The manifest, built once from the parameter table and kept for the module's life
            /// (the host reads it through a pointer).
            fn manifest() -> &'static str {
                static M: OnceLock<String> = OnceLock::new();
                M.get_or_init(|| $crate::params::manifest_json(&$def))
            }

            thread_local! {
                /// One reusable buffer (`u64`s, so it is 8-byte aligned) for parameters + pixels.
                static BUF: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_api_version() -> i32 {
                1
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_manifest_ptr() -> i32 {
                manifest().as_ptr() as usize as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_manifest_len() -> i32 {
                manifest().len() as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_alloc(bytes: i32) -> i32 {
                BUF.with(|b| {
                    let mut b = b.borrow_mut();
                    let words = (bytes.max(0) as usize).div_ceil(8);
                    if b.len() < words {
                        b.resize(words, 0);
                    }
                    b.as_mut_ptr() as usize as i32
                })
            }

            /// # Safety
            /// Called by the host with pointers into the buffer `ec_alloc` returned.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn ec_render(
                pixels: i32,
                width: i32,
                height: i32,
                params: i32,
                nparams: i32,
                time: f64,
                scale: f64,
            ) -> i32 {
                // wasm32 pointers are 32-bit: reinterpret the i32 as an unsigned address.
                let (pixels, params) = (pixels as u32 as usize, params as u32 as usize);
                // SAFETY: the host passes pointers into the buffer `ec_alloc` returned (ABI 1).
                unsafe {
                    $crate::abi::render_entry(
                        &$def, $render, pixels, width, height, params, nparams, time, scale,
                    )
                }
            }
        }
    };
}

#[macro_export]
macro_rules! export_effect2 {
    ($def:expr, $render:path) => {
        #[cfg(target_arch = "wasm32")]
        mod ec_exports2 {
            use std::cell::RefCell;
            use std::sync::OnceLock;

            /// The manifest, built once from the parameter table and kept for the module's life
            /// (the host reads it through a pointer).
            fn manifest() -> &'static str {
                static M: OnceLock<String> = OnceLock::new();
                M.get_or_init(|| $crate::params::manifest_json(&$def))
            }

            thread_local! {
                /// One reusable buffer (`u64`s, so it is 8-byte aligned) for parameters + pixels.
                static BUF: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_api_version() -> i32 {
                2
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_manifest_ptr() -> i32 {
                manifest().as_ptr() as usize as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_manifest_len() -> i32 {
                manifest().len() as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn ec_alloc(bytes: i32) -> i32 {
                BUF.with(|b| {
                    let mut b = b.borrow_mut();
                    let words = (bytes.max(0) as usize).div_ceil(8);
                    if b.len() < words {
                        b.resize(words, 0);
                    }
                    b.as_mut_ptr() as usize as i32
                })
            }

            /// # Safety
            /// Called by the host with pointers into the buffer `ec_alloc` returned.
            #[allow(clippy::too_many_arguments)]
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn ec_render2(
                pixels: i32,
                width: i32,
                height: i32,
                params: i32,
                nparams: i32,
                time: f64,
                scale: f64,
                prev: i32,
                prev_time: f64,
                next: i32,
                next_time: f64,
                flags: i32,
            ) -> i32 {
                // wasm32 pointers are 32-bit: reinterpret each i32 as an unsigned address.
                let a = |p: i32| p as u32 as usize;
                // SAFETY: the host passes pointers into the buffer `ec_alloc` returned (ABI 2).
                unsafe {
                    $crate::abi::render_entry2(
                        &$def,
                        $render,
                        a(pixels),
                        width,
                        height,
                        a(params),
                        nparams,
                        time,
                        scale,
                        a(prev),
                        prev_time,
                        a(next),
                        next_time,
                        flags,
                    )
                }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{AUTHOR, CATEGORY, VERSION, slider};

    const DEFS: &[crate::params::ParamDef] =
        &[slider("gain", "Gain", 2.0, 0.0, 10.0, 0.0, 10.0, 1)];
    const FX: EffectDef = EffectDef {
        id: "org.test.gain",
        name: "M_Gain",
        category: CATEGORY,
        version: VERSION,
        author: AUTHOR,
        description: "",
        params: DEFS,
    };

    fn gain(frame: &mut Frame, p: &Params, _t: f64) -> Result<(), Error> {
        let g = p.f("gain") as f32;
        for px in frame.pixels.iter_mut() {
            px[0] *= g;
        }
        Ok(())
    }

    fn shift_from_prev(
        frame: &mut Frame,
        _p: &Params,
        _t: f64,
        n: &crate::time::Neighbours,
    ) -> Result<(), Error> {
        let prev = n.prev.ok_or(Error::BadArguments)?;
        for (o, p) in frame.pixels.iter_mut().zip(prev.pixels) {
            *o = [p[0], p[1], p[2], prev.time as f32];
        }
        Ok(())
    }

    #[test]
    fn render_entry2_passes_the_neighbours_it_is_told_about() {
        let mut buf = vec![[0.0f32; 4]; 18];
        for (i, p) in buf.iter_mut().enumerate() {
            *p = [i as f32, 0.0, 0.0, 1.0];
        }
        let params = [1.0f64];
        let base = buf.as_mut_ptr() as usize;
        let (cur, prev, next) = (base, base + 6 * 16, base + 12 * 16);
        let ap = params.as_ptr() as usize;
        let call = |flags| unsafe {
            render_entry2(
                &FX,
                shift_from_prev,
                cur,
                3,
                2,
                ap,
                1,
                1.0,
                1.0,
                prev,
                0.5,
                next,
                1.5,
                flags,
            )
        };
        assert_eq!(call(0), RENDER_FAILED, "no previous frame flagged");
        assert_eq!(call(3), OK);
        assert_eq!(buf[0], [6.0, 0.0, 0.0, 0.5]);
        assert_eq!(buf[5], [11.0, 0.0, 0.0, 0.5]);
        assert_eq!(
            unsafe {
                render_entry2(
                    &FX,
                    shift_from_prev,
                    cur,
                    3,
                    2,
                    ap,
                    1,
                    1.0,
                    1.0,
                    prev + 2,
                    0.5,
                    next,
                    1.5,
                    1,
                )
            },
            BAD_ARGUMENTS,
            "misaligned neighbour"
        );
    }

    #[test]
    fn render_entry_runs_and_refuses_bad_arguments() {
        let mut px = vec![[0.25f32, 0.0, 0.0, 1.0]; 6];
        let params = [3.0f64];
        let (pp, ap) = (px.as_mut_ptr() as usize, params.as_ptr() as usize);
        let r = unsafe { render_entry(&FX, gain, pp, 3, 2, ap, 1, 0.0, 1.0) };
        assert_eq!(r, OK);
        assert_eq!(px[5][0], 0.75);
        assert_eq!(
            unsafe { render_entry(&FX, gain, pp, -1, 2, ap, 1, 0.0, 1.0) },
            BAD_ARGUMENTS
        );
        assert_eq!(
            unsafe { render_entry(&FX, gain, pp, 3, 2, ap, 0, 0.0, 1.0) },
            BAD_ARGUMENTS,
            "too few parameters"
        );
        assert_eq!(
            unsafe { render_entry(&FX, gain, pp + 2, 3, 2, ap, 1, 0.0, 1.0) },
            BAD_ARGUMENTS,
            "misaligned"
        );
        assert_eq!(
            unsafe { render_entry(&FX, gain, pp, i32::MAX, i32::MAX, ap, 1, 0.0, 1.0) },
            BAD_ARGUMENTS,
            "more pixels than wasm32 memory holds"
        );
    }
}
