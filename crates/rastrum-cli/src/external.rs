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
//! What only the linked compiler gives: click-to-source and the cursor
//! following in the live preview, Typst errors in a score's markup reported
//! at their place in the `.ras` file, and the in-memory incremental
//! compilation that keeps watch mode and the preview quick.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::bundle;

/// The oldest Typst whose output rastrum's package is written for.
pub const MIN_VERSION: (u32, u32) = (0, 15);

/// The package's version, as Typst documents import it (`@local/rastrum:0.1.0`).
const PKG_VERSION: &str = "0.1.0";

static CONFIGURED: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Set the Typst to run: `--typst`, else `RASTRUM_TYPST`. Call once, before
/// the first compilation.
pub fn configure(flag: Option<PathBuf>) {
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
    let base = if cfg!(target_os = "windows") {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("rastrum")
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
        (bundle::PKG_LIB, bundle::PKG_TOML, bundle::PKG_WASM).hash(&mut h);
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
            let pkg = tmp.join("packages").join(ns).join("rastrum").join(PKG_VERSION);
            std::fs::create_dir_all(&pkg).map_err(err)?;
            std::fs::write(pkg.join("lib.typ"), bundle::PKG_LIB).map_err(err)?;
            std::fs::write(pkg.join("typst.toml"), bundle::PKG_TOML).map_err(err)?;
            std::fs::write(pkg.join("rastrum.wasm"), bundle::PKG_WASM).map_err(err)?;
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
    /// The pages as SVG, once typeset.
    svgs: OnceLock<Result<Vec<String>, String>>,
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
    /// the document's root.
    pub fn generated(main: &str, files: Vec<(String, Vec<u8>)>) -> Result<Job, String> {
        let root = scratch()?;
        let job = Job { main: root.join("__main__.typ"), root: root.clone(), owned: Some(root.clone()), svgs: OnceLock::new() };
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
        Ok(job)
    }

    /// A Typst document of the user's.
    pub fn document(root: PathBuf, main: PathBuf) -> Job {
        Job { root, main, owned: None, svgs: OnceLock::new() }
    }

    /// Run `typst compile`, writing `out` (for SVG and PNG, a pattern with
    /// `{p}` for the page number). Typst's warnings are printed; its errors
    /// come back, marked as already drawn.
    fn run(&self, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
        let typst = typst()?;
        let support = support()?;
        let deps = scratch()?;
        let deps_file = deps.join("deps.json");
        let mut cmd = Command::new(typst);
        cmd.arg("--color").arg(if crate::color() { "always" } else { "never" });
        cmd.arg("compile").arg(&self.main).arg(out);
        cmd.arg("--root").arg(&self.root);
        cmd.arg("--format").arg(fmt);
        if fmt == "png" {
            cmd.arg("--ppi").arg(ppi.to_string());
        }
        cmd.arg("--package-path").arg(support.join("packages"));
        // The fonts as the linked compiler has them: the user's font paths
        // first, then the bundled Noto fonts, then the system's; not the
        // fonts Typst embeds, which rastrum does not have.
        for p in &crate::fonts::config().paths {
            cmd.arg("--font-path").arg(p);
        }
        cmd.arg("--font-path").arg(support.join("fonts"));
        cmd.arg("--ignore-embedded-fonts");
        if crate::fonts::config().ignore_system {
            cmd.arg("--ignore-system-fonts");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_typst_versions() {
        assert_eq!(parse_version("typst 0.15.1 (9dfd3a08)"), Some((0, 15, 1)));
        assert_eq!(parse_version("typst 0.16.0-rc1"), Some((0, 16, 0)));
        assert_eq!(parse_version("typst 1.0"), Some((1, 0, 0)));
        assert_eq!(parse_version("hello"), None);
    }
}
