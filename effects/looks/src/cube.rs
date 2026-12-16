//! `.cube` look-up tables (the public Adobe / IRIDAS "Cube LUT Specification 1.0" text
//! format), read from a file path and applied with tetrahedral interpolation.
//!
//! A file holds `LUT_3D_SIZE N` (a cube of `N³` output colours, red changing fastest, then
//! green, then blue) or `LUT_1D_SIZE N` (one curve of `N` entries per channel), optional
//! `DOMAIN_MIN` / `DOMAIN_MAX` (the input range, default 0–1; Resolve's `LUT_3D_INPUT_RANGE`
//! / `LUT_1D_INPUT_RANGE lo hi` too), `TITLE`, `#` comments and the data lines. Anything
//! unexpected makes the file invalid rather than guessed at.
//!
//! **Tetrahedral interpolation.** The input point lies in one cell of the lattice; its corner
//! offsets `(fr, fg, fb)` are sorted, which picks one of the six tetrahedra the cell is cut
//! into along its main diagonal, and the output is the weighted sum of that tetrahedron's four
//! corners. It is exact on the lattice, continuous across cells, and keeps greys grey for a
//! neutral LUT (unlike trilinear, which smears along off-diagonal edges).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// The largest cube read (128³ = 2 M colours, 24 MB).
pub const MAX_3D: usize = 128;
/// The longest 1D table read.
pub const MAX_1D: usize = 65_536;
/// The largest file read.
const MAX_BYTES: u64 = 256 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Lut {
    D3 {
        n: usize,
        data: Vec<[f32; 3]>,
        min: [f32; 3],
        max: [f32; 3],
    },
    D1 {
        n: usize,
        data: Vec<[f32; 3]>,
        min: [f32; 3],
        max: [f32; 3],
    },
}

fn nums(rest: &str) -> Option<Vec<f32>> {
    rest.split_whitespace()
        .map(|t| t.parse::<f32>().ok().filter(|v| v.is_finite()))
        .collect()
}

/// Parse the text of a `.cube` file.
pub fn parse(text: &str) -> Result<Lut, &'static str> {
    let (mut n3, mut n1) = (0usize, 0usize);
    let (mut min, mut max) = ([0.0f32; 3], [1.0f32; 3]);
    let mut data: Vec<[f32; 3]> = vec![];
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match key {
            "TITLE" => {}
            "LUT_3D_SIZE" => {
                n3 = rest.trim().parse().map_err(|_| "bad LUT_3D_SIZE")?;
                if !(2..=MAX_3D).contains(&n3) {
                    return Err("the 3D LUT is too large or too small (2 to 128)");
                }
            }
            "LUT_1D_SIZE" => {
                n1 = rest.trim().parse().map_err(|_| "bad LUT_1D_SIZE")?;
                if !(2..=MAX_1D).contains(&n1) {
                    return Err("the 1D LUT is too large or too small");
                }
            }
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                let v = nums(rest).filter(|v| v.len() == 3).ok_or("bad DOMAIN line")?;
                let t = if key == "DOMAIN_MIN" { &mut min } else { &mut max };
                *t = [v[0], v[1], v[2]];
            }
            "LUT_3D_INPUT_RANGE" | "LUT_1D_INPUT_RANGE" => {
                let v = nums(rest).filter(|v| v.len() == 2).ok_or("bad INPUT_RANGE line")?;
                min = [v[0]; 3];
                max = [v[1]; 3];
            }
            _ => {
                let v = nums(line).filter(|v| v.len() == 3).ok_or("a line isn't three numbers")?;
                data.push([v[0], v[1], v[2]]);
                let cap = MAX_3D * MAX_3D * MAX_3D + MAX_1D;
                if data.len() > cap {
                    return Err("too many entries");
                }
            }
        }
    }
    if (0..3).any(|i| max[i] <= min[i]) {
        return Err("DOMAIN_MAX must be above DOMAIN_MIN");
    }
    match (n3, n1) {
        (0, 0) => Err("no LUT_3D_SIZE or LUT_1D_SIZE"),
        (n, 0) if data.len() == n * n * n => Ok(Lut::D3 { n, data, min, max }),
        (0, n) if data.len() == n => Ok(Lut::D1 { n, data, min, max }),
        (n, 0) if n > 0 => Err("the number of entries doesn't match LUT_3D_SIZE"),
        (0, _) => Err("the number of entries doesn't match LUT_1D_SIZE"),
        _ => Err("both a 1D and a 3D size"),
    }
}

impl Lut {
    /// The output for input colour `c`. Inputs outside the domain are clamped to it.
    #[inline]
    pub fn at(&self, c: [f32; 3]) -> [f32; 3] {
        match self {
            Lut::D1 { n, data, min, max } => {
                let mut out = [0.0f32; 3];
                for ch in 0..3 {
                    let x = ((c[ch] - min[ch]) / (max[ch] - min[ch])).clamp(0.0, 1.0) * (*n - 1) as f32;
                    let i = (x as usize).min(n - 2);
                    let t = x - i as f32;
                    let (a, b) = (data[i][ch], data[i + 1][ch]);
                    out[ch] = a + (b - a) * t;
                }
                out
            }
            Lut::D3 { n, data, min, max } => {
                let n = *n;
                let s = (n - 1) as f32;
                let p = |ch: usize| ((c[ch] - min[ch]) / (max[ch] - min[ch])).clamp(0.0, 1.0) * s;
                let (x, y, z) = (p(0), p(1), p(2));
                let (i, j, k) = (
                    (x as usize).min(n - 2),
                    (y as usize).min(n - 2),
                    (z as usize).min(n - 2),
                );
                let (fr, fg, fb) = (x - i as f32, y - j as f32, z - k as f32);
                let at = |di: usize, dj: usize, dk: usize| data[(i + di) + (j + dj) * n + (k + dk) * n * n];
                let c000 = at(0, 0, 0);
                let c111 = at(1, 1, 1);
                // The tetrahedron of the sorted offsets: walk from c000 to c111 along the axes
                // in decreasing order of their offsets.
                let (w, c1, c2) = if fr >= fg {
                    if fg >= fb {
                        ([1.0 - fr, fr - fg, fg - fb, fb], at(1, 0, 0), at(1, 1, 0))
                    } else if fr >= fb {
                        ([1.0 - fr, fr - fb, fb - fg, fg], at(1, 0, 0), at(1, 0, 1))
                    } else {
                        ([1.0 - fb, fb - fr, fr - fg, fg], at(0, 0, 1), at(1, 0, 1))
                    }
                } else if fb >= fg {
                    ([1.0 - fb, fb - fg, fg - fr, fr], at(0, 0, 1), at(0, 1, 1))
                } else if fb >= fr {
                    ([1.0 - fg, fg - fb, fb - fr, fr], at(0, 1, 0), at(0, 1, 1))
                } else {
                    ([1.0 - fg, fg - fr, fr - fb, fb], at(0, 1, 0), at(1, 1, 0))
                };
                let mut out = [0.0f32; 3];
                for ch in 0..3 {
                    out[ch] = w[0] * c000[ch] + w[1] * c1[ch] + w[2] * c2[ch] + w[3] * c111[ch];
                }
                out
            }
        }
    }
}

/// The path typed in the effect, with surrounding quotes and spaces removed (a path pasted
/// from Explorer's "Copy as path" comes in quotes).
pub fn clean_path(s: &str) -> String {
    s.trim().trim_matches('"').trim().to_string()
}

type Entry = (PathBuf, u64, Option<SystemTime>, Arc<Lut>);

/// The last few LUTs read, by path, size and modification time (a file saved again is read
/// again).
static CACHE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
const CACHED: usize = 4;

/// The LUT at `path`, read and parsed once and then kept while the file doesn't change.
pub fn load(path: &str) -> Result<Arc<Lut>, &'static str> {
    let p = PathBuf::from(clean_path(path));
    if p.as_os_str().is_empty() {
        return Err("M_Looks: LUT is on but has no .cube file: paste the file's path into LUT: .cube File");
    }
    let meta = std::fs::metadata(&p).map_err(|_| "M_Looks: the LUT file isn't there: check the path in LUT: .cube File")?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("M_Looks: the LUT path isn't a .cube file (or it is over 256 MB)");
    }
    let (len, modified) = (meta.len(), meta.modified().ok());
    if let Ok(c) = CACHE.lock()
        && let Some(e) = c.iter().find(|e| e.0 == p && e.1 == len && e.2 == modified)
    {
        return Ok(e.3.clone());
    }
    let text = std::fs::read_to_string(&p).map_err(|_| "M_Looks: the LUT file can't be read")?;
    let lut = Arc::new(parse(&text).map_err(|_| "M_Looks: the LUT file isn't a valid .cube LUT")?);
    if let Ok(mut c) = CACHE.lock() {
        c.retain(|e| e.0 != p);
        if c.len() >= CACHED {
            c.remove(0);
        }
        c.push((p, len, modified, lut.clone()));
    }
    Ok(lut)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An identity cube of size n as .cube text, with each output passed through `f`.
    pub fn cube_text(n: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> String {
        let mut s = format!("TITLE \"test\"\n# a comment\nLUT_3D_SIZE {n}\n");
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    let s0 = (n - 1) as f32;
                    let o = f([r as f32 / s0, g as f32 / s0, b as f32 / s0]);
                    s.push_str(&format!("{} {} {}\n", o[0], o[1], o[2]));
                }
            }
        }
        s
    }

    #[test]
    fn an_identity_cube_changes_nothing() {
        let lut = parse(&cube_text(17, |c| c)).unwrap();
        for c in [[0.0, 0.0, 0.0], [0.3, 0.6, 0.9], [1.0, 0.5, 0.25], [0.123, 0.987, 0.5]] {
            let o = lut.at(c);
            for i in 0..3 {
                assert!((o[i] - c[i]).abs() < 1e-5, "{c:?} -> {o:?}");
            }
        }
    }

    #[test]
    fn a_linear_transform_is_reproduced_between_the_lattice_points() {
        // Tetrahedral interpolation is exact for any affine map of the colour.
        let f = |c: [f32; 3]| [0.8 * c[0] + 0.1 * c[2], 0.2 + 0.7 * c[1], 1.0 - c[2]];
        let lut = parse(&cube_text(5, f)).unwrap();
        for c in [[0.13, 0.77, 0.41], [0.9, 0.1, 0.55], [0.5, 0.5, 0.5]] {
            let (o, w) = (lut.at(c), f(c));
            for i in 0..3 {
                assert!((o[i] - w[i]).abs() < 1e-5, "{c:?}: {o:?} vs {w:?}");
            }
        }
        // Outside the domain: clamped to its edge.
        assert_eq!(lut.at([-1.0, 2.0, 0.0]), lut.at([0.0, 1.0, 0.0]));
    }

    #[test]
    fn one_d_tables_and_domains_are_read() {
        let lut = parse("LUT_1D_SIZE 3\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 2 2 2\n0 0 0\n0.5 0.25 1\n1 1 1\n").unwrap();
        let o = lut.at([1.0, 1.0, 0.5]);
        assert!((o[0] - 0.5).abs() < 1e-6 && (o[1] - 0.25).abs() < 1e-6 && (o[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn broken_files_are_refused_not_guessed() {
        assert!(parse("").is_err());
        assert!(parse("LUT_3D_SIZE 2\n0 0 0\n").is_err(), "too few entries");
        assert!(parse("LUT_3D_SIZE 2\n0 0 zero\n").is_err());
        assert!(parse("LUT_3D_SIZE 4000\n").is_err(), "too large");
        assert!(parse("LUT_1D_SIZE 2\nDOMAIN_MIN 1 1 1\nDOMAIN_MAX 0 0 0\n0 0 0\n1 1 1\n").is_err());
    }

    #[test]
    fn files_are_loaded_once_and_paths_cleaned() {
        let dir = std::env::temp_dir().join(format!("majestic-looks-cube-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("id.cube");
        std::fs::write(&p, cube_text(3, |c| c)).unwrap();
        let quoted = format!("  \"{}\" ", p.display());
        let a = load(&quoted).unwrap();
        let b = load(&p.display().to_string()).unwrap();
        assert!(Arc::ptr_eq(&a, &b), "the second load comes from the cache");
        assert!(load("").is_err());
        assert!(load(&dir.join("missing.cube").display().to_string()).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
