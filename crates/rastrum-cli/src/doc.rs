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
                let opts = typst_render::RenderOptions { pixel_per_pt: (ppi / 72.0).into(), ..Default::default() };
                let pixmap = typst_render::render(page, &opts);
                let png = pixmap.encode_png().map_err(|e| e.to_string())?;
                std::fs::write(numbered(out, fmt, i, pages.len()), png).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
