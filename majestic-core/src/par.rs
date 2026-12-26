//! Row-parallel loops for the native helper.
//!
//! Most of the work in these effects is independent per row: a horizontal blur pass, a noise
//! row, a per-pixel colour step. [`rows`] splits an image's rows into contiguous bands and runs
//! the same closure on them at once, on a thread pool that lives as long as the helper
//! (starting 12 threads for every pass cost more than many passes do). There are a few more
//! bands than cores, so a core that is busy with something else doesn't hold up the frame.
//! Bands are whole rows, each written by exactly one thread, so the result is identical to the
//! serial loop, bit for bit.
//!
//! The WebAssembly plug-ins have no threads: on `wasm32` everything runs as one band, so the
//! plug-in build and its output don't change. Small images also run as one band, since starting
//! threads costs more than it saves.

/// Below this many values per band, splitting isn't worth a thread.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const MIN_BAND: usize = 8 * 1024;
/// Bands per thread.
#[cfg(not(target_arch = "wasm32"))]
const BANDS: usize = 3;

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

/// The pool, with [`threads`] workers.
#[cfg(not(target_arch = "wasm32"))]
fn pool() -> Option<&'static rayon_core::ThreadPool> {
    use std::sync::OnceLock;
    static POOL: OnceLock<Option<rayon_core::ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| rayon_core::ThreadPoolBuilder::new().num_threads(threads()).build().ok()).as_ref()
}

/// Run `f(first_row, band)` over `data` (rows of `width` values) split into bands of whole
/// rows, in parallel where it pays. `band` holds rows `first_row …` contiguously.
pub fn rows<T: Send>(data: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if width == 0 || data.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let height = data.len() / width;
        let n = if threads() == 1 { 1 } else { (threads() * BANDS).min(data.len() / MIN_BAND).min(height) };
        if let (true, Some(pool)) = (n > 1, pool()) {
            let per = height.div_ceil(n);
            let f = &f;
            pool.scope(|s| {
                for (i, band) in data.chunks_mut(per * width).enumerate() {
                    s.spawn(move |_| f(i * per, band));
                }
            });
            return;
        }
    }
    f(0, data);
}

/// Runs `f` on the columns of `data` (rows of `width` values), each handed over as a contiguous
/// line: strips of [`STRIP`] columns are copied out, worked on in the processor's cache and
/// copied back, in parallel. `f` gets the lines of one strip, `height` values each. For column
/// passes this replaces transposing the whole image there and back.
pub fn columns<T: Copy + Default + Send + Sync>(data: &mut [T], width: usize, f: impl Fn(&mut [T]) + Sync) {
    if width == 0 || data.len() < width {
        return;
    }
    let height = data.len() / width;
    struct Shared<T>(*mut T);
    // SAFETY: the strips below read and write disjoint columns, and `scope` ends before `data`
    // is used again.
    unsafe impl<T: Send> Send for Shared<T> {}
    unsafe impl<T: Send> Sync for Shared<T> {}
    let base = Shared(data.as_mut_ptr());
    let strip = |i: usize| {
        let base = &base;
        let x0 = i * STRIP;
        let n = STRIP.min(width - x0);
        let mut lines = vec![T::default(); n * height];
        for y in 0..height {
            // SAFETY: `y < height` and `x0 + n <= width`, so the span lies inside `data`; no
            // other strip touches these columns.
            let row = unsafe { std::slice::from_raw_parts(base.0.add(y * width + x0), n) };
            for (k, v) in row.iter().enumerate() {
                lines[k * height + y] = *v;
            }
        }
        f(&mut lines);
        for y in 0..height {
            // SAFETY: as above.
            let row = unsafe { std::slice::from_raw_parts_mut(base.0.add(y * width + x0), n) };
            for (k, v) in row.iter_mut().enumerate() {
                *v = lines[k * height + y];
            }
        }
    };
    let strips = width.div_ceil(STRIP);
    if data.len() < MIN_BAND {
        (0..strips).for_each(strip);
    } else {
        jobs(strips, strip);
    }
}

/// Columns worked on together by [`columns`]: 256 bytes of a row of pixels at a time.
const STRIP: usize = 16;

/// `f(index, value)` for every value of `data`, on every core: the parallel form of
/// `for (i, v) in data.iter_mut().enumerate()`.
#[inline]
pub fn each<T: Send>(data: &mut [T], f: impl Fn(usize, &mut T) + Sync) {
    rows(data, 1, |i0, band| {
        for (k, v) in band.iter_mut().enumerate() {
            f(i0 + k, v);
        }
    });
}

/// `f(x, y, value)` for every value of `data` (rows of `width` values), on every core, in small
/// square tiles: for pixels read from another picture along slanted or curved paths. Row by row
/// such reads cross so many of its rows that the next row finds none of them in the processor's
/// cache any more. The plug-ins go row by row (their cost is the instructions).
#[inline]
pub fn tiles<T: Send>(data: &mut [T], width: usize, f: impl Fn(usize, usize, &mut T) + Sync) {
    let tile = if cfg!(target_arch = "wasm32") { width.max(1) } else { 64 };
    rows(data, width, |y0, band| {
        for (b, block) in band.chunks_mut(width * tile).enumerate() {
            for x0 in (0..width).step_by(tile) {
                for (r, line) in block.chunks_mut(width).enumerate() {
                    let y = y0 + b * tile + r;
                    for (x, v) in line.iter_mut().enumerate().skip(x0).take(tile) {
                        f(x, y, v);
                    }
                }
            }
        }
    });
}

/// `(0..n).map(f).collect()`, on every core.
#[inline]
pub fn map<T: Send + Copy>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = Vec::with_capacity(n);
    // Straight into the new memory: clearing a frame first costs as much as many passes.
    each(&mut out.spare_capacity_mut()[..n], |i, v| {
        v.write(f(i));
    });
    // SAFETY: `each` wrote all `n` values (a panic in `f` leaves before this line; the values
    // are `Copy`, so nothing needs dropping then).
    unsafe { out.set_len(n) };
    out
}

/// Runs `f(i)` for `i` in `0..n` at once and returns the results in order: for a few big,
/// independent jobs (three channels, bands to add up), not for pixels.
pub fn jobs<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(not(target_arch = "wasm32"))]
    if let (true, Some(pool)) = (n > 1 && threads() > 1, pool()) {
        let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
        let f = &f;
        pool.scope(|s| {
            for (i, o) in out.iter_mut().enumerate() {
                s.spawn(move |_| *o = Some(f(i)));
            }
        });
        return out.into_iter().flatten().collect();
    }
    (0..n).map(f).collect()
}

/// A copy of `src`, made on every core.
pub fn to_vec<T: Copy + Send + Sync>(src: &[T]) -> Vec<T> {
    let mut out = Vec::with_capacity(src.len());
    rows(&mut out.spare_capacity_mut()[..src.len()], 1, |i, band| {
        band.write_copy_of_slice(&src[i..i + band.len()]);
    });
    // SAFETY: `rows` hands out every value once, and each was written.
    unsafe { out.set_len(src.len()) };
    out
}

/// Copies `src` over `dst` (equally long) on every core.
pub fn copy<T: Copy + Send + Sync>(dst: &mut [T], src: &[T]) {
    let n = dst.len().min(src.len());
    rows(&mut dst[..n], 1, |i, band| band.copy_from_slice(&src[i..i + band.len()]));
}

/// Whether the caller already runs on one of the pool's threads.
pub fn in_pool() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rayon_core::current_thread_index().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_map_jobs_and_copies_match_the_serial_loop() {
        let n = 200_001;
        let want: Vec<usize> = (0..n).map(|i| i * 3 + 1).collect();
        assert_eq!(map(n, |i| i * 3 + 1), want);
        let mut v = want.clone();
        each(&mut v, |i, x| *x -= i * 3);
        assert!(v.iter().all(|x| *x == 1));
        assert_eq!(to_vec(&want), want);
        let mut v = vec![0; 501 * 399];
        tiles(&mut v, 501, |x, y, o| *o += y * 501 + x);
        assert!(v.iter().enumerate().all(|(i, x)| *x == i));
        assert_eq!(jobs(5, |i| i * i), [0, 1, 4, 9, 16]);
    }

    #[test]
    fn columns_hands_over_every_column_once() {
        for (w, h) in [(1, 9), (16, 4), (37, 300), (200, 100)] {
            let mut v: Vec<usize> = (0..w * h).collect();
            columns(&mut v, w, |lines| {
                for line in lines.chunks_exact_mut(h) {
                    assert!(line.windows(2).all(|p| p[1] == p[0] + w), "one column, top to bottom");
                    line.iter_mut().for_each(|x| *x += 1);
                }
            });
            assert!(v.iter().enumerate().all(|(i, x)| *x == i + 1), "{w} x {h}");
        }
    }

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
