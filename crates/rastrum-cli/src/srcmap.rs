//! The map between the typeset pages and the source.
//!
//! The engraver records, for every system, where each note and rest is
//! drawn and where it is written ([`rastrum_core::SourceLink`]). Typst then
//! places the systems on pages as images. This module finds each system's
//! image on the pages, so that a point on a page leads to the source
//! (click-to-source in the preview) and a place in the source leads to a box
//! on a page (the preview following the cursor).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use rastrum_core::SourceLink;
#[cfg(feature = "embed-typst")]
use typst::layout::{Frame, FrameItem, Point, Transform};

/// The hash a system's SVG is found by among the images on the pages.
fn svg_hash(svg: &[u8]) -> u128 {
    #[cfg(feature = "embed-typst")]
    return typst::utils::hash128(svg);
    #[cfg(not(feature = "embed-typst"))]
    {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        svg.hash(&mut h);
        h.finish() as u128
    }
}

/// One engraved system: its size in staff spaces and its links.
#[derive(Clone, Debug)]
pub struct SystemLinks {
    /// Hash of the system's SVG, to find its image on the pages.
    #[cfg_attr(not(feature = "embed-typst"), allow(dead_code))]
    pub svg: u128,
    pub width: f64,
    pub height: f64,
    pub links: Vec<SourceLink>,
}

/// What the engraver produced for the last compilation on this thread.
#[derive(Clone, Debug, Default)]
pub struct Engraving {
    /// The main file (links name it "") and its folder (links name other
    /// files relative to it).
    pub main: PathBuf,
    pub dir: PathBuf,
    pub systems: Vec<SystemLinks>,
}

thread_local! {
    static LAST: RefCell<Option<Engraving>> = const { RefCell::new(None) };
}

/// Record an engraving (called by the compiler for every `.ras` score).
pub fn record(out: &rastrum_core::Output, main: &Path, dir: &Path) {
    let systems = out
        .systems
        .iter()
        .map(|s| SystemLinks { svg: svg_hash(s.svg.as_bytes()), width: s.width, height: s.height, links: s.links.clone() })
        .collect();
    LAST.with(|l| *l.borrow_mut() = Some(Engraving { main: main.to_path_buf(), dir: dir.to_path_buf(), systems }));
}

/// Take the engraving recorded since the last call.
pub fn take() -> Option<Engraving> {
    LAST.with(|l| l.borrow_mut().take())
}

/// Where a system is drawn: page, and its box on the page in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub page: usize,
    pub system: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A place in a source file.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Jump {
    pub path: PathBuf,
    /// From 1.
    pub line: usize,
    /// From 1, in characters.
    pub column: usize,
    /// Byte range in the file.
    pub start: usize,
    pub end: usize,
}

/// A box on a page, as fractions of the page's width and height.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct PageBox {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The source map of one compilation.
#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    pub engraving: Engraving,
    /// Page sizes in points.
    pub pages: Vec<(f64, f64)>,
    pub placements: Vec<Placement>,
}

impl SourceMap {
    /// Find the systems of `engraving` on the pages of `doc`. Only pages
    /// laid out in-process can be searched: with an installed Typst there
    /// is no map.
    pub fn build(doc: &crate::doc::Doc, engraving: Engraving) -> Option<SourceMap> {
        match doc {
            #[cfg(feature = "embed-typst")]
            crate::doc::Doc::Paged(doc) => Some(Self::build_paged(doc, engraving)),
            _ => {
                let _ = engraving;
                None
            }
        }
    }

    #[cfg(feature = "embed-typst")]
    fn build_paged(doc: &typst_layout::PagedDocument, engraving: Engraving) -> SourceMap {
        let mut map = SourceMap { pages: vec![], placements: vec![], engraving };
        let index: std::collections::HashMap<u128, usize> = map.engraving.systems.iter().enumerate().map(|(i, s)| (s.svg, i)).collect();
        for (pi, page) in doc.pages().iter().enumerate() {
            map.pages.push((page.frame.width().to_pt(), page.frame.height().to_pt()));
            walk(&page.frame, Transform::identity(), &mut |ts, item| {
                let FrameItem::Image(img, size, _) = item else { return };
                let typst::visualize::ImageKind::Svg(svg) = img.kind() else { return };
                let Some(&si) = index.get(&svg_hash(&svg.data()[..])) else { return };
                let a = Point::zero().transform(ts);
                let b = Point::new(size.x, size.y).transform(ts);
                let (x0, x1) = (a.x.to_pt().min(b.x.to_pt()), a.x.to_pt().max(b.x.to_pt()));
                let (y0, y1) = (a.y.to_pt().min(b.y.to_pt()), a.y.to_pt().max(b.y.to_pt()));
                map.placements.push(Placement { page: pi, system: si, x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
            });
        }
        map
    }

    /// The source of what is drawn at `(x, y)` on page `page`, both as
    /// fractions of the page's size.
    pub fn at(&self, page: usize, x: f64, y: f64) -> Option<Jump> {
        let (pw, ph) = *self.pages.get(page)?;
        let (px, py) = (x * pw, y * ph);
        let pl = self.placements.iter().filter(|p| p.page == page).find(|p| px >= p.x - 4.0 && px <= p.x + p.w + 4.0 && py >= p.y - 4.0 && py <= p.y + p.h + 4.0)?;
        let sys = &self.engraving.systems[pl.system];
        let (sx, sy) = ((px - pl.x) / pl.w * sys.width, (py - pl.y) / pl.h * sys.height);
        // The smallest box around the point, else the nearest one close by.
        let inside = |l: &&SourceLink| sx >= l.bbox[0] - 0.25 && sx <= l.bbox[2] + 0.25 && sy >= l.bbox[1] - 0.25 && sy <= l.bbox[3] + 0.25;
        let area = |l: &SourceLink| (l.bbox[2] - l.bbox[0]) * (l.bbox[3] - l.bbox[1]);
        let dist = |l: &SourceLink| {
            let dx = (l.bbox[0] - sx).max(sx - l.bbox[2]).max(0.0);
            let dy = (l.bbox[1] - sy).max(sy - l.bbox[3]).max(0.0);
            dx * dx + dy * dy
        };
        let link = sys
            .links
            .iter()
            .filter(inside)
            .min_by(|a, b| area(a).total_cmp(&area(b)))
            .or_else(|| sys.links.iter().filter(|l| dist(l) < 9.0).min_by(|a, b| dist(a).total_cmp(&dist(b))))?;
        Some(Jump { path: if link.file.is_empty() { self.engraving.main.clone() } else { self.engraving.dir.join(&link.file) }, line: link.line, column: link.column, start: link.start, end: link.end })
    }

    /// The start of the system at height `y` (a fraction) of page `page`:
    /// where the editor goes when the preview is scrolled.
    pub fn system_start(&self, page: usize, y: f64) -> Option<Jump> {
        let (_, ph) = *self.pages.get(page)?;
        let py = y * ph;
        let on_page = self.placements.iter().filter(|p| p.page == page);
        let pl = on_page.clone().find(|p| py >= p.y && py <= p.y + p.h).or_else(|| on_page.filter(|p| p.y <= py).last())?;
        let sys = &self.engraving.systems[pl.system];
        let link = sys.links.iter().filter(|l| l.staff == sys.links.iter().map(|l| l.staff).min().unwrap_or(0)).min_by(|a, b| a.bbox[0].total_cmp(&b.bbox[0]))?;
        Some(Jump { path: if link.file.is_empty() { self.engraving.main.clone() } else { self.engraving.dir.join(&link.file) }, line: link.line, column: link.column, start: link.start, end: link.end })
    }

    /// The box on the pages of what is written at byte `offset` of `path`:
    /// the note under the cursor, or the last one before it.
    pub fn find(&self, path: &Path, offset: usize) -> Option<PageBox> {
        let rel = self.relative(path)?;
        let mut best: Option<(usize, &SourceLink)> = None;
        for (si, sys) in self.engraving.systems.iter().enumerate() {
            for l in sys.links.iter().filter(|l| l.file == rel && l.start <= offset) {
                // Prefer the note that holds the offset, then the closest before it.
                let better = match best {
                    None => true,
                    Some((_, b)) => (l.end > offset) as u8 > (b.end > offset) as u8 || ((l.end > offset) == (b.end > offset) && l.start > b.start),
                };
                if better {
                    best = Some((si, l));
                }
            }
        }
        let (si, l) = best?;
        let pl = self.placements.iter().find(|p| p.system == si)?;
        let sys = &self.engraving.systems[si];
        let (pw, ph) = self.pages[pl.page];
        let (kx, ky) = (pl.w / sys.width, pl.h / sys.height);
        Some(PageBox { page: pl.page, x: (pl.x + l.bbox[0] * kx) / pw, y: (pl.y + l.bbox[1] * ky) / ph, w: (l.bbox[2] - l.bbox[0]) * kx / pw, h: (l.bbox[3] - l.bbox[1]) * ky / ph })
    }

    /// `path` as links name it: "" for the main file, else relative to its folder.
    fn relative(&self, path: &Path) -> Option<String> {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let p = canon(path);
        if p == canon(&self.engraving.main) {
            return Some(String::new());
        }
        Some(p.strip_prefix(canon(&self.engraving.dir)).ok()?.to_string_lossy().replace('\\', "/"))
    }
}

#[cfg(feature = "embed-typst")]
fn walk(frame: &Frame, ts: Transform, f: &mut impl FnMut(Transform, &FrameItem)) {
    for (pos, item) in frame.items() {
        let here = ts.pre_concat(Transform::translate(pos.x, pos.y));
        match item {
            FrameItem::Group(g) => walk(&g.frame, here.pre_concat(g.transform), f),
            other => f(here, other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "embed-typst")]
    fn clicks_lead_to_the_source_and_back() {
        let dir = std::env::temp_dir().join(format!("rastrum-srcmap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("score.ras");
        std::fs::write(&main, "#part(flute)[\n  c'4 d e f | g1\n]\n").unwrap();
        let args = crate::parse_args(["compile".to_string(), main.display().to_string()].into_iter()).unwrap();
        let (doc, map) = crate::watch::compile_for_preview(&args);
        let (doc, map) = (doc.unwrap(), map.unwrap());
        let crate::doc::Doc::Paged(doc) = doc else { panic!("laid out in-process") };
        assert_eq!(map.pages.len(), doc.pages().len());
        assert_eq!(map.placements.len(), 1, "the one system is found on the page");
        // The box of `e`, then a click in its middle.
        let b = map.find(&main, "#part(flute)[\n  c'4 d ".len()).unwrap();
        let j = map.at(b.page, b.x + b.w / 2.0, b.y + b.h / 2.0).unwrap();
        assert_eq!((j.line, j.column, j.end - j.start), (2, 9, 1));
        assert!(same(&j.path, &main));
        // Scrolling to the system leads to its first note.
        let s = map.system_start(b.page, b.y).unwrap();
        assert_eq!((s.line, s.column), (2, 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "embed-typst")]
    fn same(a: &Path, b: &Path) -> bool {
        std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
    }
}
