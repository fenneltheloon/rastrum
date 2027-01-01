//! The map between the typeset pages and the source.
//!
//! The engraver records, for every system, where each note and rest is
//! drawn and where it is written ([`rastrum_core::SourceLink`]). Typst then
//! places the systems on pages as images. This module finds each system's
//! image on the pages, so that a point on a page leads to the source
//! (click-to-source in the preview) and a place in the source leads to a box
//! on a page (the preview following the cursor).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rastrum_core::SourceLink;

use crate::overlay::{self, Revision, Side};
#[cfg(feature = "embed-typst")]
use typst::layout::{Frame, FrameItem, Point, Transform};

/// The hash a system's SVG is found by among the images on the pages.
///
/// A system with several staves names its SVG, since Typst may draw it higher
/// than it was engraved, with the staves farther apart.
fn svg_hash(svg: &[u8]) -> u128 {
    if let Some(id) = rastrum_core::system_id(svg) {
        return id;
    }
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
    pub svg: u128,
    pub width: f64,
    pub height: f64,
    pub links: Vec<SourceLink>,
    /// How much higher it gets for each staff space its staves are spread by
    /// (0: it is always this high).
    pub weight: f64,
    /// How much lower it is with its staves as close as they may be.
    pub close: f64,
}

impl SystemLinks {
    /// How far its staves are spread where it is drawn at `pl` (closed up, if
    /// that is negative: see [`rastrum_core::Spread`]), and how high
    /// it is there, in staff spaces.
    fn spread_at(&self, pl: &Placement) -> (f64, f64) {
        if self.weight == 0.0 {
            return (0.0, self.height);
        }
        let height = pl.h * self.width / pl.w;
        let more = height - self.height;
        let by = if more >= 0.0 { more / self.weight } else if self.close > 0.0 { (more / self.close).max(-1.0) } else { 0.0 };
        (by, height)
    }
}

/// Where a link is with the staves spread by `by`.
fn spread_box(l: &SourceLink, by: f64) -> [f64; 4] {
    let [x0, y0, x1, y1] = l.bbox;
    let down = if by < 0.0 { l.close } else { l.rise } * by;
    [x0, y0 + down, x1, y1 + down]
}

/// What the engraver produced for the last compilation on this thread.
#[derive(Clone, Debug, Default)]
pub struct Engraving {
    /// The main file (links name it "") and its folder (links name other
    /// files relative to it).
    pub main: PathBuf,
    pub dir: PathBuf,
    pub systems: Vec<SystemLinks>,
    /// The revision of each file that was engraved, to follow edits made
    /// since (see `overlay`).
    pub revisions: HashMap<String, Revision>,
    /// For a score without music yet (W0023): what to write, for the
    /// preview's guide.
    pub no_music: Option<String>,
}

thread_local! {
    static LAST: RefCell<Option<Engraving>> = const { RefCell::new(None) };
}

/// Record an engraving (called by the compiler for every `.ras` score).
pub fn record(out: &rastrum_core::Output, main: &Path, dir: &Path, revisions: HashMap<String, Revision>) {
    let systems = out
        .systems
        .iter()
        .map(|s| SystemLinks { svg: svg_hash(s.svg.as_bytes()), width: s.width, height: s.height, links: s.links.clone(), weight: s.spread.as_ref().map_or(0.0, |s| s.weight), close: s.spread.as_ref().map_or(0.0, |s| s.close) })
        .collect();
    let no_music = out.diagnostics.iter().find(|d| d.code == rastrum_core::codes::W0023).map(|d| d.help.join("\n"));
    LAST.with(|l| *l.borrow_mut() = Some(Engraving { main: main.to_path_buf(), dir: dir.to_path_buf(), systems, revisions, no_music }));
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
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PageBox {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The systems of an engraving by their SVG. Those that look alike (the same
/// bars again) are on the pages in order, so each is found in its turn.
struct Systems(HashMap<u128, (Vec<usize>, usize)>);

impl Systems {
    fn of(engraving: &Engraving) -> Systems {
        let mut index: HashMap<u128, (Vec<usize>, usize)> = HashMap::new();
        for (i, s) in engraving.systems.iter().enumerate() {
            index.entry(s.svg).or_default().0.push(i);
        }
        Systems(index)
    }

    /// The system that the next image showing `svg` is of.
    fn next(&mut self, svg: &[u8]) -> Option<usize> {
        let (alike, seen) = self.0.get_mut(&svg_hash(svg))?;
        *seen += 1;
        Some(alike[(*seen - 1) % alike.len()])
    }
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
            doc => doc.svgs().ok().map(|pages| Self::build_svg(&pages, engraving)),
        }
    }

    /// Find the systems of `engraving` in the SVG pages an installed Typst
    /// wrote: each system is an `<image>` holding its SVG, placed by the
    /// transforms of the groups around it.
    pub fn build_svg(pages: &[String], engraving: Engraving) -> SourceMap {
        let mut map = SourceMap { pages: vec![], placements: vec![], engraving };
        let mut index = Systems::of(&map.engraving);
        for (pi, page) in pages.iter().enumerate() {
            let mut size = (0.0, 0.0);
            let mut stack = vec![Affine::IDENTITY];
            for tag in svg_tags(page) {
                let top = *stack.last().unwrap_or(&Affine::IDENTITY);
                match tag.name {
                    "svg" if pi == map.pages.len() => {
                        let vb: Vec<f64> = tag.attr("viewBox").unwrap_or_default().split_whitespace().filter_map(|n| n.parse().ok()).collect();
                        if vb.len() == 4 {
                            size = (vb[2], vb[3]);
                        }
                        map.pages.push(size);
                    }
                    "g" if !tag.closed => stack.push(top.then(tag.attr("transform").map(Affine::parse).unwrap_or(Affine::IDENTITY))),
                    "/g" if stack.len() > 1 => {
                        stack.pop();
                    }
                    "image" => {
                        let Some(data) = tag.attr("xlink:href").or_else(|| tag.attr("href")).and_then(|h| h.strip_prefix("data:image/svg+xml;base64,")) else { continue };
                        let Some(si) = base64(data).and_then(|d| index.next(&d)) else { continue };
                        let num = |k: &str| tag.attr(k).and_then(|v| v.trim_end_matches("pt").parse::<f64>().ok()).unwrap_or(0.0);
                        let ts = top.then(tag.attr("transform").map(Affine::parse).unwrap_or(Affine::IDENTITY));
                        let (a, b) = (ts.apply(0.0, 0.0), ts.apply(num("width"), num("height")));
                        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
                        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
                        map.placements.push(Placement { page: pi, system: si, x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
                    }
                    _ => {}
                }
            }
            if map.pages.len() == pi {
                map.pages.push(size);
            }
        }
        map
    }

    #[cfg(feature = "embed-typst")]
    fn build_paged(doc: &typst_layout::PagedDocument, engraving: Engraving) -> SourceMap {
        let mut map = SourceMap { pages: vec![], placements: vec![], engraving };
        let mut index = Systems::of(&map.engraving);
        for (pi, page) in doc.pages().iter().enumerate() {
            map.pages.push((page.frame.width().to_pt(), page.frame.height().to_pt()));
            walk(&page.frame, Transform::identity(), &mut |ts, item| {
                let FrameItem::Image(img, size, _) = item else { return };
                let typst::visualize::ImageKind::Svg(svg) = img.kind() else { return };
                let Some(si) = index.next(&svg.data()[..]) else { return };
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
        let (by, height) = sys.spread_at(pl);
        let (sx, sy) = ((px - pl.x) / pl.w * sys.width, (py - pl.y) / pl.h * height);
        // The smallest box around the point, else the nearest one close by.
        let inside = |l: &&SourceLink| {
            let b = spread_box(l, by);
            sx >= b[0] - 0.25 && sx <= b[2] + 0.25 && sy >= b[1] - 0.25 && sy <= b[3] + 0.25
        };
        let area = |l: &SourceLink| (l.bbox[2] - l.bbox[0]) * (l.bbox[3] - l.bbox[1]);
        let dist = |l: &SourceLink| {
            let b = spread_box(l, by);
            let dx = (b[0] - sx).max(sx - b[2]).max(0.0);
            let dy = (b[1] - sy).max(sy - b[3]).max(0.0);
            dx * dx + dy * dy
        };
        let link = sys
            .links
            .iter()
            .filter(inside)
            .min_by(|a, b| area(a).total_cmp(&area(b)))
            .or_else(|| sys.links.iter().filter(|l| dist(l) < 9.0).min_by(|a, b| dist(a).total_cmp(&dist(b))))?;
        Some(self.jump(link))
    }

    /// Where a link leads in its file as it is now: the score may have been
    /// edited since it was engraved.
    fn jump(&self, link: &SourceLink) -> Jump {
        let path = if link.file.is_empty() { self.engraving.main.clone() } else { self.engraving.dir.join(&link.file) };
        let rev = self.engraving.revisions.get(&link.file).copied().unwrap_or_default();
        let mut jump = Jump { line: link.line, column: link.column, start: link.start, end: link.end, path };
        if overlay::edited_since(&jump.path, rev) {
            jump.start = overlay::to_now(&jump.path, rev, link.start, Side::Start).0;
            jump.end = overlay::to_now(&jump.path, rev, link.end, Side::End).0.max(jump.start);
            if let Ok(text) = overlay::read(&jump.path) {
                (jump.line, jump.column) = overlay::line_column(&text, jump.start);
            }
        }
        jump
    }

    /// The start of the system at height `y` (a fraction) of page `page`:
    /// where the editor goes when the preview is scrolled.
    pub fn system_start(&self, page: usize, y: f64) -> Option<Jump> {
        let (_, ph) = *self.pages.get(page)?;
        let py = y * ph;
        let on_page = self.placements.iter().filter(|p| p.page == page);
        let pl = on_page.clone().find(|p| py >= p.y && py <= p.y + p.h).or_else(|| on_page.filter(|p| p.y <= py).last())?;
        let sys = &self.engraving.systems[pl.system];
        // The first note of the top staff: not its clef or a mark above it.
        let notes = || sys.links.iter().filter(|l| l.what == rastrum_core::Drawn::Event);
        let top = notes().map(|l| l.staff).min()?;
        let link = notes().filter(|l| l.staff == top).min_by(|a, b| a.bbox[0].total_cmp(&b.bbox[0]))?;
        Some(self.jump(link))
    }

    /// The box on the pages of what is written at byte `offset` of `path`:
    /// the note under the cursor, or the last one before it.
    pub fn find(&self, path: &Path, offset: usize) -> Option<PageBox> {
        let rel = self.relative(path)?;
        let rev = self.engraving.revisions.get(&rel).copied().unwrap_or_default();
        let offset = overlay::to_then(path, rev, offset);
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
        let (by, height) = sys.spread_at(pl);
        let (kx, ky) = (pl.w / sys.width, pl.h / height);
        let b = spread_box(l, by);
        Some(PageBox { page: pl.page, x: (pl.x + b[0] * kx) / pw, y: (pl.y + b[1] * ky) / ph, w: (b[2] - b[0]) * kx / pw, h: (b[3] - b[1]) * ky / ph })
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

/// A 2D affine transform, as SVG writes it: `matrix(a b c d e f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine([f64; 6]);

impl Affine {
    const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// An SVG `transform` attribute: translate, scale and matrix, in order.
    fn parse(text: &str) -> Affine {
        let mut out = Affine::IDENTITY;
        for part in text.split(')') {
            let Some((name, args)) = part.split_once('(') else { continue };
            let n: Vec<f64> = args.split([' ', ',']).filter_map(|a| a.trim().parse().ok()).collect();
            let at = |i: usize, or: f64| n.get(i).copied().unwrap_or(or);
            let t = match name.trim() {
                "translate" => Affine([1.0, 0.0, 0.0, 1.0, at(0, 0.0), at(1, 0.0)]),
                "scale" => Affine([at(0, 1.0), 0.0, 0.0, at(1, at(0, 1.0)), 0.0, 0.0]),
                "matrix" if n.len() == 6 => Affine([n[0], n[1], n[2], n[3], n[4], n[5]]),
                _ => Affine::IDENTITY,
            };
            out = out.then(t);
        }
        out
    }

    /// This transform applied after `inner`: a point goes through `inner`
    /// first.
    fn then(self, inner: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Affine([a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f])
    }

    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
}

/// A tag of an SVG document: its name (`/g` for a closing tag) and its
/// attributes' text.
struct Tag<'a> {
    name: &'a str,
    attrs: &'a str,
    /// Self-closing (`<g/>`).
    closed: bool,
}

impl<'a> Tag<'a> {
    fn attr(&self, key: &str) -> Option<&'a str> {
        let mut rest = self.attrs;
        while let Some(i) = rest.find(key) {
            let before = rest[..i].chars().last();
            let after = &rest[i + key.len()..];
            if before.is_none_or(char::is_whitespace) {
                if let Some(v) = after.strip_prefix("=\"") {
                    return v.find('"').map(|end| &v[..end]);
                }
            }
            rest = after;
        }
        None
    }
}

/// The tags of an SVG document, in order.
fn svg_tags(svg: &str) -> impl Iterator<Item = Tag<'_>> {
    svg.split('<').skip(1).filter_map(|t| {
        let t = &t[..t.find('>')?];
        if t.starts_with('!') || t.starts_with('?') {
            return None;
        }
        let closed = t.ends_with('/');
        let t = t.trim_end_matches('/');
        let end = t.find(char::is_whitespace).unwrap_or(t.len());
        Some(Tag { name: &t[..end], attrs: &t[end..], closed })
    })
}

/// Standard base64, as data URLs carry it.
fn base64(text: &str) -> Option<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in text.as_bytes().iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') {
        acc = (acc << 6) | val(c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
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

    /// With the embedded Typst, or the installed one in a build without it.
    #[test]
    fn clicks_lead_to_the_source_and_back() {
        let dir = std::env::temp_dir().join(format!("rastrum-srcmap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("score.ras");
        std::fs::write(&main, "#part(flute)[\n  c'4 d e f | g1\n]\n").unwrap();
        let args = crate::parse_args(["compile".to_string(), main.display().to_string()].into_iter()).unwrap();
        let (doc, map) = crate::watch::compile_for_preview(&args);
        let (doc, map) = (doc.unwrap(), map.unwrap());
        assert_eq!(map.pages.len(), doc.svgs().unwrap().len());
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

    /// Where a page is filled by moving the staves apart, clicks follow them.
    #[test]
    fn clicks_follow_spread_staves() {
        let dir = std::env::temp_dir().join(format!("rastrum-spread-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("score.ras");
        let src = |paper: &str, justify: &str| {
            let part = |id: &str, last: &str| format!("#part({id})[ {} | {last} |. ]\n", ["c4 d e f"; 5].join(" | "));
            format!("#set page(paper: \"{paper}\", justify: {justify})\n#meter(4/4)\n{}{}{}{}", part("violin", "c1"), part("viola", "c1"), part("piano", "c1"), part("cello", "g2 b"))
        };
        // The boxes of the last notes of the violin and the cello.
        let boxes = |paper: &str, justify: &str| {
            let src = src(paper, justify);
            std::fs::write(&main, &src).unwrap();
            let args = crate::parse_args(["compile".to_string(), main.display().to_string()].into_iter()).unwrap();
            let map = crate::watch::compile_for_preview(&args).1.unwrap();
            [src.find("c1").unwrap(), src.find("b |.").unwrap()].map(|at| {
                let b = map.find(&main, at).unwrap();
                let j = map.at(b.page, b.x + b.w / 2.0, b.y + b.h / 2.0).unwrap();
                assert_eq!(j.start, at, "{justify}");
                b
            })
        };
        let (plain, spread) = (boxes("a5", "none"), boxes("a5", "all"));
        assert_eq!(plain[0].page, spread[0].page);
        let apart = |b: [PageBox; 2]| b[1].y - b[0].y;
        assert!(apart(spread) > apart(plain) + 0.05, "{plain:?} {spread:?}");
        // The cello is at the foot of the page.
        assert!(spread[1].y > 0.8 && spread[1].y + spread[1].h < 0.93, "{spread:?}");
        // And where staves close up to fit two systems on a page.
        // (With systems that look just the same: each has its own source.)
        let long = |paper: &str| src(paper, "auto").replace("c4 d e f |", "c4 d e f | c4 d e f | c4 d e f | c4 d e f |");
        let out = rastrum_core::engrave(&long("a5"), &Default::default()).unwrap();
        let mm = out.systems.iter().map(|s| s.height).fold(0.0, f64::max) * out.page.staff_space_mm;
        let src = long(&format!("148mm x {}mm", 2.0 * mm + 33.0 + 2.0));
        std::fs::write(&main, &src).unwrap();
        let args = crate::parse_args(["compile".to_string(), main.display().to_string()].into_iter()).unwrap();
        let map = crate::watch::compile_for_preview(&args).1.unwrap();
        let closed = map.placements.iter().filter(|p| map.engraving.systems[p.system].spread_at(p).0 < -0.1).count();
        assert!(closed > 1, "{:?}", map.placements);
        for (at, _) in src.match_indices("c4 d e f") {
            let b = map.find(&main, at).unwrap();
            assert_eq!(map.at(b.page, b.x + b.w / 2.0, b.y + b.h / 2.0).unwrap().start, at);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn svg_transforms_compose() {
        let t = Affine::parse("translate(10 20)").then(Affine::parse("matrix(1 0 0 -1 0 5)"));
        assert_eq!(t.apply(1.0, 1.0), (11.0, 24.0));
        assert_eq!(Affine::parse("translate(-0.5)").apply(0.0, 0.0), (-0.5, 0.0));
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
    }

    /// The systems are found in SVG pages as an installed Typst writes them.
    #[test]
    fn systems_are_found_in_svg_pages() {
        let sys = "<svg viewBox=\"0 0 10 5\"/>";
        let engraving = Engraving { systems: vec![SystemLinks { svg: svg_hash(sys.as_bytes()), width: 10.0, height: 5.0, links: vec![], weight: 0.0, close: 0.0 }], ..Default::default() };
        let page = format!(
            "<svg viewBox=\"0 0 100 200\" width=\"100pt\"><g transform=\"translate(10 20)\"><g><path d=\"\"/></g><g transform=\"translate(5 0)\"><image transform=\"translate(1)\" xlink:href=\"data:image/svg+xml;base64,{}\" width=\"50\" height=\"25\"/></g></g></svg>",
            "PHN2ZyB2aWV3Qm94PSIwIDAgMTAgNSIvPg=="
        );
        let map = SourceMap::build_svg(&[page], engraving);
        assert_eq!(map.pages, vec![(100.0, 200.0)]);
        assert_eq!(map.placements, vec![Placement { page: 0, system: 0, x: 16.0, y: 20.0, w: 50.0, h: 25.0 }]);
    }

    /// Reading the systems' places from SVG pages finds what the frames say.
    #[test]
    #[cfg(feature = "embed-typst")]
    fn svg_pages_agree_with_frames() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/features.ras");
        let args = crate::parse_args(["compile".to_string(), path.display().to_string()].into_iter()).unwrap();
        let (doc, map) = crate::watch::compile_for_preview(&args);
        let (doc, map) = (doc.unwrap(), map.unwrap());
        let from_svg = SourceMap::build_svg(&doc.svgs().unwrap(), map.engraving.clone());
        assert!(!map.placements.is_empty());
        assert_eq!(from_svg.placements.len(), map.placements.len());
        for (a, b) in from_svg.placements.iter().zip(&map.placements) {
            assert_eq!((a.page, a.system), (b.page, b.system));
            assert!((a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && (a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01, "{a:?} {b:?}");
        }
        for (a, b) in from_svg.pages.iter().zip(&map.pages) {
            assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01);
        }
    }

    fn same(a: &Path, b: &Path) -> bool {
        std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
    }
}
