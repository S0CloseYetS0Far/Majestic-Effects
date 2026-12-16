//! Reusing optical-flow work from one render to the next (native helper).
//!
//! The effects that track motion compute the same things again and again. At 50 % speed
//! M_FlowRetime shows two output frames between each pair of source frames, at 25 % four, and
//! each one needed the feature pyramids of both source frames and the vectors both ways (about
//! a hundred milliseconds at 1080p). M_FlowMotionBlur's next frame needs the pyramids of two of
//! the three frames the current one used. So results are kept here and looked up by what they
//! were made from:
//!
//! * a **pyramid** by a 64-bit hash of its frame's pixels (and size): any change to the source
//!   (an edit, another frame, another resolution) gives other pixels, so another key, and the
//!   pyramid is built again; nothing can be reused by mistake when the picture changed;
//! * a **flow** by the keys of its two pyramids and every setting that shapes it.
//!
//! The hash reads every pixel (the bits of all four channels), in bands of rows on every core:
//! about a millisecond at 1080p, against the tens a pyramid or a flow costs. A collision of two
//! different frames needs two 64-bit hashes to agree, about 1 in 2⁶⁴ per pair.
//!
//! Memory is bounded: pyramids may hold [`PYRAMID_BYTES`] and flows [`FLOW_BYTES`]; the least
//! recently used entries go first (a 1080p pyramid is about 11 MB, a flow 17 MB; at 4K four
//! times that). The WebAssembly plug-ins don't use this (they have no threads and their own
//! memory limit): on `wasm32` nothing is kept and the functions only compute.

use std::sync::{Arc, Mutex};

use crate::Px;
use crate::flow::{Flow, Pyramid, Settings};

/// Most bytes of pyramids kept.
pub const PYRAMID_BYTES: usize = 192 << 20;
/// Most bytes of flows kept.
pub const FLOW_BYTES: usize = 320 << 20;

/// A frame's feature pyramid and the key of the pixels it was built from.
#[derive(Clone)]
pub struct Keyed {
    pub key: u64,
    pub pyramid: Arc<Pyramid>,
}

/// Least-recently-used entries under a byte budget.
struct Lru<K, V> {
    budget: usize,
    tick: u64,
    items: Vec<(K, Arc<V>, usize, u64)>,
}

impl<K: PartialEq + Copy, V> Lru<K, V> {
    const fn new(budget: usize) -> Lru<K, V> {
        Lru {
            budget,
            tick: 0,
            items: Vec::new(),
        }
    }

    fn get(&mut self, key: K) -> Option<Arc<V>> {
        self.tick += 1;
        let tick = self.tick;
        self.items.iter_mut().find(|e| e.0 == key).map(|e| {
            e.3 = tick;
            e.1.clone()
        })
    }

    fn put(&mut self, key: K, value: Arc<V>, bytes: usize) {
        if bytes > self.budget {
            return;
        }
        self.tick += 1;
        self.items.retain(|e| e.0 != key);
        let mut total: usize = self.items.iter().map(|e| e.2).sum::<usize>() + bytes;
        while total > self.budget {
            let Some(oldest) = self
                .items
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.3)
                .map(|(i, _)| i)
            else {
                break;
            };
            total -= self.items.swap_remove(oldest).2;
        }
        self.items.push((key, value, bytes, self.tick));
    }
}

type FlowKey = (u64, u64, usize, usize, usize, u32);

static PYRAMIDS: Mutex<Lru<u64, Pyramid>> = Mutex::new(Lru::new(PYRAMID_BYTES));
static FLOWS: Mutex<Lru<FlowKey, Flow>> = Mutex::new(Lru::new(FLOW_BYTES));

const K1: u64 = 0x9E37_79B9_7F4A_7C15;
const K2: u64 = 0xC2B2_AE3D_27D4_EB4F;

fn mix(h: u64) -> u64 {
    let h = (h ^ (h >> 33)).wrapping_mul(K2);
    h ^ (h >> 29)
}

fn hash_band(px: &[Px], seed: u64) -> u64 {
    let mut h = seed ^ K1;
    for p in px {
        let lo = u64::from(p[0].to_bits()) | (u64::from(p[1].to_bits()) << 32);
        let hi = u64::from(p[2].to_bits()) | (u64::from(p[3].to_bits()) << 32);
        h = (h.rotate_left(23) ^ lo).wrapping_mul(K1);
        h = (h.rotate_left(23) ^ hi).wrapping_mul(K2);
    }
    mix(h)
}

/// A 64-bit key of a `width × height` frame's pixels (every bit of every channel).
pub fn content_key(px: &[Px], width: usize, height: usize) -> u64 {
    let n = crate::par::threads().max(1);
    let per = px.len().div_ceil(n).max(64 * 1024);
    let bands: Vec<u64> = if n <= 1 || px.len() <= per {
        vec![hash_band(px, 0)]
    } else {
        #[cfg(target_arch = "wasm32")]
        {
            vec![hash_band(px, 0)]
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::thread::scope(|s| {
                let handles: Vec<_> = px
                    .chunks(per)
                    .enumerate()
                    .map(|(i, c)| s.spawn(move || hash_band(c, i as u64)))
                    .collect();
                handles.into_iter().map(|t| t.join().unwrap_or(0)).collect()
            })
        }
    };
    let mut h = mix((width as u64).wrapping_mul(K1) ^ (height as u64) ^ (px.len() as u64).rotate_left(17));
    for b in bands {
        h = mix(h.rotate_left(29) ^ b);
    }
    h
}

/// Whether results are kept between calls (not in the WebAssembly plug-ins).
const KEEP: bool = !cfg!(target_arch = "wasm32");

/// The feature pyramid of a frame, from the cache when the same pixels were seen before.
pub fn pyramid(px: &[Px], width: usize, height: usize) -> Keyed {
    if !KEEP {
        return Keyed {
            key: 0,
            pyramid: Arc::new(Pyramid::new(px, width, height)),
        };
    }
    let key = content_key(px, width, height);
    if let Some(p) = PYRAMIDS.lock().ok().and_then(|mut c| c.get(key)) {
        return Keyed { key, pyramid: p };
    }
    let p = Arc::new(Pyramid::new(px, width, height));
    if let Ok(mut c) = PYRAMIDS.lock() {
        c.put(key, p.clone(), p.bytes());
    }
    Keyed { key, pyramid: p }
}

/// The motion from frame `a` to frame `b` with settings `s`, from the cache when it was worked
/// out before for the same two pictures and settings.
pub fn flow(a: &Keyed, b: &Keyed, s: &Settings) -> Arc<Flow> {
    if !KEEP {
        return Arc::new(a.pyramid.flow_to(&b.pyramid, s));
    }
    let key = (a.key, b.key, s.detail, s.window, s.iterations, s.limit.to_bits());
    if let Some(f) = FLOWS.lock().ok().and_then(|mut c| c.get(key)) {
        return f;
    }
    let f = Arc::new(a.pyramid.flow_to(&b.pyramid, s));
    if let Ok(mut c) = FLOWS.lock() {
        c.put(key, f.clone(), f.d.len() * std::mem::size_of::<[f32; 2]>());
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: usize, h: usize, shift: f32) -> Vec<Px> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 - shift, (i / w) as f32);
                let s = 0.5 + 0.2 * (0.3 * x + 0.2 * y).sin() + 0.1 * (0.17 * x - 0.4 * y).cos();
                [s, s * 0.7, 1.0 - s, 1.0]
            })
            .collect()
    }

    #[test]
    fn keys_follow_every_pixel_and_the_size() {
        let a = picture(300, 200, 0.0);
        let k = content_key(&a, 300, 200);
        assert_eq!(k, content_key(&a.clone(), 300, 200), "same pixels, same key");
        let mut b = a.clone();
        b[123 * 300 + 77][2] += 1e-6;
        assert_ne!(k, content_key(&b, 300, 200), "one channel of one pixel changed");
        assert_ne!(k, content_key(&a, 200, 300), "another shape");
    }

    #[test]
    fn cached_results_equal_fresh_ones_and_are_shared() {
        let (w, h) = (160, 90);
        let (a, b) = (picture(w, h, 0.0), picture(w, h, 3.0));
        let s = Settings::default();
        let (pa, pb) = (pyramid(&a, w, h), pyramid(&b, w, h));
        let f = flow(&pa, &pb, &s);
        let fresh = Pyramid::new(&a, w, h).flow_to(&Pyramid::new(&b, w, h), &s);
        assert_eq!(*f, fresh);
        // Asked again: the same objects, not new work.
        assert!(Arc::ptr_eq(&pa.pyramid, &pyramid(&a, w, h).pyramid));
        assert!(Arc::ptr_eq(&f, &flow(&pa, &pb, &s)));
        // Other settings: another flow.
        let s2 = Settings { window: 5, ..s };
        assert!(!Arc::ptr_eq(&f, &flow(&pa, &pb, &s2)));
    }

    #[test]
    fn the_budget_drops_the_least_recently_used() {
        let mut c: Lru<u32, u8> = Lru::new(100);
        c.put(1, Arc::new(1), 40);
        c.put(2, Arc::new(2), 40);
        assert!(c.get(1).is_some()); // 1 is now newer than 2
        c.put(3, Arc::new(3), 40);
        assert!(c.get(2).is_none(), "the oldest went");
        assert!(c.get(1).is_some() && c.get(3).is_some());
        c.put(4, Arc::new(4), 1000);
        assert!(c.get(4).is_none(), "larger than the budget: not kept");
    }
}
