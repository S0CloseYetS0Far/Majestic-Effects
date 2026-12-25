//! Reuses image-sized memory from one pass and one frame to the next.
//!
//! An effect takes several full-frame buffers (33 MB each at 1080p). Windows hands out such
//! blocks as fresh pages and zeroes each 4 KB page the first time it is touched, which took
//! longer than most passes over the pixels. This allocator keeps freed blocks of 1 MB and more
//! (up to [`KEEP`] bytes in all) and gives them out again. Smaller ones go straight to the
//! system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Blocks from this size are kept.
const LARGE: usize = 1 << 20;
/// Sizes are rounded up to this, so nearly equal ones can share a block.
const STEP: usize = 1 << 18;
/// The most memory kept free for reuse.
const KEEP: usize = 512 << 20;
const SLOTS: usize = 64;

/// The free blocks, oldest first: address and rounded size.
struct Free {
    blocks: [(usize, usize); SLOTS],
    n: usize,
    bytes: usize,
}

static FREE: Mutex<Free> = Mutex::new(Free { blocks: [(0, 0); SLOTS], n: 0, bytes: 0 });

/// Bytes in large blocks handed out now, and the most since [`start_peak`].
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn hand_out(size: usize) {
    let now = HELD.fetch_add(size, Ordering::Relaxed) + size;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

/// Forgets the peak; returns the bytes held now.
pub fn start_peak() -> usize {
    let now = HELD.load(Ordering::Relaxed);
    PEAK.store(now, Ordering::Relaxed);
    now
}

pub fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}

pub struct Reuse;

/// The layout a large block is really made with.
fn rounded(l: Layout) -> Option<Layout> {
    if l.size() < LARGE || l.align() > 64 {
        return None;
    }
    Layout::from_size_align(l.size().checked_next_multiple_of(STEP)?, 64).ok()
}

impl Free {
    fn remove(&mut self, i: usize) -> (usize, usize) {
        let b = self.blocks[i];
        self.blocks.copy_within(i + 1..self.n, i);
        self.n -= 1;
        self.bytes -= b.1;
        b
    }
}

/// A free block of exactly `size` bytes, the most recently used first (still in the cache).
fn take(size: usize) -> Option<*mut u8> {
    let mut f = FREE.lock().unwrap_or_else(|e| e.into_inner());
    let i = (0..f.n).rev().find(|i| f.blocks[*i].1 == size)?;
    Some(f.remove(i).0 as *mut u8)
}

// SAFETY: every block comes from `System`. A large one is always made, and finally freed, with
// `rounded(layout)`, which depends on the caller's layout alone, so both sides agree on it. A
// block is either on the free list or handed out, never both (the list is behind a mutex).
unsafe impl GlobalAlloc for Reuse {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        match rounded(l) {
            Some(r) => {
                hand_out(r.size());
                take(r.size()).unwrap_or_else(|| unsafe { System.alloc(r) })
            }
            None => unsafe { System.alloc(l) },
        }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        match rounded(l) {
            Some(r) => match { hand_out(r.size()); take(r.size()) } {
                Some(p) => {
                    // SAFETY: the block is at least `l.size()` bytes long, was written before
                    // (it is a reused one) and belongs to nobody else.
                    let block = unsafe { std::slice::from_raw_parts_mut(p, l.size()) };
                    if majestic_core::par::in_pool() {
                        // A pool thread that waits may pick up other work: keep it simple there.
                        block.fill(0);
                    } else {
                        majestic_core::par::rows(block, 1, |_, band| band.fill(0));
                    }
                    p
                }
                None => unsafe { System.alloc_zeroed(r) },
            },
            None => unsafe { System.alloc_zeroed(l) },
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let Some(r) = rounded(l) else {
            unsafe { System.dealloc(p, l) };
            return;
        };
        HELD.fetch_sub(r.size(), Ordering::Relaxed);
        if r.size() > KEEP {
            unsafe { System.dealloc(p, r) };
            return;
        }
        // Make room by giving the oldest blocks back, outside the lock.
        loop {
            let old = {
                let mut f = FREE.lock().unwrap_or_else(|e| e.into_inner());
                if f.n < SLOTS && f.bytes + r.size() <= KEEP {
                    let n = f.n;
                    f.blocks[n] = (p as usize, r.size());
                    f.n += 1;
                    f.bytes += r.size();
                    return;
                }
                f.remove(0)
            };
            // SAFETY: made with this size and alignment (see `rounded`).
            unsafe { System.dealloc(old.0 as *mut u8, Layout::from_size_align_unchecked(old.1, 64)) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reused_blocks_come_back_zeroed_and_grow_keeps_the_contents() {
        for n in [1usize << 20, (1 << 20) + 5, 3 << 20] {
            let mut v = vec![7u8; n];
            v.extend_from_slice(&[9u8; 1 << 20]);
            assert!(v[..n].iter().all(|b| *b == 7) && v[n..].iter().all(|b| *b == 9));
            drop(v);
            assert!(vec![0u8; n].iter().all(|b| *b == 0));
        }
    }
}
