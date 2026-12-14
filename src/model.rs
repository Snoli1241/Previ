//! The document as the user edits it: an ordered list of pages (from any number of source
//! files, or blank) with Previ's own marks on top. Coordinates are page points, origin top-left.

pub type Rgba = [u8; 4];

/// Text layout constants shared by the on-screen editor and the exporter so they match.
pub const TEXT_PAD: f32 = 2.0;
pub const ASCENT: f32 = 0.96875; // Inter
pub const LINE: f32 = 1.2109375; // Inter ascender - descender

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Text { id: u64, x: f32, y: f32, text: String, size: f32, color: Rgba },
    Ink { id: u64, pts: Vec<[f32; 2]>, width: f32, color: Rgba },
    Highlight { id: u64, r: [f32; 4], color: Rgba },
    Redact { id: u64, r: [f32; 4] },
}

impl Mark {
    pub fn id(&self) -> u64 {
        match self {
            Mark::Text { id, .. } | Mark::Ink { id, .. } | Mark::Highlight { id, .. } | Mark::Redact { id, .. } => *id,
        }
    }
    pub fn set_id(&mut self, n: u64) {
        match self {
            Mark::Text { id, .. } | Mark::Ink { id, .. } | Mark::Highlight { id, .. } | Mark::Redact { id, .. } => *id = n,
        }
    }
    pub fn offset(&mut self, dx: f32, dy: f32) {
        match self {
            Mark::Text { x, y, .. } => {
                *x += dx;
                *y += dy
            }
            Mark::Ink { pts, .. } => pts.iter_mut().for_each(|p| {
                p[0] += dx;
                p[1] += dy
            }),
            Mark::Highlight { r, .. } | Mark::Redact { r, .. } => {
                r[0] += dx;
                r[1] += dy
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Page {
    pub id: u64,
    /// Source file index and page index inside it; None for a blank page.
    pub src: Option<(usize, usize)>,
    /// Size of a blank page in points.
    pub blank: Option<(f32, f32)>,
    /// Previ's extra rotation, on top of the file's own.
    pub rot: u16,
    pub marks: Vec<Mark>,
}

impl Page {
    pub fn redacted(&self) -> bool {
        self.marks.iter().any(|m| matches!(m, Mark::Redact { .. }))
    }
}

/// Smooths a freehand stroke into cubic Bézier segments (start, c1, c2, end) using midpoints.
pub fn smooth(pts: &[[f32; 2]]) -> Vec<[[f32; 2]; 4]> {
    let mut out = vec![];
    if pts.len() < 3 {
        if pts.len() == 2 {
            out.push([pts[0], pts[0], pts[1], pts[1]]);
        }
        return out;
    }
    let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let mut cur = pts[0];
    for i in 1..pts.len() - 1 {
        let c = pts[i];
        let e = if i == pts.len() - 2 { pts[i + 1] } else { mid(pts[i], pts[i + 1]) };
        let c1 = [cur[0] + 2.0 / 3.0 * (c[0] - cur[0]), cur[1] + 2.0 / 3.0 * (c[1] - cur[1])];
        let c2 = [e[0] + 2.0 / 3.0 * (c[0] - e[0]), e[1] + 2.0 / 3.0 * (c[1] - e[1])];
        out.push([cur, c1, c2, e]);
        cur = e;
    }
    out
}
