//! A minimal Typst `World`: project files from disk, the Rastrum package served
//! from memory, and the user's, embedded and system fonts (see `fonts`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult, Severity, SourceDiagnostic, Warned};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::package::PackageSpec;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

use crate::bundle::{unpack, PKG_LIB, PKG_SYNTAX, PKG_TOML, PKG_VERSION, PKG_WASM};

/// The fonts of the current font configuration.
fn fonts() -> &'static FontStore {
    static FONTS: crate::fonts::PerConfig<FontStore> = crate::fonts::PerConfig::new();
    FONTS.get(|| {
        let mut store = FontStore::new();
        // The user's fonts first, so that they win over bundled fonts of the
        // same family.
        store.extend(crate::fonts::user_fonts());
        for (_, packed) in crate::bundle::FONTS {
            store.extend(Font::iter(Bytes::new(unpack(packed))).map(|f| {
                let info = f.info().clone();
                (f, info)
            }));
        }
        if !crate::fonts::config().ignore_system {
            store.extend(typst_kit::fonts::system());
        }
        store
    })
}

/// Typst's standard library, built once per process. Keeping one instance
/// (and its hash) lets Typst's memoized results from one compilation be
/// reused by the next, which is what makes watch mode and the live preview
/// incremental.
fn library() -> &'static LazyHash<Library> {
    static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIBRARY.get_or_init(|| LazyHash::new(Library::builder().build()))
}

/// The characters of a document that no font has, each once.
fn missing(doc: &PagedDocument) -> String {
    use typst::layout::{Frame, FrameItem};
    fn walk(frame: &Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(g) => walk(&g.frame, out),
                FrameItem::Text(t) => {
                    // In the order of the text, which right to left is not
                    // that of the glyphs.
                    let mut ranges: Vec<_> = t.glyphs.iter().filter(|g| g.id == 0).map(|g| g.range()).collect();
                    ranges.sort_by_key(|r| r.start);
                    for range in ranges {
                        for c in t.text.get(range).unwrap_or_default().chars() {
                            if !c.is_whitespace() && !c.is_control() && !out.contains(c) {
                                out.push(c);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = String::new();
    doc.pages().iter().for_each(|p| walk(&p.frame, &mut out));
    out
}

pub struct RWorld {
    root: PathBuf,
    main: FileId,
    memory: HashMap<FileId, Bytes>,
    /// Kept here because Typst compiles on threads of its own, and the font
    /// configuration belongs to the thread that made this world.
    fonts: &'static FontStore,
    /// Project files read from disk, for watch mode.
    read_from_disk: std::sync::Mutex<std::collections::BTreeSet<PathBuf>>,
}

fn project_id(path: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).expect("valid virtual path")).intern()
}

impl RWorld {
    /// Create a world whose main file is `main_text` (if `virtual_main`) at `/__main__.typ`.
    pub fn new(root: PathBuf, main_text: String, virtual_main: bool) -> RWorld {
        let mut memory = HashMap::new();
        for ns in ["local", "preview"] {
            let spec: PackageSpec = format!("@{ns}/rastrum:{PKG_VERSION}").parse().unwrap();
            let file = |p: &str| RootedPath::new(VirtualRoot::Package(spec.clone()), VirtualPath::new(p).unwrap()).intern();
            memory.insert(file("/lib.typ"), Bytes::new(PKG_LIB.as_bytes().to_vec()));
            memory.insert(file("/typst.toml"), Bytes::new(PKG_TOML.as_bytes().to_vec()));
            memory.insert(file("/rastrum.wasm"), Bytes::new(PKG_WASM));
            memory.insert(file("/rastrum.sublime-syntax"), Bytes::new(PKG_SYNTAX.to_vec()));
        }
        let main = project_id("/__main__.typ");
        if virtual_main {
            memory.insert(main, Bytes::new(main_text.into_bytes()));
        }
        RWorld { root, main, memory, fonts: fonts(), read_from_disk: Default::default() }
    }

    /// The project files compilations of this world read from disk.
    pub fn dependencies(&self) -> Vec<PathBuf> {
        self.read_from_disk.lock().unwrap().iter().cloned().collect()
    }

    pub fn add_project_file(&mut self, path: &str, data: Vec<u8>) {
        self.memory.insert(project_id(path), Bytes::new(data));
    }

    pub fn set_main_path(&mut self, abs: &Path) -> Result<(), String> {
        let vpath = VirtualPath::virtualize(&self.root, abs).map_err(|_| format!("{} is outside the project root", abs.display()))?;
        self.main = RootedPath::new(VirtualRoot::Project, vpath).intern();
        Ok(())
    }

    fn read(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(b) = self.memory.get(&id) {
            return Ok(b.clone());
        }
        let rooted = id.get();
        match rooted.root() {
            VirtualRoot::Project => {
                let path = rooted.vpath().realize(&self.root).map_err(FileError::Realize)?;
                self.read_from_disk.lock().unwrap().insert(path.clone());
                std::fs::read(&path).map(Bytes::new).map_err(|_| FileError::NotFound(path))
            }
            // The user's own packages, and those Typst has downloaded.
            VirtualRoot::Package(spec) => {
                let folder = PathBuf::from(spec.namespace.as_str()).join(spec.name.as_str()).join(spec.version.to_string());
                let Some(dir) = crate::external::package_dirs().into_iter().map(|d| d.join(&folder)).find(|d| d.is_dir()) else {
                    return Err(FileError::Other(Some(
                        format!("package {spec} is not installed: rastrum's own Typst uses the packages in Typst's folders, but downloads none; install it, or typeset with `--typst`").into(),
                    )));
                };
                let path = rooted.vpath().realize(&dir).map_err(FileError::Realize)?;
                std::fs::read(&path).map(Bytes::new).map_err(|_| FileError::NotFound(path))
            }
        }
    }

    /// Compile; errors come back rendered, marked with [`crate::RENDERED`].
    pub fn compile(&self) -> Result<PagedDocument, String> {
        self.compile_raw().map_err(|errs| format!("{}{}", crate::RENDERED, errs.iter().map(|e| self.format_diag(e)).collect::<Vec<_>>().join("\n")))
    }

    /// Compile, printing warnings; the errors as Typst gives them.
    pub fn compile_raw(&self) -> Result<PagedDocument, Vec<SourceDiagnostic>> {
        let Warned { output, warnings } = typst::compile::<PagedDocument>(self);
        for w in warnings.iter() {
            eprintln!("{}", self.format_diag(w));
        }
        if let Some(d) = output.as_ref().ok().and_then(|doc| crate::fonts::missing_characters(&missing(doc))) {
            eprintln!("{}", d.render(self, crate::color()));
        }
        output.map_err(|e| e.to_vec())
    }

    /// True if the diagnostic is in code of the score: that is evaluated by
    /// the Rastrum package, or by the file that evaluates a folder's blocks.
    pub fn in_score_code(&self, d: &SourceDiagnostic) -> bool {
        let evaluates = |id: FileId| matches!(id.get().root(), VirtualRoot::Package(_)) || file_name(id).ends_with(crate::EVALUATOR);
        // (Mistakes in a file it imports are that file's.)
        d.span.id().is_some_and(evaluates)
    }

    /// Errors of a piece of Typst markup in a score in `root`: (byte range
    /// within its text, message, hints).
    pub(crate) fn markup_errors(q: &crate::MarkupQuery, root: &Path) -> Vec<(std::ops::Range<usize>, String, Vec<String>)> {
        let (prefix, text) = (q.prefix(), &q.text);
        let mut w = RWorld::new(root.to_path_buf(), String::new(), false);
        let main = crate::in_folder(&q.dir, "__main__.typ");
        w.main = project_id(&main);
        w.add_project_file(&main, format!("{prefix}{text}").into_bytes());
        for (path, module) in &q.modules {
            w.add_project_file(path, module.clone().into_bytes());
        }
        let Err(errs) = w.compile_raw_quiet() else { return vec![] };
        errs.iter()
            .filter_map(|e| {
                // One in a file it imports is reported where it is used.
                let (range, elsewhere) = if e.span.id() == Some(w.main) {
                    (w.range(e.span).unwrap_or(0..0), None)
                } else {
                    let used = e.trace.iter().find(|t| t.span.id() == Some(w.main))?;
                    (w.range(used.span).unwrap_or(0..0), w.locate(e.span))
                };
                let message = match elsewhere {
                    Some((file, _, _, line, _)) if range.start >= prefix.len() => format!("{} ({file}:{line})", e.message),
                    Some(_) => return None,
                    None => e.message.to_string(),
                };
                let r = range.start.saturating_sub(prefix.len()).min(text.len())..range.end.saturating_sub(prefix.len()).min(text.len());
                Some((r, message, e.hints.iter().map(|h| h.v.to_string()).collect()))
            })
            .collect()
    }

    fn compile_raw_quiet(&self) -> Result<PagedDocument, Vec<SourceDiagnostic>> {
        typst::compile::<PagedDocument>(self).output.map_err(|e| e.to_vec())
    }

    /// The value of the document's one `metadata` labelled `label`, as JSON;
    /// `None` if the document has errors.
    pub fn query_value(&self, label: &str) -> Option<serde_json::Value> {
        use typst::introspection::{Introspector, MetadataElem};
        let doc = self.compile_raw_quiet().ok()?;
        let label = typst::foundations::Label::new(typst::utils::PicoStr::intern(label))?;
        let found = doc.introspector().query_label(label).ok()?.to_packed::<MetadataElem>()?.value.clone();
        serde_json::to_value(found).ok()
    }

    /// A Typst diagnostic drawn like Rastrum's own, rustc-style: the span's
    /// source line, Typst's hints as `help:` and its trace as labels.
    pub fn format_diag(&self, d: &SourceDiagnostic) -> String {
        let sev = if d.severity == Severity::Error { rastrum_core::Severity::Error } else { rastrum_core::Severity::Warning };
        let mut out = rastrum_core::Diagnostic::unlocated(sev, d.message.to_string());
        if let Some((file, start, end, line, column)) = self.locate(d.span) {
            (out.file, out.start, out.end, out.line, out.column) = (file, start, end, line, column);
        }
        for t in &d.trace {
            if let Some((file, start, end, line, column)) = self.locate(t.span) {
                out.labels.push(rastrum_core::diagnostic::Label { file, start, end, line, column, message: t.v.to_string(), at: Default::default() });
            }
        }
        for h in &d.hints {
            out.help.push(h.v.to_string());
        }
        out.render(self, crate::color())
    }

    /// File, byte range, line and column of a Typst span.
    fn locate(&self, span: impl Into<typst::syntax::DiagSpan>) -> Option<(String, usize, usize, usize, usize)> {
        let span: typst::syntax::DiagSpan = span.into();
        let id = span.id()?;
        let src = self.source(id).ok()?;
        let range = self.range(span)?;
        let text = src.text();
        let start = range.start.min(text.len());
        let before = &text[..start];
        let line = before.matches('\n').count() + 1;
        let column = before[before.rfind('\n').map_or(0, |i| i + 1)..].chars().count() + 1;
        Some((file_name(id), start, range.end.min(text.len()), line, column))
    }

    fn id_of(&self, name: &str) -> Option<FileId> {
        self.memory.keys().copied().chain(std::iter::once(self.main)).find(|id| file_name(*id) == name)
    }
}

/// How a Typst file is named in diagnostics: its path, with the package for
/// package files (`@local/rastrum:0.2.0/lib.typ`).
fn file_name(id: FileId) -> String {
    let rooted = id.get();
    let path = rooted.vpath().get_with_slash().trim_start_matches('/').to_string();
    match rooted.root() {
        VirtualRoot::Project => path,
        VirtualRoot::Package(spec) => format!("{spec}/{path}"),
    }
}

impl rastrum_core::diagnostic::Files for RWorld {
    fn name(&self, file: &str) -> String {
        file.to_string()
    }
    fn text(&self, file: &str) -> Option<String> {
        let id = self.id_of(file).or_else(|| Some(project_id(&format!("/{file}"))))?;
        self.source(id).ok().map(|s| s.text().to_string())
    }
}

impl World for RWorld {
    fn library(&self) -> &LazyHash<Library> {
        library()
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        let bytes = self.read(id)?;
        let text = std::str::from_utf8(bytes.as_slice()).map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text.to_string()))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.read(id)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        let secs = crate::clock::now().as_secs() as i64;
        let hours = offset.map(|d| d.hours() as i64).unwrap_or(0);
        let days = (secs + hours * 3600).div_euclid(86_400);
        // Civil-from-days (Howard Hinnant).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        Datetime::from_ymd((if m <= 2 { y + 1 } else { y }) as i32, m, d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Characters no font has are found, in the text's order, and equations
    /// and code have fonts without the system's.
    #[test]
    fn characters_without_a_font() {
        // (The configuration is this thread's: no system fonts.)
        crate::fonts::configure_project(crate::fonts::FontConfig { ignore_system: true, ..Default::default() });
        let doc = |text: &str| RWorld::new(std::env::temp_dir(), format!("#set text(font: \"Noto Serif\")\n{text}"), true).compile_raw_quiet().unwrap();
        assert_eq!(missing(&doc("Gloria שלום #box[日本 日]")), "שלום日本");
        assert_eq!(missing(&doc("Ёлка `code` $sum_i x^2 / alpha$")), "");
        let d = crate::fonts::missing_characters("日").unwrap();
        assert!(d.help[0].contains("--font-path"), "{:?}", d.help);
    }

    /// The bundled fonts unpack to the two variable Noto families, Noto Music and
    /// the fonts Typst sets code and equations in.
    #[test]
    fn bundled_fonts_unpack() {
        let mut families: Vec<String> = crate::bundle::FONTS.iter().flat_map(|(_, p)| Font::iter(Bytes::new(unpack(p))).map(|f| f.info().family.clone())).collect();
        families.dedup();
        assert_eq!(families, ["Noto Serif", "Noto Sans", "Noto Music", "DejaVu Sans Mono", "New Computer Modern Math"]);
    }
}
