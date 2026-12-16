//! Test helpers shared by the effect crates: a synthetic test card and golden-image checks.
//!
//! ## Golden images
//!
//! A golden test renders an effect on the test card with fixed settings and compares the result
//! with a reference pinned in the source. EffectCraft's own golden tests pin exact hashes of the
//! `f32` bits, which only hold on one platform (`sin`, `exp`, `powf` round differently on other
//! math libraries). These are written to pass on Windows, macOS, Linux and inside the
//! WebAssembly sandbox alike:
//!
//! * the frame is reduced to a **summary**: the average of each 4 × 4 block, per channel,
//!   quantised to 8 bits on a fixed scale ([`summary`]);
//! * the summary is pinned as hex text, and a value may differ by [`TOLERANCE`] steps.
//!
//! That still catches any visible change (a different blur size, a broken threshold, a shifted
//! channel) while tolerating last-bit rounding differences.
//!
//! To re-pin after an intended change, run `MAJESTIC_GOLDEN_PRINT=1 cargo test` (PowerShell:
//! `$env:MAJESTIC_GOLDEN_PRINT=1; cargo test`) and paste the printed table over the old one.

use crate::{Image, Px};

/// Test card size.
pub const W: usize = 48;
pub const H: usize = 32;
/// Block size of the summary.
pub const BLOCK: usize = 4;
/// Allowed difference per summary value, in 8-bit steps.
pub const TOLERANCE: u8 = 2;

/// The test card: a dim blue-to-purple ramp, a bright white disc (top left), a saturated red
/// square, a green bar, a half-transparent band and a transparent right edge. With `hdr` the
/// disc's core is 4× over-range, as a light source is in a 32 bpc project.
pub fn test_card(hdr: bool) -> Image {
    let mut img = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
            let mut c = [0.05 + 0.15 * u, 0.04, 0.12 + 0.2 * v];
            let mut a = 1.0f32;
            let (dx, dy) = (x as f32 + 0.5 - 12.0, y as f32 + 0.5 - 10.0);
            let d2 = dx * dx + dy * dy;
            if d2 < 25.0 {
                let core = if hdr && d2 < 6.0 { 4.0 } else { 1.0 };
                c = [core; 3];
            } else if (28..36).contains(&x) && (6..14).contains(&y) {
                c = [1.0, 0.1, 0.05];
            } else if (6..30).contains(&x) && (22..25).contains(&y) {
                c = [0.2, 0.95, 0.3];
            }
            if (26..29).contains(&y) {
                a = 0.5;
            }
            if x >= 42 {
                a = 0.0;
            }
            let p: Px = [c[0] * a, c[1] * a, c[2] * a, a];
            if let Some(slot) = img.data.get_mut(y * W + x) {
                *slot = p;
            }
        }
    }
    img
}

/// The block-averaged, 8-bit summary of `img`, with `max` mapped to 255 (1.0 for ordinary
/// frames, larger for over-range ones). Channels are R, G, B, A per block, blocks row by row.
pub fn summary(img: &Image, max: f32) -> Vec<u8> {
    let (bw, bh) = (img.width / BLOCK, img.height / BLOCK);
    let mut out = Vec::with_capacity(bw * bh * 4);
    for by in 0..bh {
        for bx in 0..bw {
            let mut acc = [0.0f64; 4];
            for y in 0..BLOCK {
                for x in 0..BLOCK {
                    let p = img.get((bx * BLOCK + x) as isize, (by * BLOCK + y) as isize);
                    for c in 0..4 {
                        acc[c] += p[c] as f64;
                    }
                }
            }
            for a in acc {
                let v = a / (BLOCK * BLOCK) as f64 / max as f64;
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    out
}

/// `bytes` as lowercase hex.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hex text back to bytes (`None` when malformed).
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect()
}

/// Compare golden cases. `got` are `(case name, summary)` pairs, `pinned` the `(case name, hex)`
/// table from the source. With `MAJESTIC_GOLDEN_PRINT` set, print a table to paste and pass.
/// Returns the problems found (empty = pass).
pub fn check_golden(got: &[(&str, Vec<u8>)], pinned: &[(&str, &str)]) -> Vec<String> {
    if std::env::var_os("MAJESTIC_GOLDEN_PRINT").is_some() {
        println!("const GOLDEN: &[(&str, &str)] = &[");
        for (name, s) in got {
            println!("    (\"{name}\", \"{}\"),", to_hex(s));
        }
        println!("];");
        return vec![];
    }
    let mut problems = vec![];
    for (name, s) in got {
        let Some((_, hex)) = pinned.iter().find(|(n, _)| n == name) else {
            problems.push(format!(
                "{name}: no pinned summary (run with MAJESTIC_GOLDEN_PRINT=1 and paste the table)"
            ));
            continue;
        };
        let Some(want) = from_hex(hex) else {
            problems.push(format!("{name}: malformed pinned hex"));
            continue;
        };
        if want.len() != s.len() {
            problems.push(format!(
                "{name}: summary has {} values, pinned {}",
                s.len(),
                want.len()
            ));
            continue;
        }
        let worst = s
            .iter()
            .zip(&want)
            .enumerate()
            .map(|(i, (a, b))| (a.abs_diff(*b), i))
            .max();
        if let Some((d, i)) = worst
            && d > TOLERANCE
        {
            let block = i / 4;
            let ch = ["R", "G", "B", "A"][i % 4];
            let (bw, _) = (W / BLOCK, H / BLOCK);
            problems.push(format!(
                "{name}: block ({}, {}) channel {ch} is {} but was pinned at {} (tolerance {TOLERANCE})",
                block % bw,
                block / bw,
                s[i],
                want[i]
            ));
        }
    }
    problems
}

/// Largest absolute difference between two images of the same size (∞ when sizes differ).
pub fn max_diff(a: &Image, b: &Image) -> f32 {
    if a.width != b.width || a.height != b.height {
        return f32::INFINITY;
    }
    a.data
        .iter()
        .zip(&b.data)
        .flat_map(|(p, q)| (0..4).map(move |c| (p[c] - q[c]).abs()))
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_round_trips_through_hex_and_tolerates_small_changes() {
        let card = test_card(false);
        let s = summary(&card, 1.0);
        assert_eq!(s.len(), (W / BLOCK) * (H / BLOCK) * 4);
        let hex = to_hex(&s);
        assert_eq!(from_hex(&hex).as_deref(), Some(&s[..]));
        let pinned = [("card", hex.as_str())];
        assert!(check_golden(&[("card", s.clone())], &pinned).is_empty());
        let mut nudged = s.clone();
        nudged[3] = nudged[3].saturating_sub(TOLERANCE);
        assert!(check_golden(&[("card", nudged)], &pinned).is_empty());
        let mut broken = s;
        broken[10] = broken[10].wrapping_add(40);
        assert_eq!(check_golden(&[("card", broken)], &pinned).len(), 1);
    }
}
