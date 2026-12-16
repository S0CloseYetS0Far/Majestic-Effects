//! Row-parallel loops for the native helper.
//!
//! Most of the work in these effects is independent per row: a horizontal blur pass, a noise
//! row, a per-pixel colour step. [`rows`] splits an image's rows into one contiguous band per
//! core and runs the same closure on each band at once (`std::thread::scope`, no thread pool
//! or dependencies). Bands are whole rows, each written by exactly one thread, so the result is
//! identical to the serial loop, bit for bit.
//!
//! The WebAssembly plug-ins have no threads: on `wasm32` everything runs as one band, so the
//! plug-in build and its output don't change. Small images also run as one band, since starting
//! threads costs more than it saves.

/// Below this many values per band, splitting isn't worth a thread.
const MIN_BAND: usize = 32 * 1024;

/// The number of threads [`rows`] uses: the machine's cores (1 on `wasm32`). Set
/// `MAJESTIC_THREADS` to override (1 = serial).
pub fn threads() -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        static N: OnceLock<usize> = OnceLock::new();
        *N.get_or_init(|| {
            std::env::var("MAJESTIC_THREADS")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0)
                .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
                .min(64)
        })
    }
}

/// Run `f(first_row, band)` over `data` (rows of `width` values) split into bands of whole
/// rows, in parallel where it pays. `band` holds rows `first_row …` contiguously.
pub fn rows<T: Send>(data: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if width == 0 || data.is_empty() {
        return;
    }
    let height = data.len() / width;
    let n = threads().min(data.len() / MIN_BAND).min(height).max(1);
    if n <= 1 {
        f(0, data);
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        f(0, data);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let per = height.div_ceil(n);
        let f = &f;
        std::thread::scope(|s| {
            for (i, band) in data.chunks_mut(per * width).enumerate() {
                s.spawn(move || f(i * per, band));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_once_in_place() {
        for (w, h) in [(1, 1), (7, 3), (300, 500), (1000, 333)] {
            let mut v = vec![0usize; w * h];
            rows(&mut v, w, |y0, band| {
                for (i, x) in band.iter_mut().enumerate() {
                    *x += (y0 + i / w) * w + i % w + 1;
                }
            });
            assert!(v.iter().enumerate().all(|(i, x)| *x == i + 1), "{w} x {h}");
        }
    }
}
