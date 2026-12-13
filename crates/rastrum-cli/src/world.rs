//! A minimal Typst `World`: project files from disk, the Rastrum package served
//! from memory, and embedded + system fonts.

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

/// Noto Serif, Rastrum's default text font, embedded so scores look the same
/// everywhere, and Noto Sans, the default font for tablature fret numbers.
const NOTO_SERIF: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/noto-serif/NotoSerif-Regular.ttf"),
    include_bytes!("../../../assets/fonts/noto-serif/NotoSerif-Italic.ttf"),
    include_bytes!("../../../assets/fonts/noto-serif/NotoSerif-Bold.ttf"),
    include_bytes!("../../../assets/fonts/noto-serif/NotoSerif-BoldItalic.ttf"),
    include_bytes!("../../../assets/fonts/noto-sans/NotoSans-Regular.ttf"),
];

fn fonts() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        for data in NOTO_SERIF {
            store.extend(Font::iter(Bytes::new(data)).map(|f| {
                let info = f.info().clone();
                (f, info)
            }));
        }
        store.extend(typst_kit::fonts::embedded());
        store.extend(typst_kit::fonts::system());
        store
    })
}

pub struct RWorld {
    library: LazyHash<Library>,
    root: PathBuf,
    main: FileId,
    memory: HashMap<FileId, Bytes>,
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
        RWorld { library: LazyHash::new(Library::builder().build()), root, main, memory }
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
                std::fs::read(&path).map(Bytes::new).map_err(|_| FileError::NotFound(path))
            }
            VirtualRoot::Package(spec) => Err(FileError::Other(Some(
                format!("package {spec} is not available offline in rastrum; only @local/rastrum is bundled").into(),
            ))),
        }
    }

    pub fn compile(&self) -> Result<PagedDocument, String> {
        let Warned { output, warnings } = typst::compile::<PagedDocument>(self);
        for w in warnings.iter() {
            eprintln!("{}", self.format_diag(w));
        }
        output.map_err(|errs| errs.iter().map(|e| self.format_diag(e)).collect::<Vec<_>>().join("\n"))
    }

    fn format_diag(&self, d: &SourceDiagnostic) -> String {
        let kind = if d.severity == Severity::Error { "typst error" } else { "typst warning" };
        let mut s = format!("{kind}: {}", d.message);
        if let Some(id) = d.span.id() {
            if let (Ok(src), Some(range)) = (self.source(id), self.range(d.span)) {
                let text = src.text();
                let line = text[..range.start.min(text.len())].matches('\n').count() + 1;
                s.push_str(&format!("\n  --> {}:{line}", id.get().vpath().get_with_slash()));
            }
        }
        for h in &d.hints {
            s.push_str(&format!("\n  hint: {}", h.v));
        }
        s
    }
}

impl World for RWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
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
