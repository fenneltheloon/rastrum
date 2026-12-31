//! Typesetting with the `typst` command already installed, instead of the
//! Typst compiler linked into rastrum.
//!
//! A rastrum built without the `embed-typst` feature always works this way;
//! one built with it does when asked to (`--typst <PATH>` or
//! `RASTRUM_TYPST`). The engraving is the same either way: rastrum engraves
//! the score, writes the document Typst is to lay out into a scratch folder,
//! and runs `typst compile` on it, with the Rastrum package and the bundled
//! Noto fonts unpacked once into rastrum's cache folder.
//!
//! The live preview's source map is read from the SVG pages Typst writes
//! (see `srcmap`), and a score's markup is checked by running Typst on it
//! ([`markup_errors`]), so both work as with the linked compiler. What only
//! the linked compiler gives is its in-memory incremental compilation, which
//! keeps watch mode and the preview quick.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::bundle;

/// The oldest Typst whose output rastrum's package is written for.
pub const MIN_VERSION: (u32, u32) = (0, 15);

static CONFIGURED: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Whether it was `--typst` that named it.
static ASKED_FOR: OnceLock<bool> = OnceLock::new();

/// Whether this command line names the Typst to run: that goes before the one
/// that a project's pinned version has built in.
pub fn asked_for() -> bool {
    ASKED_FOR.get().copied().unwrap_or(false)
}

/// Set the Typst to run: `--typst`, else `RASTRUM_TYPST`. Call once, before
/// the first compilation.
pub fn configure(flag: Option<PathBuf>) {
    let _ = ASKED_FOR.set(flag.is_some());
    let env = std::env::var_os("RASTRUM_TYPST").filter(|v| !v.is_empty()).map(PathBuf::from);
    let _ = CONFIGURED.set(flag.or(env));
}

fn configured() -> Option<&'static PathBuf> {
    CONFIGURED.get_or_init(|| None).as_ref()
}

/// True if documents are typeset by an installed `typst`.
pub fn active() -> bool {
    !cfg!(feature = "embed-typst") || configured().is_some()
}

/// The `typst` to run.
fn program() -> PathBuf {
    configured().cloned().unwrap_or_else(|| PathBuf::from("typst"))
}

/// `typst 0.15.1 (9dfd3a08)` → (0, 15, 1).
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let v = text.split_whitespace().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut it = v.split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>());
    Some((it.next()?.ok()?, it.next()?.ok()?, it.next().and_then(Result::ok).unwrap_or(0)))
}

/// The `typst` to run, checked once: it runs and is recent enough.
fn typst() -> Result<&'static Path, String> {
    static CHECKED: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    CHECKED
        .get_or_init(|| {
            let prog = program();
            let how = if configured().is_some() { "" } else { " (or point --typst or RASTRUM_TYPST at it)" };
            let out = Command::new(&prog).arg("--version").output().map_err(|e| {
                format!(
                    "cannot run `{}`: {e}\nthis rastrum typesets with an installed Typst: install Typst {}.{} or later{how}",
                    prog.display(),
                    MIN_VERSION.0,
                    MIN_VERSION.1
                )
            })?;
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            let Some(v) = parse_version(&text) else {
                return Err(format!("`{} --version` printed `{}`, not a Typst version", prog.display(), text.trim()));
            };
            if (v.0, v.1) < MIN_VERSION {
                return Err(format!(
                    "{} is Typst {}.{}.{}; rastrum needs Typst {}.{} or later{how}",
                    prog.display(),
                    v.0,
                    v.1,
                    v.2,
                    MIN_VERSION.0,
                    MIN_VERSION.1
                ));
            }
            Ok(prog)
        })
        .as_ref()
        .map(PathBuf::as_path)
        .map_err(Clone::clone)
}

/// Where rastrum keeps what it unpacks: `RASTRUM_CACHE_DIR`, else the
/// system's cache folder.
fn cache_dir() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = env("RASTRUM_CACHE_DIR") {
        return d;
    }
    system_cache_dir().unwrap_or_else(std::env::temp_dir).join("rastrum")
}

/// The system's cache folder.
fn system_cache_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "windows") {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    }
}

/// The Rastrum package (as `@local` and `@preview`) and the bundled fonts,
/// unpacked into the cache folder the first time they are needed. The
/// folder is named after their content, so a rastrum with another package
/// unpacks its own.
fn support() -> Result<&'static Path, String> {
    static DIR: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    DIR.get_or_init(|| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (bundle::PKG_LIB, bundle::PKG_TOML, bundle::PKG_WASM, bundle::PKG_SYNTAX).hash(&mut h);
        // The fonts too, so a rastrum that bundles another set unpacks its own.
        bundle::FONTS.iter().for_each(|(name, packed)| (name, packed.len()).hash(&mut h));
        let dir = cache_dir().join(format!("typst-{}-{:016x}", env!("CARGO_PKG_VERSION"), h.finish()));
        if dir.join(".complete").is_file() {
            return Ok(dir);
        }
        let err = |e: std::io::Error| format!("cannot unpack the Rastrum package into {}: {e}", dir.display());
        // Unpack beside it, then move it into place, so that a rastrum
        // running at the same time never sees half of it.
        let tmp = dir.with_extension(format!("tmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        for ns in ["local", "preview"] {
            let pkg = tmp.join("packages").join(ns).join("rastrum").join(bundle::PKG_VERSION);
            std::fs::create_dir_all(&pkg).map_err(err)?;
            std::fs::write(pkg.join("lib.typ"), bundle::PKG_LIB).map_err(err)?;
            std::fs::write(pkg.join("typst.toml"), bundle::PKG_TOML).map_err(err)?;
            std::fs::write(pkg.join("rastrum.wasm"), bundle::PKG_WASM).map_err(err)?;
            std::fs::write(pkg.join("rastrum.sublime-syntax"), bundle::PKG_SYNTAX).map_err(err)?;
        }
        let fonts = tmp.join("fonts");
        std::fs::create_dir_all(&fonts).map_err(err)?;
        for (name, packed) in bundle::FONTS {
            std::fs::write(fonts.join(name), bundle::unpack(packed)).map_err(err)?;
        }
        std::fs::write(tmp.join(".complete"), "").map_err(err)?;
        if std::fs::rename(&tmp, &dir).is_err() {
            // Another rastrum got there first.
            let _ = std::fs::remove_dir_all(&tmp);
            if !dir.join(".complete").is_file() {
                return Err(format!("cannot unpack the Rastrum package into {}", dir.display()));
            }
        }
        Ok(dir)
    })
    .as_ref()
    .map(PathBuf::as_path)
    .map_err(Clone::clone)
}

/// Where Typst finds the user's own packages: `TYPST_PACKAGE_PATH`, else
/// `typst/packages` in the system's data folder, as Typst itself looks.
fn user_package_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = env("TYPST_PACKAGE_PATH") {
        return Some(d);
    }
    let data = if cfg!(target_os = "windows") {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    data.map(|d| d.join("typst").join("packages"))
}

/// The folders Typst finds packages in: the user's own, and those it
/// downloaded.
#[cfg_attr(not(feature = "embed-typst"), allow(dead_code))]
pub fn package_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let downloaded = env("TYPST_PACKAGE_CACHE_PATH").or_else(|| system_cache_dir().map(|d| d.join("typst").join("packages")));
    user_package_dir().into_iter().chain(downloaded).collect()
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, at)
}

#[cfg(not(any(unix, windows)))]
fn link(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(windows))]
fn link_file(target: &Path, at: &Path) -> std::io::Result<()> {
    link(target, at)
}

#[cfg(windows)]
fn link_file(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, at)
}

/// The `--package-path` to give Typst: the Rastrum package, and beside it
/// the user's own packages (`@local/…` and any other namespace), so that a
/// `.typ` document finds both. `--package-path` replaces Typst's own
/// package folder, so rastrum builds one that holds both, of links into
/// the user's folder and its own, in the cache folder; it is brought up to
/// date once per run. Without packages of the user's, or where links cannot
/// be made, it is rastrum's own.
fn package_path() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let ours = match support() {
            Ok(s) => s.join("packages"),
            Err(_) => return PathBuf::new(),
        };
        let Some(user) = user_package_dir().filter(|d| d.is_dir()) else { return ours };
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&user, &ours).hash(&mut h);
        let dir = cache_dir().join(format!("packages-{:016x}", h.finish()));
        if merged_packages(&user, &ours, &dir) { dir } else { ours }
    })
    .clone()
}

/// Make `dir` a package folder of links: every package of `user`, and
/// rastrum's own from `ours` in place of the user's same version. False if
/// links cannot be made.
fn merged_packages(user: &Path, ours: &Path, dir: &Path) -> bool {
    let entries = |d: &Path| -> Vec<(String, PathBuf)> {
        std::fs::read_dir(d).map(|r| r.flatten().filter(|e| e.path().is_dir()).map(|e| (e.file_name().to_string_lossy().to_string(), e.path())).collect()).unwrap_or_default()
    };
    // Links whose package is gone are dropped (a link to a missing folder
    // is not a folder).
    for (_, ns) in entries(dir) {
        for e in std::fs::read_dir(&ns).into_iter().flatten().flatten() {
            if std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.file_type().is_symlink()) && !e.path().exists() {
                let _ = std::fs::remove_file(e.path()).or_else(|_| std::fs::remove_dir(e.path()));
            }
        }
    }
    let place = |target: &Path, at: &Path| -> bool {
        if at.exists() {
            return true;
        }
        let _ = std::fs::create_dir_all(at.parent().unwrap_or(dir));
        link(target, at).is_ok() || at.exists()
    };
    for (ns_name, ns) in entries(user) {
        for (name, pkg) in entries(&ns) {
            let at = dir.join(&ns_name).join(&name);
            let ok = if name == "rastrum" && ours.join(&ns_name).join("rastrum").is_dir() {
                // A folder of its own: the user's versions, and ours.
                entries(&pkg).iter().all(|(v, p)| ours.join(&ns_name).join("rastrum").join(v).is_dir() || place(p, &at.join(v)))
            } else {
                place(&pkg, &at)
            };
            if !ok {
                return false;
            }
        }
    }
    for (ns_name, ns) in entries(ours) {
        for (v, p) in entries(&ns.join("rastrum")) {
            if !place(&p, &dir.join(&ns_name).join("rastrum").join(&v)) {
                return false;
            }
        }
    }
    true
}

/// The families and characters of the fonts rastrum brings (the bundled
/// Noto fonts and the font paths), read once.
fn own_fonts() -> &'static (std::collections::HashSet<String>, std::collections::HashSet<char>) {
    type Own = (std::collections::HashSet<String>, std::collections::HashSet<char>);
    static FONTS: crate::fonts::PerConfig<Own> = crate::fonts::PerConfig::new();
    FONTS.get(|| {
        let mut db = fontdb::Database::new();
        if let Ok(s) = support() {
            db.load_fonts_dir(s.join("fonts"));
        }
        for p in &crate::fonts::config().paths {
            if p.is_dir() {
                db.load_fonts_dir(p);
            } else {
                let _ = db.load_font_file(p);
            }
        }
        let (mut families, mut chars) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for face in db.faces() {
            families.extend(face.families.iter().map(|(n, _)| n.to_lowercase()));
            db.with_face_data(face.id, |data, index| {
                let Ok(f) = ttf_parser::Face::parse(data, index) else { return };
                for sub in f.tables().cmap.iter().flat_map(|c| c.subtables).filter(|s| s.is_unicode()) {
                    sub.codepoints(|cp| chars.extend(char::from_u32(cp).filter(|c| f.glyph_index(*c).is_some())));
                }
            });
        }
        (families, chars)
    })
}

/// True if a score (its engraving as the package receives it) may need the
/// system's fonts: when a font it names is not one of rastrum's own, when
/// its text has a character they lack (they fall back to the system's), or
/// when its markup or rules could ask for anything else (code that names
/// fonts, math, raw text, symbols). Leaving the system's fonts out saves
/// Typst scanning them all on every run, which with many fonts installed
/// is most of its time.
pub fn needs_system_fonts(data: &serde_json::Value) -> bool {
    use serde_json::Value;
    let (families, chars) = own_fonts();
    if chars.is_empty() {
        return true;
    }
    // Fonts the style names.
    if let Some(text) = data.pointer("/style/text").and_then(Value::as_object) {
        let named = text.iter().filter(|(k, _)| k.ends_with("font")).filter_map(|(_, v)| v.as_str());
        if named.filter(|f| !f.is_empty()).any(|f| !families.contains(&f.to_lowercase())) {
            return true;
        }
    }
    // Every piece of text: its characters, and markup that could reach
    // other fonts.
    fn walk(v: &Value, check: &mut impl FnMut(&str) -> bool) -> bool {
        match v {
            Value::String(s) => check(s),
            Value::Array(a) => a.iter().any(|v| walk(v, check)),
            Value::Object(o) => o.iter().filter(|(k, _)| !matches!(k.as_str(), "svg" | "glyphs" | "links")).any(|(_, v)| walk(v, check)),
            _ => false,
        }
    }
    let risky = ["font", "$", "`", "sym.", "emoji", "raw(", "math.", "#show", "import"];
    walk(data, &mut |s: &str| risky.iter().any(|r| s.contains(r)) || s.chars().any(|c| !c.is_whitespace() && !c.is_control() && !chars.contains(&c)))
}

/// A fresh scratch folder, removed with the job.
fn scratch() -> Result<PathBuf, String> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("rastrum-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// A document for `typst compile`: its main file and project root.
pub struct Job {
    root: PathBuf,
    main: PathBuf,
    /// The scratch folder this job wrote, if any.
    owned: Option<PathBuf>,
    /// The score's folder, whose files the scratch folder links to.
    project: Option<PathBuf>,
    /// The pages as SVG, once typeset.
    svgs: OnceLock<Result<Vec<String>, String>>,
    /// Load the system's fonts (see [`needs_system_fonts`]).
    system_fonts: bool,
    /// Explains an error Typst reports inside the Rastrum package: the
    /// score's own mistakes, at their place in the score (E0204).
    on_package_error: Option<Box<dyn Fn() -> Option<String>>>,
    /// Impose the pages as a booklet (`page.binding: booklet`).
    booklet: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(d) = &self.owned {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

impl Job {
    /// A document made by rastrum: `main` and its `files` (paths from the
    /// root, like `/__rastrum__.json`), written to a scratch folder that is
    /// the document's root. With Typst code of the score's in `folders` of
    /// its folder `project`, that has links to the project's files, for what
    /// the code imports and reads.
    pub fn generated(main: &str, files: Vec<(String, Vec<u8>)>, folders: &[String], project: &Path) -> Result<Job, String> {
        let root = scratch()?;
        let job = Job { main: root.join("__main__.typ"), root: root.clone(), owned: Some(root.clone()), project: (!folders.is_empty()).then(|| project.to_path_buf()), svgs: OnceLock::new(), system_fonts: true, on_package_error: None, booklet: false };
        let write = |rel: &str, data: &[u8]| -> Result<(), String> {
            let p = root.join(rel.trim_start_matches('/'));
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&p, data).map_err(|e| format!("cannot write {}: {e}", p.display()))
        };
        write("__main__.typ", main.as_bytes())?;
        for (rel, data) in files {
            write(&rel, &data)?;
        }
        if !folders.is_empty() {
            link_project(&root, project, folders)?;
        }
        Ok(job)
    }

    /// A Typst document of the user's.
    pub fn document(root: PathBuf, main: PathBuf) -> Job {
        Job { root, main, owned: None, project: None, svgs: OnceLock::new(), system_fonts: true, on_package_error: None, booklet: false }
    }

    /// Typeset without the system's fonts, which the document does not need.
    pub fn without_system_fonts(mut self) -> Job {
        self.system_fonts = false;
        self
    }

    /// Write the pages imposed as a booklet, two to a sheet (see
    /// `doc::impose_booklet`): Typst typesets the pages to a PDF, then a
    /// second document places them with the package's `booklet` function.
    pub fn booklet(mut self, on: bool) -> Job {
        self.booklet = on;
        self
    }

    /// Explain errors Typst reports inside the Rastrum package with `f`.
    pub fn on_package_error(mut self, f: Box<dyn Fn() -> Option<String>>) -> Job {
        self.on_package_error = Some(f);
        self
    }

    /// Typeset to a PDF, for its errors alone: Typst's output, uncoloured and
    /// not printed.
    #[cfg_attr(feature = "embed-typst", allow(dead_code))]
    fn run_plain(&self, out: &Path) -> Result<(), String> {
        let typst = typst()?;
        let support = support()?;
        let mut cmd = Command::new(typst);
        cmd.arg("--color").arg("never").arg("compile").arg(&self.main).arg(out).arg("--root").arg(&self.root);
        cmd.arg("--package-path").arg(package_path()).arg("--font-path").arg(support.join("fonts")).arg("--ignore-embedded-fonts");
        // Fonts do not change what is an error; scanning the system's is slow.
        cmd.arg("--ignore-system-fonts").arg("--diagnostic-format").arg("human");
        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }

    /// Run `typst compile`, writing `out` (for SVG and PNG, a pattern with
    /// `{p}` for the page number). Typst's warnings are printed; its errors
    /// come back, marked as already drawn. A booklet is typeset to a PDF of
    /// its pages first, and those are imposed into `out`.
    fn run(&self, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
        if !self.booklet {
            return self.compile(&self.main, out, fmt, ppi);
        }
        let pages = self.root.join("__pages__.pdf");
        self.compile(&self.main, &pages, "pdf", ppi)?;
        let n = self.query_pages()?;
        let sheets = self.root.join("__booklet__.typ");
        let doc = format!("#import \"@local/rastrum:{}\": booklet\n#booklet(read(\"/__pages__.pdf\", encoding: none), pages: {n})\n", bundle::PKG_VERSION);
        std::fs::write(&sheets, doc).map_err(|e| format!("cannot write {}: {e}", sheets.display()))?;
        let result = self.compile(&sheets, out, fmt, ppi);
        let _ = std::fs::remove_file(&sheets);
        let _ = std::fs::remove_file(&pages);
        result
    }

    /// `typst compile` or `typst query` of `main`, with the project root,
    /// the packages and the fonts as the linked compiler has them.
    fn command(&self, sub: &str, main: &Path) -> Result<Command, String> {
        let typst = typst()?;
        let support = support()?;
        let mut cmd = Command::new(typst);
        cmd.arg("--color").arg(if crate::color() { "always" } else { "never" });
        cmd.arg(sub).arg(main);
        cmd.arg("--root").arg(&self.root);
        cmd.arg("--package-path").arg(package_path());
        // The fonts as the linked compiler has them: the user's font paths
        // first, then the bundled Noto fonts, then the system's; not the
        // fonts Typst embeds, which rastrum does not have.
        for p in &crate::fonts::config().paths {
            cmd.arg("--font-path").arg(p);
        }
        cmd.arg("--font-path").arg(support.join("fonts"));
        cmd.arg("--ignore-embedded-fonts");
        if crate::fonts::config().ignore_system || !self.system_fonts {
            cmd.arg("--ignore-system-fonts");
        }
        Ok(cmd)
    }

    /// How many pages a booklet has, padded: the package records it at the
    /// end of the document.
    fn query_pages(&self) -> Result<usize, String> {
        let text = self.query("<rastrum-booklet-pages>")?;
        text.trim().parse().map_err(|_| format!("cannot count the booklet's pages: `{}`", text.trim()))
    }

    /// The value of the document's one `metadata` that `selector` finds, as
    /// JSON.
    pub fn query(&self, selector: &str) -> Result<String, String> {
        let mut cmd = self.command("query", &self.main)?;
        cmd.arg(selector).arg("--field").arg("value").arg("--one");
        let output = cmd.output().map_err(|e| format!("cannot run `typst query`: {e}"))?;
        if !output.status.success() {
            return Err(format!("`typst query` failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn compile(&self, main: &Path, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
        let typst = typst()?;
        let deps = scratch()?;
        let deps_file = deps.join("deps.json");
        let mut cmd = self.command("compile", main)?;
        cmd.arg(out);
        cmd.arg("--format").arg(fmt);
        if fmt == "png" {
            cmd.arg("--ppi").arg(ppi.to_string());
        }
        cmd.arg("--deps").arg(&deps_file).arg("--deps-format").arg("json");
        let output = cmd.output().map_err(|e| format!("cannot run `{}`: {e}", typst.display()))?;
        let _ = std::fs::read(&deps_file).map(|d| self.record_deps(&d));
        let _ = std::fs::remove_dir_all(&deps);
        let stderr = String::from_utf8_lossy(&output.stderr).trim_end().to_string();
        if output.status.success() {
            if !stderr.is_empty() {
                eprintln!("{stderr}");
            }
            Ok(())
        } else if let Some(explained) = self.on_package_error.as_ref().filter(|_| stderr.contains("@local/rastrum:") || stderr.contains(crate::EVALUATOR)).and_then(|f| f()) {
            Err(explained)
        } else if stderr.is_empty() {
            Err(format!("`{}` failed ({})", typst.display(), output.status))
        } else {
            Err(format!("{}{stderr}", crate::RENDERED))
        }
    }

    /// Tell watch mode which of the user's files Typst read.
    fn record_deps(&self, json: &[u8]) {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return };
        let inputs = v.get("inputs").and_then(|i| i.as_array()).cloned().unwrap_or_default();
        let support = support().ok();
        let files = inputs
            .iter()
            .filter_map(|p| p.as_str().map(PathBuf::from))
            // (Links to the score's files.)
            .map(|p| match (&self.owned, &self.project) {
                (Some(o), Some(dir)) => p.strip_prefix(o).ok().map(|rel| dir.join(rel)).filter(|p| p.is_file()).unwrap_or(p),
                _ => p,
            })
            .filter(|p| self.owned.as_ref().is_none_or(|o| !p.starts_with(o)))
            .filter(|p| support.is_none_or(|s| !p.starts_with(s)));
        crate::watch::depend_on(files);
    }

    /// Typeset and write the pages to `out` in `fmt`: one file for PDF; for
    /// SVG and PNG one file per page, numbered `name-1.svg`, … when there
    /// are several.
    pub fn export(&self, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
        if fmt == "pdf" {
            return self.run(out, fmt, ppi);
        }
        self.with_pages(fmt, ppi, |pages| {
            for (i, page) in pages.iter().enumerate() {
                let to = crate::doc::numbered(out, fmt, i, pages.len());
                std::fs::copy(page, &to).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
            }
            Ok(())
        })
    }

    /// Typeset each page to an SVG (once: later calls return the same).
    pub fn svgs(&self) -> Result<Vec<String>, String> {
        self.svgs
            .get_or_init(|| self.with_pages("svg", 0.0, |pages| pages.iter().map(|p| std::fs::read_to_string(p).map_err(|e| e.to_string())).collect()))
            .clone()
    }

    /// Typeset each page into a scratch folder and hand the files, in
    /// order, to `f`; the folder is removed afterwards.
    fn with_pages<T>(&self, fmt: &str, ppi: f64, f: impl FnOnce(&[PathBuf]) -> Result<T, String>) -> Result<T, String> {
        let dir = scratch()?;
        let result = (|| {
            self.run(&dir.join(format!("page-{{p}}.{fmt}")), fmt, ppi)?;
            let mut pages: Vec<(u32, PathBuf)> = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let n = name.strip_prefix("page-")?.split('.').next()?.parse().ok()?;
                    Some((n, e.path()))
                })
                .collect();
            pages.sort();
            f(&pages.into_iter().map(|(_, p)| p).collect::<Vec<_>>())
        })();
        let _ = std::fs::remove_dir_all(&dir);
        result
    }
}

/// Make the files of `project` readable from the document root `root`: links
/// to what is in it and in its `folders`, which are folders in `root` too, as
/// rastrum writes files of its own into them.
fn link_project(root: &Path, project: &Path, folders: &[String]) -> Result<(), String> {
    let project = std::fs::canonicalize(project).map_err(|e| format!("cannot read {}: {e}", project.display()))?;
    // Every folder on the way to one with Typst code.
    let mut dirs = std::collections::BTreeSet::from([PathBuf::new()]);
    for f in folders.iter().filter(|f| !f.starts_with("..")) {
        dirs.extend(Path::new(f).ancestors().map(Path::to_path_buf));
    }
    for d in &dirs {
        let at = root.join(d);
        std::fs::create_dir_all(&at).map_err(|e| format!("cannot create {}: {e}", at.display()))?;
        for e in std::fs::read_dir(project.join(d)).into_iter().flatten().flatten() {
            let to = at.join(e.file_name());
            if dirs.contains(&d.join(e.file_name())) || to.exists() {
                continue;
            }
            let from = e.path();
            // Without links, files are copied.
            let _ = if from.is_dir() { link(&from, &to) } else { link_file(&from, &to).or_else(|_| std::fs::copy(&from, &to).map(drop)) };
        }
    }
    Ok(())
}

/// The Typst errors of each piece of markup (see `markup_errors_all` in
/// main), checked with the installed Typst: each piece is a file of its own,
/// all included by one document. Typst stops at the first piece that fails,
/// so that piece is set aside and the rest checked again, until they pass.
/// `None` if Typst cannot be run (typesetting reports it).
#[cfg_attr(feature = "embed-typst", allow(dead_code))]
pub(crate) fn markup_errors(queries: &[crate::MarkupQuery], project: &Path) -> Option<Vec<Vec<crate::MarkupError>>> {
    let mut out = vec![vec![]; queries.len()];
    if queries.is_empty() {
        return Some(out);
    }
    let Ok(root) = scratch() else { return None };
    let _cleanup = Cleanup(root.clone());
    let modules: std::collections::BTreeMap<&str, &str> = queries.iter().flat_map(|q| &q.modules).map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let folders: std::collections::BTreeSet<String> = queries
        .iter()
        .filter(|q| q.reads)
        .map(|q| q.dir.clone())
        .chain(modules.keys().map(|p| p.trim_start_matches('/').rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string())))
        .collect();
    if !folders.is_empty() {
        link_project(&root, project, &folders.into_iter().collect::<Vec<_>>()).ok()?;
    }
    let write = |path: &str, text: String| std::fs::write(root.join(path.trim_start_matches('/')), text).ok();
    for (path, text) in modules {
        write(path, text.to_string())?;
    }
    let path = |i: usize| crate::in_folder(&queries[i].dir, &format!("__rastrum_s{i}.typ"));
    let mut prefixes = vec![];
    for (i, q) in queries.iter().enumerate() {
        let prefix = q.prefix();
        write(&path(i), format!("{prefix}{}", q.text))?;
        prefixes.push(prefix);
    }
    let mut pending: Vec<usize> = (0..queries.len()).collect();
    while !pending.is_empty() {
        let main: String = pending.iter().map(|i| format!("#include {}\n", crate::quoted(&path(*i)))).collect();
        let job = Job { root: root.clone(), main: root.join("__main__.typ"), owned: None, project: None, svgs: OnceLock::new(), system_fonts: true, on_package_error: None, booklet: false };
        if std::fs::write(&job.main, main).is_err() {
            return None;
        }
        let Err(stderr) = job.run_plain(&root.join("out.pdf")) else { break };
        let mut failed = vec![];
        for e in parse_errors(&stderr) {
            let Some(i) = e.file.rsplit(['/', '\\']).next().and_then(|f| f.strip_prefix("__rastrum_s")?.strip_suffix(".typ")?.parse::<usize>().ok()) else { continue };
            let (Some(q), Some(prefix)) = (queries.get(i), prefixes.get(i)) else { continue };
            let text = format!("{prefix}{}", q.text);
            let prefix = prefix.len();
            let start = offset_of(&text, e.line, e.column);
            let end = text[start..].char_indices().nth(e.width).map_or(text.len(), |(o, _)| start + o);
            let r = start.saturating_sub(prefix).min(q.text.len())..end.saturating_sub(prefix).min(q.text.len());
            out[i].push((r, e.message, e.hints));
            failed.push(i);
        }
        if failed.is_empty() {
            return None;
        }
        pending.retain(|i| !failed.contains(i));
    }
    Some(out)
}

/// Removes a folder when dropped.
#[cfg_attr(feature = "embed-typst", allow(dead_code))]
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An error as Typst prints it for people (`--diagnostic-format human`).
#[cfg_attr(feature = "embed-typst", allow(dead_code))]
#[derive(Debug, PartialEq)]
struct PrintedError {
    message: String,
    file: String,
    /// From 1.
    line: usize,
    /// From 1, in characters.
    column: usize,
    /// How many characters the carets mark.
    width: usize,
    hints: Vec<String>,
}

/// The errors in Typst's output, with the place each points at.
#[cfg_attr(feature = "embed-typst", allow(dead_code))]
fn parse_errors(stderr: &str) -> Vec<PrintedError> {
    let mut out: Vec<PrintedError> = vec![];
    let mut current: Option<PrintedError> = None;
    let mut located = false;
    let mut carets = false;
    for line in stderr.lines() {
        if let Some(msg) = line.strip_prefix("error: ") {
            out.extend(current.take().filter(|e| !e.file.is_empty()));
            current = Some(PrintedError { message: msg.trim().to_string(), file: String::new(), line: 0, column: 0, width: 1, hints: vec![] });
            located = false;
            carets = false;
            continue;
        }
        if line.starts_with("warning: ") {
            out.extend(current.take().filter(|e| !e.file.is_empty()));
            continue;
        }
        let Some(e) = current.as_mut() else { continue };
        let t = line.trim();
        if let Some(place) = t.strip_prefix("┌─ ") {
            if located {
                continue;
            }
            // path:line:column; the path may hold colons itself.
            let mut parts = place.rsplitn(3, ':');
            let (col, ln, file) = (parts.next(), parts.next(), parts.next());
            if let (Some(col), Some(ln), Some(file)) = (col, ln, file) {
                e.column = col.trim().parse().unwrap_or(1);
                e.line = ln.trim().parse().unwrap_or(1);
                e.file = file.to_string();
                located = true;
            }
        } else if let Some(h) = t.strip_prefix("= hint: ") {
            e.hints.push(h.to_string());
        } else if let Some(after) = t.strip_prefix('│') {
            // The carets under the source line: where they start is the
            // column, as the line after `│ ` shows it.
            let marks = after.trim();
            if located && !carets && !marks.is_empty() && marks.chars().all(|c| c == '^') {
                e.column = after.chars().skip(1).take_while(|c| *c == ' ').count() + 1;
                e.width = marks.chars().count();
                carets = true;
            }
        }
    }
    out.extend(current.filter(|e| !e.file.is_empty()));
    out
}

/// The byte offset of a line and column (from 1, in characters).
#[cfg_attr(feature = "embed-typst", allow(dead_code))]
fn offset_of(text: &str, line: usize, column: usize) -> usize {
    let start = text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum::<usize>().min(text.len());
    text[start..].char_indices().nth(column.saturating_sub(1)).map_or(text.len(), |(o, _)| start + o)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scores in rastrum's own fonts skip the system's; others do not.
    #[test]
    fn system_fonts_only_when_needed() {
        if support().is_err() {
            return;
        }
        let plain = serde_json::json!({ "style": { "text": { "font": "Noto Serif", "tab-font": "Noto Sans", "display-font": "" } }, "header": { "title": "Minuet in G — Allegro" }, "systems": [{ "svg": "/x.svg", "texts": [{ "text": "*dolce* ç ß ñ Ж" }] }] });
        assert!(!needs_system_fonts(&plain));
        let with = |path: &str, v: serde_json::Value| {
            let mut d = plain.clone();
            *d.pointer_mut(path).unwrap() = v;
            d
        };
        assert!(needs_system_fonts(&with("/style/text/font", "EB Garamond".into())));
        assert!(needs_system_fonts(&with("/header/title", "夜曲".into())));
        assert!(needs_system_fonts(&with("/header/title", "#text(font: \"X\")[a]".into())));
        assert!(needs_system_fonts(&with("/header/title", "$x^2$".into())));
    }

    /// The user's packages and rastrum's are found in one folder.
    #[test]
    #[cfg(unix)]
    fn user_packages_beside_ours() {
        let base = std::env::temp_dir().join(format!("rastrum-pkgs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (user, ours) = (base.join("user"), base.join("ours"));
        for d in [user.join("local/mine/1.0.0"), user.join("local/rastrum/0.0.9"), user.join("local/rastrum/0.1.0"), user.join("acme/tool/2.0.0"), ours.join("local/rastrum/0.1.0"), ours.join("preview/rastrum/0.1.0")] {
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("typst.toml"), d.display().to_string()).unwrap();
        }
        let merged = base.join("merged");
        assert!(merged_packages(&user, &ours, &merged));
        let read = |p: &str| std::fs::read_to_string(merged.join(p).join("typst.toml")).unwrap();
        assert_eq!(read("local/mine/1.0.0"), user.join("local/mine/1.0.0").display().to_string());
        assert_eq!(read("acme/tool/2.0.0"), user.join("acme/tool/2.0.0").display().to_string());
        assert_eq!(read("local/rastrum/0.0.9"), user.join("local/rastrum/0.0.9").display().to_string());
        assert_eq!(read("local/rastrum/0.1.0"), ours.join("local/rastrum/0.1.0").display().to_string());
        assert_eq!(read("preview/rastrum/0.1.0"), ours.join("preview/rastrum/0.1.0").display().to_string());
        // A package the user removes goes; one added comes.
        std::fs::remove_dir_all(user.join("acme/tool")).unwrap();
        std::fs::create_dir_all(user.join("local/new/0.1.0")).unwrap();
        assert!(merged_packages(&user, &ours, &merged));
        assert!(!merged.join("acme/tool").exists() && merged.join("local/new/0.1.0").is_dir());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reads_printed_errors() {
        let printed = "warning: unknown font\n  ┌─ a.typ:1:1\n  │\n\nerror: unknown variable: foo\n   ┌─ ../../tmp/x/s3.typ:2:5\n   │\n 2 │ ab  foo\n   │      ^^^\n   │\n   = hint: did you mean `for`?\n\nerror: elsewhere\n";
        let errs = parse_errors(printed);
        assert_eq!(errs, vec![PrintedError { message: "unknown variable: foo".into(), file: "../../tmp/x/s3.typ".into(), line: 2, column: 6, width: 3, hints: vec!["did you mean `for`?".into()] }]);
        assert_eq!(offset_of("ab\ncdé f", 2, 5), 8);
    }

    #[test]
    fn reads_typst_versions() {
        assert_eq!(parse_version("typst 0.15.1 (9dfd3a08)"), Some((0, 15, 1)));
        assert_eq!(parse_version("typst 0.16.0-rc1"), Some((0, 16, 0)));
        assert_eq!(parse_version("typst 1.0"), Some((1, 0, 0)));
        assert_eq!(parse_version("hello"), None);
    }
}
