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

/// The Typst package, embedded at build time.
const PKG_LIB: &str = include_str!("../../../typst/rastrum/lib.typ");
const PKG_TOML: &str = include_str!("../../../typst/rastrum/typst.toml");
const PKG_WASM: &[u8] = include_bytes!("../../../typst/rastrum/rastrum.wasm");

/// The text fonts Rastrum ships, embedded so scores look the same
/// everywhere: Noto Serif (score text), Noto Serif Display (titles), Noto
/// Sans (tablature) and Noto Sans Display, upright and italic. They are
/// variable fonts, so every weight from 100 to 900 and every width from
/// 62.5% to 100% is available (`#set text(weight: 300, stretch: 87.5%)`).
/// See `assets/fonts/README.md`.
///
/// The files are stored compressed with zstd (see build.rs), which halves
/// what they add to the binary, and unpacked once, on first use.
macro_rules! noto {
    ($($file:literal),* $(,)?) => {
        [$(include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".ttf.zst")) as &[u8]),*]
    };
}
const BUNDLED: [&[u8]; 8] = noto![
    "NotoSerif[wdth,wght]", "NotoSerif-Italic[wdth,wght]",
    "NotoSerifDisplay[wdth,wght]", "NotoSerifDisplay-Italic[wdth,wght]",
    "NotoSans[wdth,wght]", "NotoSans-Italic[wdth,wght]",
    "NotoSansDisplay[wdth,wght]", "NotoSansDisplay-Italic[wdth,wght]",
];

/// A bundled font file, unpacked.
fn unpack(packed: &[u8]) -> Vec<u8> {
    zstd::stream::decode_all(packed).expect("bundled fonts are valid zstd")
}

fn fonts() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        // The user's fonts first, so that they win over bundled fonts of the
        // same family.
        store.extend(crate::fonts::user_fonts());
        for packed in BUNDLED {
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

pub struct RWorld {
    root: PathBuf,
    main: FileId,
    memory: HashMap<FileId, Bytes>,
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
            let spec: PackageSpec = format!("@{ns}/rastrum:0.1.0").parse().unwrap();
            let file = |p: &str| RootedPath::new(VirtualRoot::Package(spec.clone()), VirtualPath::new(p).unwrap()).intern();
            memory.insert(file("/lib.typ"), Bytes::new(PKG_LIB.as_bytes().to_vec()));
            memory.insert(file("/typst.toml"), Bytes::new(PKG_TOML.as_bytes().to_vec()));
            memory.insert(file("/rastrum.wasm"), Bytes::new(PKG_WASM.to_vec()));
        }
        let main = project_id("/__main__.typ");
        if virtual_main {
            memory.insert(main, Bytes::new(main_text.into_bytes()));
        }
        RWorld { root, main, memory, read_from_disk: Default::default() }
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
            VirtualRoot::Package(spec) => Err(FileError::Other(Some(
                format!("package {spec} is not available offline in rastrum; only @local/rastrum is bundled").into(),
            ))),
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
        output.map_err(|e| e.to_vec())
    }

    /// True if the diagnostic is in the Rastrum package's own `lib.typ`.
    pub fn in_package(&self, d: &SourceDiagnostic) -> bool {
        d.span.id().is_some_and(|id| matches!(id.get().root(), VirtualRoot::Package(_)))
    }

    /// Errors of `text` as Typst markup, evaluated with `names` (dynamics)
    /// defined: (byte range within `text`, message, hints).
    pub fn markup_errors(text: &str, names: &[String]) -> Vec<(std::ops::Range<usize>, String, Vec<String>)> {
        let mut prefix = String::new();
        for n in names {
            prefix.push_str(&format!("#let {n} = []\n"));
        }
        let main = format!("{prefix}{text}");
        let w = RWorld::new(PathBuf::from("."), main, true);
        let Err(errs) = w.compile_raw_quiet() else { return vec![] };
        errs.iter()
            .filter_map(|e| {
                let id = e.span.id().filter(|id| *id == w.main)?;
                let range = w.range(e.span).unwrap_or(0..0);
                let _ = id;
                let r = range.start.saturating_sub(prefix.len()).min(text.len())..range.end.saturating_sub(prefix.len()).min(text.len());
                Some((r, e.message.to_string(), e.hints.iter().map(|h| h.v.to_string()).collect()))
            })
            .collect()
    }

    fn compile_raw_quiet(&self) -> Result<PagedDocument, Vec<SourceDiagnostic>> {
        typst::compile::<PagedDocument>(self).output.map_err(|e| e.to_vec())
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
                out.labels.push(rastrum_core::diagnostic::Label { file, start, end, line, column, message: t.v.to_string() });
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
/// package files (`@local/rastrum:0.1.0/lib.typ`).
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
        fonts().book()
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
        fonts().font(index)
    }
    fn today(&self, offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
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

    /// The bundled fonts unpack to the four variable Noto families.
    #[test]
    fn bundled_fonts_unpack() {
        let mut families: Vec<String> = BUNDLED.iter().flat_map(|p| Font::iter(Bytes::new(unpack(p))).map(|f| f.info().family.clone())).collect();
        families.dedup();
        assert_eq!(families, ["Noto Serif", "Noto Serif Display", "Noto Sans", "Noto Sans Display"]);
    }
}
