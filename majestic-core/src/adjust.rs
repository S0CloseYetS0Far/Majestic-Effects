//! What every warp offers around its own displacement: amounts per axis and per colour, a turn
//! of the warp's direction, and a transform of the picture that is read. All neutral by
//! default, and then nothing here runs.

use crate::params::{ParamDef, Params, angle, slider};
use crate::sample::{Edge, Padded, Wrap};
use crate::Px;

pub const ADJUST: &[ParamDef] = &[
    slider("amountX", "Amount X %", 100.0, -1000.0, 1000.0, 0.0, 200.0, 0),
    slider("amountY", "Amount Y %", 100.0, -1000.0, 1000.0, 0.0, 200.0, 0),
    slider("redAmount", "Red Amount %", 100.0, -1000.0, 1000.0, 0.0, 200.0, 0),
    slider("greenAmount", "Green Amount %", 100.0, -1000.0, 1000.0, 0.0, 200.0, 0),
    slider("blueAmount", "Blue Amount %", 100.0, -1000.0, 1000.0, 0.0, 200.0, 0),
    angle("warpAngle", "Rotate Warp Direction", 0.0),
    slider("picZoom", "Picture Zoom %", 100.0, 1.0, 10_000.0, 25.0, 400.0, 1),
    angle("picRotate", "Picture Rotate", 0.0),
    slider("picShiftX", "Picture Shift X", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
    slider("picShiftY", "Picture Shift Y", 0.0, -100_000.0, 100_000.0, -1000.0, 1000.0, 1),
];

#[derive(Clone, Copy, Debug)]
pub struct Adjust {
    axis: [f32; 2],
    /// Displacement factor of red, green and blue.
    pub rgb: [f32; 3],
    turn: [f32; 2],
    zoom: f32,
    rot: [f32; 2],
    shift: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    wrap: Wrap,
}

impl Adjust {
    /// `edges`: the effect's edge popup (Transparent, Repeat Edge Pixels, Tile, Reflect).
    pub fn new(p: &Params, w: usize, h: usize, scale: f64, edges: usize) -> Adjust {
        let f = |id: &str, fb: f64, lo: f64, hi: f64| {
            let v = p.f(id);
            (if v.is_finite() { v.clamp(lo, hi) } else { fb }) as f32
        };
        let pct = |id: &str| f(id, 100.0, -1000.0, 1000.0) / 100.0;
        let dir = |id: &str| {
            let (s, c) = (f(id, 0.0, -1e7, 1e7)).to_radians().sin_cos();
            [s, c]
        };
        let sc = if scale.is_finite() && scale > 0.0 { scale as f32 } else { 1.0 };
        Adjust {
            axis: [pct("amountX"), pct("amountY")],
            rgb: [pct("redAmount"), pct("greenAmount"), pct("blueAmount")],
            turn: dir("warpAngle"),
            zoom: f("picZoom", 100.0, 1.0, 10_000.0) / 100.0,
            rot: dir("picRotate"),
            shift: [f("picShiftX", 0.0, -1e5, 1e5) * sc, f("picShiftY", 0.0, -1e5, 1e5) * sc],
            centre: [w as f32 / 2.0, h as f32 / 2.0],
            size: [w as f32, h as f32],
            wrap: match edges {
                2 => Wrap::Tile,
                3 => Wrap::Reflect,
                _ => Wrap::No,
            },
        }
    }

    pub fn edge(edges: usize) -> Edge {
        if edges == 0 { Edge::Transparent } else { Edge::Repeat }
    }

    /// Whether the displacement or the picture transform is changed at all.
    pub fn plain(&self) -> bool {
        self.axis == [1.0, 1.0] && self.rgb == [1.0; 3] && self.turn == [0.0, 1.0] && !self.moves_picture()
    }

    /// Whether the picture transform is set.
    pub fn moves_picture(&self) -> bool {
        !(self.zoom == 1.0 && self.rot == [0.0, 1.0] && self.shift == [0.0, 0.0])
    }

    pub fn splits(&self) -> bool {
        self.rgb != [1.0; 3]
    }

    /// The read point for a warp that takes output point `p` to `p + d`, with `d` scaled by `k`.
    #[inline(always)]
    pub fn point(&self, p: [f32; 2], d: [f32; 2], k: f32) -> [f32; 2] {
        let (x, y) = (d[0] * self.axis[0] * k, d[1] * self.axis[1] * k);
        let [s, c] = self.turn;
        self.picture([p[0] + x * c - y * s, p[1] + x * s + y * c])
    }

    /// The picture transform and the wrap, on a read point.
    #[inline(always)]
    pub fn picture(&self, q: [f32; 2]) -> [f32; 2] {
        let [s, c] = self.rot;
        let (x, y) = (q[0] - self.centre[0] - self.shift[0], q[1] - self.centre[1] - self.shift[1]);
        let q = [self.centre[0] + (x * c + y * s) / self.zoom, self.centre[1] + (-x * s + y * c) / self.zoom];
        self.fold(q)
    }

    #[inline(always)]
    pub fn fold(&self, q: [f32; 2]) -> [f32; 2] {
        // Most points are inside the picture already.
        [0, 1].map(|i| {
            if q[i] >= 0.0 && q[i] <= self.size[i] { q[i] } else { self.wrap.fold(q[i], self.size[i]) }
        })
    }

    /// The pixel for output point `p` displaced by `d`, the colours each by their own amount
    /// (times `spread`).
    #[inline(always)]
    pub fn sample(&self, src: &Padded, p: [f32; 2], d: [f32; 2], spread: [f32; 3]) -> Px {
        if !self.splits() && spread == [1.0; 3] {
            let q = self.point(p, d, self.rgb[0]);
            return src.at(q[0], q[1]);
        }
        let [r, g, b] = [0, 1, 2].map(|c| {
            let q = self.point(p, d, self.rgb[c] * spread[c]);
            src.at(q[0], q[1])
        });
        [r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0]
    }
}
