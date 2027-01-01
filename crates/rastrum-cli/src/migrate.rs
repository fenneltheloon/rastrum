//! `rastrum migrate` for a project that is pinned to an older version: moves
//! the pin in `rastrum.toml` to this version, and changes with it what would
//! no longer work.
//!
//! - Imports of the Rastrum package in the project's Typst code get this
//!   version of it.
//! - Errors that this version finds in the score and has one fix for are
//!   fixed.
//! - A Typst package that the score uses and that fails in this version's
//!   Typst gets its newest version for it, if the score works with that.
//!   Other packages keep the version the project asks for.
//!
//! All of it is tried on texts in memory (see `overlay`), and written at the
//! end. What is left to do by hand is reported.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use rastrum_core::Options;

use crate::{bundle, overlay, versions, Args, Project};

/// A file that changes: its text before and now, and what changed in it.
struct Change {
    before: String,
    now: String,
    what: Vec<String>,
}

#[derive(Default)]
struct Changes(BTreeMap<PathBuf, Change>);

impl Changes {
    fn text(&self, path: &Path) -> Option<String> {
        self.0.get(path).map(|c| c.now.clone()).or_else(|| std::fs::read_to_string(path).ok())
    }

    fn set(&mut self, path: &Path, text: String, what: String) {
        let Some(before) = self.text(path) else { return };
        overlay::set(path, Some(text.clone()));
        let c = self.0.entry(path.to_path_buf()).or_insert_with(|| Change { before, now: String::new(), what: vec![] });
        c.now = text;
        c.what.push(what);
    }

    /// Every version of the package `@<space>/<name>` that the files import
    /// becomes `to`; with `from`, only that one.
    fn package(&mut self, files: &[PathBuf], space: &str, name: &str, from: Option<&str>, to: &str) {
        for f in files {
            let Some(text) = self.text(f) else { continue };
            let found: Vec<(Range<usize>, String)> = imports(&text).into_iter().filter(|i| i.space == space && i.name == name && i.version != to && from.map_or(true, |v| v == i.version)).map(|i| (i.at, i.version)).collect();
            if found.is_empty() {
                continue;
            }
            let old: BTreeSet<&str> = found.iter().map(|(_, v)| v.as_str()).collect();
            let what = format!("@{space}/{name}:{} → {to}", old.into_iter().collect::<Vec<_>>().join(", "));
            let mut new = text.clone();
            for (at, _) in found.iter().rev() {
                new.replace_range(at.clone(), to);
            }
            self.set(f, new, what);
        }
    }
}

/// An import of a Typst package, and where its version is written.
#[derive(Debug, PartialEq)]
struct Import {
    space: String,
    name: String,
    version: String,
    at: Range<usize>,
}

/// The packages a text names: `@preview/cetz:0.4.0`.
fn imports(text: &str) -> Vec<Import> {
    let word = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_').len();
    let number = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').len();
    text.match_indices('@')
        .filter_map(|(i, _)| {
            let space = i + 1..i + 1 + word(&text[i + 1..]);
            let rest = text[space.end..].strip_prefix('/')?;
            let name = space.end + 1..space.end + 1 + word(rest);
            let rest = text[name.end..].strip_prefix(':')?;
            // (A dot after it ends a sentence.)
            let version = rest[..number(rest)].trim_end_matches('.');
            let at = name.end + 1..name.end + 1 + version.len();
            (version.matches('.').count() == 2).then(|| Import { space: text[space].into(), name: text[name].into(), version: version.into(), at })
        })
        .collect()
}

/// The version a pin becomes: as exact as it was.
fn new_pin(old: &str) -> String {
    versions::OWN.split(['-', '+']).next().unwrap_or(versions::OWN).split('.').take(old.split('.').count()).collect::<Vec<_>>().join(".")
}

/// Where the pin is written in a `rastrum.toml`, with its quotes.
fn place(text: &str) -> Option<Range<usize>> {
    toml_edit::ImDocument::parse(text).ok()?.get("project")?.get("rastrum")?.span()
}

/// The scores and Typst documents in a project's folder.
fn sources(dir: &Path, skip: Option<&Path>, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden || p.is_symlink() || skip.is_some_and(|s| crate::project::same_file(s, &p)) {
            continue;
        }
        if p.is_dir() {
            // (A project in it has a pin of its own.)
            if depth > 0 && !p.join("rastrum.toml").is_file() {
                sources(&p, skip, depth - 1, out);
            }
        } else if p.extension().is_some_and(|e| e == "ras" || e == "typ") {
            out.push(p);
        }
    }
}

/// Move the project that `config` configures from `pin` to this version.
pub fn run(args: &Args, config: &Path, pin: &str) -> Result<(), String> {
    let own = versions::OWN;
    if versions::matches(pin, own) {
        eprintln!("{} is for Rastrum {pin}, which this is: nothing to change", config.display());
        return Ok(());
    }
    if versions::newer(pin) {
        return Err(format!("{} is for Rastrum {pin}, and this is {own}: only a newer version can migrate it", config.display()));
    }
    let config = crate::project::canonical(config);
    let root = config.parent().unwrap_or(Path::new("."));
    let text = std::fs::read_to_string(&config).map_err(|e| format!("cannot read {}: {e}", config.display()))?;
    let at = place(&text).ok_or_else(|| format!("cannot find `rastrum` in {}", config.display()))?;
    let mut files = vec![];
    let output = toml::from_str::<crate::Config>(&text).ok().and_then(|c| c.project.output).map(|o| root.join(o));
    sources(root, output.as_deref(), 8, &mut files);

    let mut changes = Changes::default();
    let to = new_pin(pin);
    let mut moved = text.clone();
    moved.replace_range(at, &format!("\"{to}\""));
    changes.set(&config, moved, format!("rastrum {pin} → {to}"));
    for space in ["preview", "local"] {
        changes.package(&files, space, "rastrum", None, bundle::PKG_VERSION);
    }

    let loud = crate::QUIET.swap(true, Ordering::Relaxed);
    crate::fonts::configure_project(args.font_config());
    let left = fix(args, &mut changes).and_then(|left| match left {
        Some(l) => Ok(Some(l)),
        None => packages(args, &files, &mut changes),
    });
    crate::QUIET.store(loud, Ordering::Relaxed);
    let left = left?;

    for (path, c) in &changes.0 {
        overlay::set(path, None);
        if c.before == c.now {
            continue;
        }
        if !args.dry_run {
            std::fs::write(path, &c.now).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        eprintln!("{}:", path.strip_prefix(root).unwrap_or(path).display());
        c.what.iter().for_each(|w| eprintln!("  {w}"));
    }
    if args.dry_run {
        eprintln!("nothing was written (--dry-run)");
    }
    match left {
        Some(errors) => {
            eprintln!("\n{}\n", errors.trim_end());
            Err(format!("Rastrum {own} has no fix for these errors: correct them by hand"))
        }
        None => {
            eprintln!("{} Rastrum {to}: compare the pages with the old ones", if args.dry_run { "the project would work with" } else { "the project is for" });
            Ok(())
        }
    }
}

/// Fix the errors that have one fix. Returns those that are left, as the
/// command line shows them.
fn fix(args: &Args, changes: &mut Changes) -> Result<Option<String>, String> {
    let mut least = usize::MAX;
    loop {
        let project = Project::open(args)?;
        let opts = project.with_music_font(&Options { style: serde_json::Value::Object(args.style.clone()), ..Default::default() });
        let mut errors = rastrum_core::check_project_with(&project.src, &|p: &str| project.load(p), &opts);
        errors.retain(|d| d.is_error());
        if errors.is_empty() {
            return Ok(None);
        }
        let shown = || Some(rastrum_core::diagnostic::render_all(&errors, &project, crate::color()));
        // Each round must leave fewer errors.
        if errors.len() >= least {
            return Ok(shown());
        }
        least = errors.len();
        let mut fixes: Vec<_> = errors.iter().filter_map(|d| <&[_; 1]>::try_from(&d.suggestions[..]).ok()).map(|[s]| s).collect();
        fixes.sort_by(|a, b| (&a.file, b.start).cmp(&(&b.file, a.start)));
        let mut last: Option<(&str, usize)> = None;
        let mut any = false;
        for s in fixes {
            // From the end of each file, and none inside another.
            if last.is_some_and(|(f, start)| f == s.file && s.end > start) {
                continue;
            }
            let path = crate::project::canonical(&if s.file.is_empty() { project.path.clone() } else { project.dir().join(&s.file) });
            let Some(mut text) = changes.text(&path) else { continue };
            let Some(old) = text.get(s.start..s.end).map(str::to_string) else { continue };
            text.replace_range(s.start..s.end, &s.replacement);
            changes.set(&path, text, format!("line {}: `{old}` → `{}` ({})", s.line, s.replacement, s.message));
            last = Some((&s.file, s.start));
            any = true;
        }
        if !any {
            return Ok(shown());
        }
    }
}

/// Typeset the full score, and give the packages that fail a version that
/// does not. Returns the errors that are left.
fn packages(args: &Args, files: &[PathBuf], changes: &mut Changes) -> Result<Option<String>, String> {
    let typeset = || crate::document(args).and_then(|d| d.layout().map(drop)).map_err(|e| crate::watch::shown(&e));
    let Err(mut errors) = typeset() else { return Ok(None) };
    let mut tried: BTreeSet<String> = BTreeSet::new();
    loop {
        let broken = imports(&errors).into_iter().find(|i| i.space == "preview" && i.name != "rastrum" && !tried.contains(&i.name));
        let Some(p) = broken else { return Ok(Some(errors)) };
        tried.insert(p.name.clone());
        let newest = match newest(&p.name) {
            Ok(Some(v)) if v != p.version => v,
            Ok(_) => continue,
            Err(e) => return Ok(Some(format!("{errors}\n(cannot look for a newer {}: {e})", p.name))),
        };
        if let Err(e) = install(&p.name, &newest) {
            return Ok(Some(format!("{errors}\n(cannot install {} {newest}: {e})", p.name)));
        }
        let before: Vec<(PathBuf, String, usize)> = changes.0.iter().map(|(p, c)| (p.clone(), c.now.clone(), c.what.len())).collect();
        changes.package(files, "preview", &p.name, Some(&p.version), &newest);
        match typeset() {
            Ok(()) => return Ok(None),
            // Others are broken too; this one no longer is.
            Err(e) if !imports(&e).iter().any(|i| i.name == p.name) => errors = e,
            Err(_) => {
                // The newest is no better: leave it as it was.
                changes.0.retain(|path, c| match before.iter().find(|(b, ..)| b == path) {
                    Some((_, text, n)) => {
                        c.now = text.clone();
                        c.what.truncate(*n);
                        overlay::set(path, Some(text.clone()));
                        true
                    }
                    None => {
                        overlay::set(path, None);
                        false
                    }
                });
            }
        }
    }
}

/// Typst's packages, as they are published.
const PACKAGES: &str = "https://packages.typst.org/preview";

/// The newest version of a package that works with this Typst.
fn newest(name: &str) -> Result<Option<String>, String> {
    let file = std::env::temp_dir().join(format!("rastrum-packages-{}.json", std::process::id()));
    let list = versions::download(&format!("{PACKAGES}/index.json"), &file).and_then(|()| std::fs::read(&file).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&file);
    let list: serde_json::Value = serde_json::from_slice(&list?).map_err(|e| e.to_string())?;
    Ok(newest_of(name, &list, crate::external::MIN_VERSION))
}

fn newest_of(name: &str, list: &serde_json::Value, (major, minor): (u32, u32)) -> Option<String> {
    let number = |v: &str| -> Vec<u64> { v.split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    let fits = |p: &serde_json::Value| p["compiler"].as_str().map_or(true, |c| number(c)[..] <= [major as u64, minor as u64, u64::MAX][..]);
    list.as_array()?.iter().filter(|p| p["name"] == name && fits(p)).filter_map(|p| p["version"].as_str()).max_by_key(|v| number(v)).map(str::to_string)
}

/// Put a package where Typst keeps those it downloads, unless it is there.
fn install(name: &str, version: &str) -> Result<(), String> {
    let of = |d: &PathBuf| d.join("preview").join(name).join(version);
    let dirs = crate::external::package_dirs();
    if dirs.iter().any(|d| of(d).is_dir()) {
        return Ok(());
    }
    let to = dirs.last().map(of).ok_or("Typst has no folder for packages")?;
    let work = to.with_file_name(format!(".{version}-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let archive = to.with_file_name(format!(".{version}-{}.tar.gz", std::process::id()));
    let done = versions::download(&format!("{PACKAGES}/{name}-{version}.tar.gz"), &archive).and_then(|()| versions::unpack(&archive, &work)).and_then(|()| std::fs::rename(&work, &to).map_err(|e| format!("cannot write {}: {e}", to.display())));
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(&work);
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_packages_a_text_names() {
        let text = "#import \"@preview/cetz:0.4.0\": *\nmail@example.com @local/my-pkg:1.2.3. @preview/x:1";
        let found: Vec<String> = imports(text).iter().map(|i| format!("{}/{}={}", i.space, i.name, &text[i.at.clone()])).collect();
        assert_eq!(found, ["preview/cetz=0.4.0", "local/my-pkg=1.2.3"]);
        // As Typst's errors name a file of one.
        assert_eq!(imports("(@preview/cetz:0.4.0/src/lib.typ:3)")[0].version, "0.4.0");
    }

    #[test]
    fn the_newest_package_is_one_for_this_typst() {
        let list = json!([{ "name": "a", "version": "0.9.0" }, { "name": "a", "version": "0.10.0", "compiler": "0.15.1" }, { "name": "a", "version": "0.11.0", "compiler": "0.16.0" }, { "name": "b", "version": "2.0.0" }]);
        assert_eq!(newest_of("a", &list, (0, 15)).as_deref(), Some("0.10.0"));
        assert_eq!(newest_of("c", &list, (0, 15)), None);
    }

    /// (The pin of this test is one that no release has.)
    #[test]
    fn moves_a_project_to_this_version() {
        let dir = std::env::temp_dir().join(format!("rastrum-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("parts")).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let toml = "[project]\nmain = \"score.ras\" # the score\nrastrum = \"0.0.9\"  # pinned\n";
        write("rastrum.toml", toml);
        write("score.ras", "#time(3/4)\n#part(flute)[ #include \"parts/flute.ras\" ]\n");
        write("parts/flute.ras", "c4 #stacato d e | #time(4/4) c d e f");
        write("notes.typ", "#import \"@preview/rastrum:0.0.9\": score\n#import \"@preview/other:0.0.9\"\n");
        let run = |more: &[&str]| {
            let argv = ["migrate".to_string(), dir.join("score.ras").display().to_string()].into_iter().chain(more.iter().map(|s| s.to_string()));
            let args = Args { strict_version: true, ..crate::parse_args(argv).unwrap() };
            crate::run_command(&crate::in_project(args)?)
        };
        run(&["--dry-run"]).unwrap();
        assert_eq!((read("rastrum.toml").as_str(), read("parts/flute.ras").as_str()), (toml, "c4 #stacato d e | #time(4/4) c d e f"));
        run(&[]).unwrap();
        assert_eq!(read("rastrum.toml"), toml.replace("0.0.9", versions::OWN));
        assert_eq!(read("parts/flute.ras"), "c4 #staccato d e | #meter(4/4) c d e f");
        assert!(read("score.ras").starts_with("#meter(3/4)\n"));
        assert_eq!(read("notes.typ"), format!("#import \"@preview/rastrum:{}\": score\n#import \"@preview/other:0.0.9\"\n", bundle::PKG_VERSION));
        // Once is enough: the notes are not converted as if they were old.
        run(&[]).unwrap();
        // What has no fix is reported, with the rest done.
        write("rastrum.toml", toml);
        write("parts/flute.ras", "c4 #xqzzy d e f");
        assert!(run(&[]).unwrap_err().contains("by hand"));
        assert_eq!(read("rastrum.toml"), toml.replace("0.0.9", versions::OWN));
        write("rastrum.toml", &toml.replace("0.0.9", "99.0"));
        assert!(run(&[]).unwrap_err().contains("only a newer version"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
