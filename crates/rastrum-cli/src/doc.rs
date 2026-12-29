//! A typeset document, laid out by the Typst compiler linked into rastrum
//! or ready for the installed `typst` command (see `external`).

use std::path::{Path, PathBuf};

pub enum Doc {
    /// Laid out in-process.
    #[cfg(feature = "embed-typst")]
    Paged(typst_layout::PagedDocument),
    /// To be laid out by the installed `typst` when it is written.
    External(crate::external::Job),
}

impl std::fmt::Debug for Doc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(feature = "embed-typst")]
            Doc::Paged(doc) => write!(f, "Doc::Paged({} pages)", doc.pages().len()),
            Doc::External(_) => write!(f, "Doc::External"),
        }
    }
}

/// Where page `i` of `n` goes when SVG or PNG writes one file per page:
/// `out` itself for a single page, else `name-1.svg`, `name-2.svg`, ….
pub fn numbered(out: &Path, fmt: &str, i: usize, n: usize) -> PathBuf {
    if n == 1 {
        return out.to_path_buf();
    }
    let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    let ext = out.extension().and_then(|s| s.to_str()).unwrap_or(fmt);
    out.with_file_name(format!("{stem}-{}.{ext}", i + 1))
}

impl Doc {
    /// Write the document as `fmt` (pdf, svg or png).
    pub fn export(&self, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
        if !matches!(fmt, "pdf" | "svg" | "png") {
            return Err(format!("unsupported format `{fmt}` (pdf, svg, png)"));
        }
        if let Some(dir) = out.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
        }
        match self {
            #[cfg(feature = "embed-typst")]
            Doc::Paged(doc) => export_paged(doc, out, fmt, ppi),
            Doc::External(job) => job.export(out, fmt, ppi),
        }
    }

    /// Lay the document out now, if that waits for it to be written (an
    /// installed Typst), so that its errors and the time it takes show up
    /// with the compilation's. The pages are kept for [`Doc::svgs`].
    pub fn layout(&self) -> Result<(), String> {
        match self {
            #[cfg(feature = "embed-typst")]
            Doc::Paged(_) => Ok(()),
            Doc::External(job) => job.svgs().map(|_| ()),
        }
    }

    /// Every page as an SVG.
    pub fn svgs(&self) -> Result<Vec<String>, String> {
        match self {
            #[cfg(feature = "embed-typst")]
            Doc::Paged(doc) => Ok(doc.pages().iter().map(|p| typst_svg::svg(p, &typst_svg::SvgOptions::default())).collect()),
            Doc::External(job) => job.svgs(),
        }
    }
}

/// Draw a page with `scale` pixels to a point.
///
/// Not with `typst-render`: it draws each picture, and so each system of
/// music, to a whole number of pixels, then fits it to its place by leaving
/// rows and columns of pixels out, which cuts the noteheads there. As an SVG,
/// the page is drawn in one go, everything at its exact place.
#[cfg(feature = "embed-typst")]
pub fn draw(page: &typst_layout::Page, scale: f64) -> Result<resvg::tiny_skia::Pixmap, String> {
    use resvg::{tiny_skia, usvg};
    let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).map_err(|e| format!("cannot draw the page: {e}"))?;
    let size = page.frame.size();
    let pixels = |pt: f64| (pt * scale).round().max(1.0) as u32;
    let (w, h) = (pixels(size.x.to_pt()), pixels(size.y.to_pt()));
    let mut map = tiny_skia::Pixmap::new(w, h).ok_or("the page is too large to draw")?;
    // The last row and column may be only partly on the page.
    if page.fill_or_white().is_some() {
        map.fill(tiny_skia::Color::WHITE);
    }
    // The SVG gives its size in points, which are 96/72 of its pixels.
    let scale = (size.x.to_pt() * scale) as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut map.as_mut());
    Ok(map)
}

#[cfg(feature = "embed-typst")]
fn export_paged(doc: &typst_layout::PagedDocument, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
    let pages = doc.pages();
    match fmt {
        "pdf" => {
            let bytes = typst_pdf::pdf(doc, &typst_pdf::PdfOptions::default())
                .map_err(|e| e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>().join("\n"))?;
            std::fs::write(out, bytes).map_err(|e| e.to_string())?;
        }
        "svg" => {
            for (i, page) in pages.iter().enumerate() {
                let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
                std::fs::write(numbered(out, fmt, i, pages.len()), svg).map_err(|e| e.to_string())?;
            }
        }
        _ => {
            for (i, page) in pages.iter().enumerate() {
                let pixmap = draw(page, ppi / 72.0)?;
                let png = pixmap.encode_png().map_err(|e| e.to_string())?;
                std::fs::write(numbered(out, fmt, i, pages.len()), png).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Impose a document as a saddle-stitched booklet (`page.binding:
/// booklet`): its pages, padded with blank ones to a multiple of four, two
/// to a sheet twice as wide, in the order that folds into the book. Sheet
/// `s` has pages `n - 2s` and `2s + 1` on its front and `2s + 2` and
/// `n - 2s - 1` on its back (counting from 1), so printing every sheet on
/// both sides, flipped on the short edge, and folding them in the middle
/// gives pages 1 to `n` in order.
#[cfg(feature = "embed-typst")]
pub fn impose_booklet(doc: &typst_layout::PagedDocument) -> typst_layout::PagedDocument {
    use typst::foundations::Content;
    use typst::layout::{Frame, Point, Size};
    use typst::model::Document;
    let pages = doc.pages();
    let Some(first) = pages.first() else { return doc.clone() };
    let size = first.frame.size();
    let n = pages.len().div_ceil(4) * 4;
    let frame = |i: usize| pages.get(i).map(|p| p.frame.clone()).unwrap_or_else(|| Frame::hard(size));
    let mut sheets = typst::ecow::EcoVec::new();
    for s in 0..n / 4 {
        for (left, right) in [(n - 1 - 2 * s, 2 * s), (2 * s + 1, n - 2 - 2 * s)] {
            let mut f = Frame::hard(Size::new(size.x * 2.0, size.y));
            f.push_frame(Point::zero(), frame(left));
            f.push_frame(Point::with_x(size.x), frame(right));
            sheets.push(typst_layout::Page { frame: f, bleed: Default::default(), fill: first.fill.clone(), numbering: None, supplement: Content::empty(), number: sheets.len() as u64 + 1 });
        }
    }
    typst_layout::PagedDocument::new(sheets, doc.info().clone())
}
