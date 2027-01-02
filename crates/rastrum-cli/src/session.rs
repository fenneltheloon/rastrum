//! Rastrum inside another program: what the desktop editor
//! (`rastrum-editor`) works with, as the language server does over its
//! protocol.
//!
//! The editor records its open files with [`set_text`]; everything else
//! reads them from there before the disk, so it all follows unsaved text.
//! [`check`] finds what is wrong, [`compile`] lays out the pages of a
//! [`View`] and keeps where everything on them is written, and [`export`]
//! writes files. All of it uses the project's `rastrum.toml`. For a project
//! that is pinned to another version of Rastrum, that version does all this
//! in a process of its own (see `engine`), and what it finds has the same
//! types here.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use crate::engine::serve;
pub use crate::project::create as create_project;
pub use crate::srcmap::{Jump, PageBox};
use crate::engine;
use crate::project::Checked as OwnChecked;
use crate::srcmap::SourceMap as OwnMap;
use crate::overlay::{self, Side};
use crate::project::{project_args, project_args_for};
use crate::Args;
use rastrum_core::analysis::EventInfo;
use rastrum_core::Severity;
use serde::{Deserialize, Serialize};

/// Set the process up. Call it once, first.
pub fn init() {
    crate::QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::fonts::configure(crate::fonts::FontConfig { paths: crate::fonts::env_paths(), ignore_system: cfg!(target_family = "wasm") });
}

/// Tell the time where the system cannot: a browser. `now` gives the
/// milliseconds since 1970.
#[cfg(target_family = "wasm")]
pub fn set_clock(now: fn() -> f64) {
    let _ = crate::clock::HOST.set(now);
}

/// The bundled text fonts: Noto Serif, Noto Sans, Noto Music and the fonts
/// for code and equations.
pub fn bundled_fonts() -> impl Iterator<Item = Vec<u8>> {
    crate::bundle::FONTS.iter().map(|(_, packed)| crate::bundle::unpack(packed))
}

/// Set the text of an open file, or with `None` forget it.
pub fn set_text(path: &Path, text: Option<String>) {
    overlay::set(path, text.clone());
    engine::set_text(path, text);
}

/// What to tell the user when the project a file is in needs a version of
/// Rastrum that has to be fetched first: [`check`], [`compile`] and
/// [`export`] wait for that.
pub fn to_fetch(path: &Path) -> Option<String> {
    engine::to_fetch(path).map(|pin| format!("Fetching Rastrum {pin}, which this project asks for…"))
}

/// The text of a file: as it is open, else from the disk.
pub fn text(path: &Path) -> std::io::Result<String> {
    overlay::read(path)
}

/// `path` first, then its project's main file and every file that includes,
/// with their text (for `rastrum_ide::nav`).
pub fn project_files(path: &Path) -> (Vec<PathBuf>, Vec<String>) {
    crate::project::project_files(path, &[])
}

/// A fix the compiler suggests: put `replacement` at `range`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub title: String,
    pub range: Range<usize>,
    pub replacement: String,
}

/// (By this name, serde does not take it for text to borrow.)
type Code = &'static str;

/// An error, a warning or a note about a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub path: PathBuf,
    #[serde(deserialize_with = "engine::severity")]
    pub severity: Severity,
    /// `E0006`; empty for a few.
    #[serde(deserialize_with = "engine::name")]
    pub code: Code,
    pub message: String,
    /// The notes and help lines.
    pub notes: Vec<String>,
    pub range: Range<usize>,
    /// From 1.
    pub line: usize,
    pub column: usize,
    pub fixes: Vec<Fix>,
}

/// What checking a project found.
pub struct Checked(Found);

enum Found {
    /// By this version, and why the one that the project asks for could not.
    Own(OwnChecked, Option<Problem>),
    Other(engine::Checked),
}

/// Check the project `path` is in: `None` if there is nothing to check.
pub fn check(path: &Path) -> Option<Checked> {
    if !is_score(path) {
        return None;
    }
    if let Some(e) = engine::get(path) {
        return e.check(path).map(|c| Checked(Found::Other(c)));
    }
    let found = crate::project::check(&project_args(path, &[]))?;
    Some(Checked(Found::Own(found, engine::problem(path))))
}

impl Checked {
    /// What is wrong, in the text as it is now.
    pub fn problems(&self) -> Vec<Problem> {
        match &self.0 {
            Found::Own(c, pin) => pin.iter().cloned().chain(c.problems()).collect(),
            Found::Other(c) => c.problems(),
        }
    }

    /// The events written in `path`, where they are in its text now.
    pub fn events_in(&self, path: &Path) -> Vec<EventInfo> {
        match &self.0 {
            Found::Own(c, _) => c.events_in(path),
            Found::Other(c) => c.events_in(path),
        }
    }

    /// The labels of the project's parts, in score order.
    pub fn parts(&self) -> Vec<String> {
        match &self.0 {
            Found::Own(c, _) => c.parts(),
            Found::Other(c) => c.parts.clone(),
        }
    }
}

impl OwnChecked {
    /// What is wrong, in the text as it is now.
    pub fn problems(&self) -> Vec<Problem> {
        self.analysis.diagnostics.iter().map(|d| self.problem(d)).collect()
    }

    fn problem(&self, d: &rastrum_core::Diagnostic) -> Problem {
        let path = self.path_of(&d.file);
        let rev = self.revision(&d.file);
        let now = |start: usize, end: usize| {
            let s = overlay::to_now(&path, rev, start, Side::Start).0;
            s..overlay::to_now(&path, rev, end, Side::End).0.max(s)
        };
        let mut message = d.message.clone();
        if !d.label.is_empty() {
            message.push_str(&format!(": {}", d.label));
        }
        let range = if d.line == 0 { 0..0 } else { now(d.start, d.end) };
        let (line, column) = if overlay::edited_since(&path, rev) { overlay::line_column(&overlay::read(&path).unwrap_or_default(), range.start) } else { (d.line.max(1), d.column.max(1)) };
        let notes = d.notes.iter().map(|n| format!("note: {n}")).chain(d.help.iter().map(|h| format!("help: {h}"))).collect();
        // A fix for text that was rewritten since would garble it.
        let kept = |s: &rastrum_core::diagnostic::Suggestion| overlay::to_now(&path, rev, s.start, Side::Start).1 && overlay::to_now(&path, rev, s.end, Side::End).1;
        let fixes = d.suggestions.iter().filter(|s| s.file == d.file && kept(s)).map(|s| Fix { title: s.message.clone(), range: now(s.start, s.end), replacement: s.replacement.clone() }).collect();
        Problem { severity: d.severity, code: d.code, message, notes, range, line, column, fixes, path }
    }

    /// The labels of the project's parts, in score order.
    pub fn parts(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for e in &self.analysis.events {
            if !out.contains(&e.part) {
                out.push(e.part.clone());
            }
        }
        out
    }
}

/// What a preview shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// The file: for one the main file includes, the part and movement it
    /// holds.
    #[default]
    File,
    /// The full score of the file's project.
    Score,
    /// One part score of the file's project.
    Part(String),
    /// A layout that the project's `rastrum.toml` defines.
    Layout(String),
}

/// The layouts of the project a file is in, by name; not the one that
/// is the full score, nor those with a part score for each player.
pub fn layouts(path: &Path) -> Vec<String> {
    if let Some(found) = engine::running(path).and_then(|e| e.layouts(path)) {
        return found;
    }
    project_args(path, &[]).layouts.into_iter().filter(|(n, l)| n != rastrum_core::named_layout::SCORE && !l.per_player).map(|(n, _)| n).collect()
}

fn view_args(path: &Path, view: &View) -> Args {
    if let View::Layout(l) = view {
        return crate::project::preview_args(path, Some(l), &[]);
    }
    let mut args = project_args(path, &[]);
    args.cmd = "preview".into();
    if *view != View::File && is_score(path) {
        args.parts.clear();
        args.movements.clear();
    }
    if let View::Part(p) = view {
        args.parts.push(p.clone());
    }
    args
}

/// Laid-out pages. Cheap to clone.
#[derive(Clone)]
pub struct Pages(Laid);

#[derive(Clone)]
enum Laid {
    Own { doc: Arc<typst_layout::PagedDocument>, ids: Arc<[u128]> },
    Other(Arc<engine::Pages>),
}

impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pages({})", self.len())
    }
}

/// A page as an image: RGBA, 8 bits each, not premultiplied.
#[derive(Clone)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pages {
    pub fn len(&self) -> usize {
        match &self.0 {
            Laid::Own { ids, .. } => ids.len(),
            Laid::Other(p) => p.pages.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A hash of the page's content: a page that did not change keeps it.
    pub fn id(&self, page: usize) -> u128 {
        match &self.0 {
            Laid::Own { ids, .. } => ids[page],
            Laid::Other(p) => p.pages[page].0,
        }
    }

    /// The page's width and height in points.
    pub fn size(&self, page: usize) -> (f64, f64) {
        match &self.0 {
            Laid::Own { doc, .. } => {
                let f = &doc.pages()[page].frame;
                (f.width().to_pt(), f.height().to_pt())
            }
            Laid::Other(p) => p.pages[page].1,
        }
    }

    /// The page as an SVG.
    pub fn svg(&self, page: usize) -> String {
        match &self.0 {
            Laid::Own { doc, .. } => typst_svg::svg(&doc.pages()[page], &typst_svg::SvgOptions::default()),
            Laid::Other(p) => p.svg(page).unwrap_or_else(|e| panic!("{e}")),
        }
    }

    /// Draw a page with `scale` pixels to a point.
    pub fn render(&self, page: usize, scale: f64) -> Raster {
        let doc = match &self.0 {
            Laid::Own { doc, .. } => doc,
            Laid::Other(p) => return p.render(page, scale).unwrap_or_else(|e| panic!("{e}")),
        };
        let map = crate::doc::draw(&doc.pages()[page], scale).unwrap_or_else(|e| panic!("{e}"));
        let (width, height) = (map.width(), map.height());
        let rgba = map.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
        Raster { width, height, rgba }
    }
}

/// Where everything on the pages is written: places on a page are fractions
/// of its width and height.
#[derive(Debug)]
pub struct SourceMap(Map);

#[derive(Debug)]
enum Map {
    Own(OwnMap),
    Other(Arc<engine::Pages>),
}

impl SourceMap {
    /// What is written at a point of a page.
    pub fn at(&self, page: usize, x: f64, y: f64) -> Option<Jump> {
        match &self.0 {
            Map::Own(m) => m.at(page, x, y),
            Map::Other(m) => m.at(page, x, y),
        }
    }

    /// The start of the system at a height of a page.
    pub fn system_start(&self, page: usize, y: f64) -> Option<Jump> {
        match &self.0 {
            Map::Own(m) => m.system_start(page, y),
            Map::Other(m) => m.system_start(page, y),
        }
    }

    /// Where the note at a place in a file is drawn.
    pub fn find(&self, path: &Path, offset: usize) -> Option<PageBox> {
        match &self.0 {
            Map::Own(m) => m.find(path, offset),
            Map::Other(m) => m.find(path, offset),
        }
    }
}

/// One compilation of a [`View`].
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The main file that was compiled.
    pub main: PathBuf,
    /// The pages, or the errors as the command line prints them.
    pub pages: Result<Pages, String>,
    /// Where everything on the pages is written.
    pub map: Option<Arc<SourceMap>>,
    pub millis: f64,
    no_music: Option<String>,
}

impl Compiled {
    /// One that came to nothing.
    pub fn failed(main: PathBuf, why: String) -> Compiled {
        Compiled { main, pages: Err(why), map: None, millis: 0.0, no_music: None }
    }

    /// For a score with no music yet: what to write.
    pub fn no_music(&self) -> Option<&str> {
        self.no_music.as_deref()
    }
}

/// Compile what `view` shows of the project `path` is in.
pub fn compile(path: &Path, view: &View) -> Compiled {
    if let Some(e) = engine::get(path) {
        return match e.compile(path, view) {
            Ok(c) => {
                let (pages, map) = match c.pages {
                    Ok(p) => (Ok(Pages(Laid::Other(p.clone()))), p.has_map.then(|| Arc::new(SourceMap(Map::Other(p))))),
                    Err(e) => (Err(e), None),
                };
                Compiled { main: c.main, pages, map, millis: c.millis, no_music: c.no_music }
            }
            Err(e) => Compiled::failed(path.to_path_buf(), e),
        };
    }
    let start = crate::clock::now();
    let args = view_args(path, view);
    crate::fonts::configure_project(args.font_config());
    let (result, map) = crate::watch::compile_for_preview(&args);
    let pages = result.and_then(|doc| match doc {
        crate::doc::Doc::Paged(doc) => {
            let ids = doc.pages().iter().map(typst::utils::hash128).collect();
            Ok(Pages(Laid::Own { doc: Arc::new(doc), ids }))
        }
        crate::doc::Doc::External(_) => Err("the pages are laid out by an installed Typst".into()),
    });
    let no_music = map.as_ref().and_then(|m| m.engraving.no_music.clone());
    let map = map.map(|m| Arc::new(SourceMap(Map::Own(m))));
    Compiled { main: args.input.unwrap_or_else(|| path.to_path_buf()), pages, map, no_music, millis: crate::clock::now().saturating_sub(start).as_secs_f64() * 1000.0 }
}

/// Drop cached results that `n` compilations did not use. Call it after
/// each round of them.
pub fn evict(n: usize) {
    rastrum_core::incremental::evict(crate::watch::MAX_AGE * n.max(1));
    engine::evict(n);
}

/// Where `rastrum compile -f format` would write a view of a file.
pub fn export_path(path: &Path, view: &View, format: &str) -> PathBuf {
    if let Some(out) = engine::running(path).and_then(|e| e.export_path(path, view, format)) {
        return out;
    }
    let args = view_args(path, view);
    let main = args.input.clone().unwrap_or_else(|| path.to_path_buf());
    let out = project_args_for("build", &main, &[]).output.unwrap_or(main).with_extension(format);
    match view {
        View::Layout(l) => crate::layouts::beside(&out, l),
        View::File => args.output.map(|o| o.with_extension(format)).unwrap_or(out),
        View::Score => out,
        View::Part(p) => out.with_file_name(format!("{}-{p}.{format}", out.file_stem().unwrap_or_default().to_string_lossy())),
    }
}

/// Write a view as `format` (`pdf`, `svg`, `png`, `musicxml`, `mxl` or
/// `mid`) to
/// `out`. Returns the files written.
pub fn export(path: &Path, view: &View, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
    if let Some(e) = engine::get(path) {
        return e.export(path, view, out, format);
    }
    crate::project::export(view_args(path, view), Some(out.to_path_buf()), format)
}

/// What [`export`] would write, as one file to hand out: its name and what is
/// in it. Several files (a page each, or a movement each) come as a zip.
/// `path` is not read from the disk if its text is set.
pub fn export_file(path: &Path, view: &View, format: &str) -> Result<(String, Vec<u8>), String> {
    let out = export_path(path, view, format);
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let files = crate::project::export_files(view_args(path, view), out.clone(), format).map_err(|e| crate::watch::shown(&e))?;
    let mut files: Vec<(String, Vec<u8>)> = files.into_iter().map(|(p, bytes)| (name(&p), bytes)).collect();
    if files.len() == 1 {
        return Ok(files.remove(0));
    }
    let zip = crate::musicxml::zipped(&files).map_err(|e| e.to_string())?;
    Ok((format!("{}-{format}.zip", name(&out.with_extension(""))), zip))
}

/// Write the full score and every part score, as `rastrum build`. Returns
/// the folder of the part scores.
pub fn export_parts(path: &Path) -> Result<PathBuf, String> {
    if let Some(e) = engine::get(path) {
        return e.export_parts(path);
    }
    crate::project::export_parts(path, &[])
}

/// The main file of the project a file is in: the file itself, unless the
/// project's `rastrum.toml` names another.
pub fn main_file(path: &Path) -> PathBuf {
    project_args(path, &[]).input.map(PathBuf::from).unwrap_or_else(|| path.to_path_buf())
}

pub use rastrum_core::write::Imported;

/// The files [`import`] reads, by their extensions.
pub const IMPORTS: &[&str] = crate::import::EXTENSIONS;

/// Whether a file is one that [`import`] reads.
pub fn is_import(path: &Path) -> bool {
    path.extension().is_some_and(|e| IMPORTS.iter().any(|i| e.eq_ignore_ascii_case(i)))
}

/// Read a file of another music program as Rastrum source: as the version
/// reads it that the project around the file asks for.
pub fn import(path: &Path) -> Result<Imported, String> {
    if let Some(e) = engine::get(path) {
        return e.import(path);
    }
    crate::import::read(path)
}

/// True for a file with Rastrum source.
pub fn is_score(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ras"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_follow_unsaved_text() {
        let dir = std::env::temp_dir().join(format!("rastrum-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("duo.ras");
        std::fs::write(&file, "").unwrap();
        let src = "#part(flute)[ c4 d e f ]\n#part(cello)[ c1 ]\n";
        set_text(&file, Some(src.into()));
        let checked = check(&file).unwrap();
        assert_eq!(checked.parts(), ["flute", "cello"]);
        assert!(checked.problems().is_empty());

        let score = compile(&file, &View::Score);
        let pages = score.pages.unwrap();
        let map = score.map.unwrap();
        // From the source to the page, and back by a click there.
        let at = src.find("e f").unwrap();
        let b = map.find(&file, at).unwrap();
        let jump = map.at(b.page, b.x + b.w / 2.0, b.y + b.h / 2.0).unwrap();
        assert_eq!((jump.start, jump.line), (at, 1));
        let r = pages.render(0, 1.0);
        assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);

        let part = compile(&file, &View::Part("cello".into()));
        assert!(part.pages.unwrap().size(0) != pages.size(0));
        assert!(part.map.unwrap().find(&file, src.find("c1").unwrap()).is_some());

        // Typed since: the problem and its place move with the text.
        set_text(&file, Some("#part(flute)[ c4 #stacato d ]".into()));
        let checked = check(&file).unwrap();
        set_text(&file, Some("\n#part(flute)[ c4 #stacato d ]".into()));
        let p = &checked.problems()[0];
        assert_eq!((p.code, p.line, p.range.clone()), ("E0006", 2, 18..26));
        assert!(!p.fixes.is_empty());
        set_text(&file, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exports_without_a_disk() {
        let file = Path::new("/nowhere/song.ras");
        set_text(file, Some("#movement(one)[ #part(flute)[ c1 ] #part(cello)[ c1 ] ]\n#movement(two)[ #part(flute)[ d1 ] #part(cello)[ d1 ] ]".into()));
        let get = |view: &View, format: &str| export_file(file, view, format).unwrap();
        let (name, pdf) = get(&View::Score, "pdf");
        assert_eq!((name.as_str(), &pdf[..5]), ("song.pdf", &b"%PDF-"[..]));
        assert_eq!(get(&View::Part("cello".into()), "pdf").0, "song-cello.pdf");
        // A file for each movement.
        let (name, zip) = get(&View::Score, "mid");
        assert_eq!((name.as_str(), &zip[..2]), ("song-mid.zip", &b"PK"[..]));
        set_text(file, Some("#part(flute)[ c4 #stacato d ]".into()));
        let e = export_file(file, &View::Score, "mid").unwrap_err();
        assert!(e.contains("stacato"), "{e}");
        set_text(file, None);
    }

    /// Every notehead is whole at every zoom: a page is what it is when drawn
    /// four times as large and shrunk.
    #[test]
    fn zooming_leaves_nothing_out() {
        let dir = std::env::temp_dir().join(format!("rastrum-zoom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bass.ras");
        std::fs::write(&file, "").unwrap();
        set_text(&file, Some("#part(cello)[ #clef(bass) d4 d,16 a' b c | d c d e f8 d | e f g a | f4 e ]".into()));
        let pages = compile(&file, &View::Score).pages.unwrap();
        for scale in [1.3, 2.0, 2.1, 2.2] {
            let (small, large) = (pages.render(0, scale), pages.render(0, 4.0 * scale));
            let at = |r: &Raster, x: u32, y: u32| r.rgba[((y * r.width + x) * 4) as usize] as i32;
            // The whole page is there: the music stops before the right edge,
            // and reaches past the middle.
            let ink = (0..small.width).rev().find(|&x| (0..small.height).any(|y| at(&small, x, y) < 128)).unwrap();
            assert!(ink > small.width / 2 && ink < small.width - 5, "ink to {ink} of {}, scale {scale}", small.width);
            for y in 0..small.height.min(large.height / 4) {
                for x in 0..small.width.min(large.width / 4) {
                    let mean = (0..16).map(|i| at(&large, 4 * x + i % 4, 4 * y + i / 4)).sum::<i32>() / 16;
                    let drawn = at(&small, x, y);
                    assert!((drawn - mean).abs() < 100, "{drawn} for {mean} at {x}, {y}, scale {scale}");
                }
            }
        }
        set_text(&file, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
