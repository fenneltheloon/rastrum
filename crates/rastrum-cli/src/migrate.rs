//! `rastrum migrate` moves a project from the older version it is pinned to, or
//! a Typst document from the one it imports, to this version, and changes with
//! it what would no longer work.
//!
//! - Imports of the Rastrum package in the project's Typst code get this
//!   version of it.
//! - Errors that this version finds in the score, or in one that a Typst
//!   document holds or reads (see `typst_doc`), and has one fix for are fixed.
//! - A Typst package that the score uses and that fails in this version's
//!   Typst gets its newest version for it, if the score works with that.
//!   Other packages keep the version the project asks for.
//! - In a score for a version in which a `#clef` at the start of a staff did not
//!   place its first note, that note gets the octave marks it needs now.
//!
//! Scores from before any version, when a note without an accidental was natural
//! whatever the key, get the notes that mean the same now ([`old_notes`]).
//!
//! All of it is tried on texts in memory (see `overlay`), and written at the
//! end. What is left to do by hand is reported.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use rastrum_core::diagnostic::{render_all, Files};
use rastrum_core::{Diagnostic, Options};
use serde_json::Value;

use crate::project::{canonical, same_file};
use crate::typst_doc::{self, Snippet};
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

impl Changes {
    /// Write what changed, and say so; the files are shown from `root`.
    fn write(&self, root: &Path, dry_run: bool) -> Result<(), String> {
        for (path, c) in &self.0 {
            overlay::set(path, None);
            if c.before == c.now {
                continue;
            }
            if !dry_run {
                std::fs::write(path, &c.now).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
            eprintln!("{}:", path.strip_prefix(root).unwrap_or(path).display());
            c.what.iter().for_each(|w| eprintln!("  {w}"));
        }
        if self.0.values().all(|c| c.before == c.now) {
            eprintln!("nothing to change");
        } else if dry_run {
            eprintln!("nothing was written (--dry-run)");
        }
        Ok(())
    }
}

/// A score to migrate.
#[derive(Clone, Debug, PartialEq)]
enum Score {
    File(PathBuf),
    /// Written in a Typst document: which of its snippets.
    Within(PathBuf, usize),
}

/// A score as it is now, and the document it is written in.
struct Opened {
    project: Project,
    within: Option<(Snippet, String)>,
}

impl Score {
    fn open(&self) -> Result<Opened, String> {
        let (path, n) = match self {
            Score::File(path) => (path, None),
            Score::Within(path, n) => (path, Some(*n)),
        };
        let mut project = Project::open(&Args { input: Some(path.clone()), ..Default::default() })?;
        let within = n.and_then(|n| typst_doc::find(&project.src).snippets.into_iter().nth(n)).map(|s| {
            let source = s.source(&project.src);
            (s, std::mem::replace(&mut project.src, source))
        });
        Ok(Opened { project, within })
    }
}

impl Opened {
    /// Where a file of the score is.
    fn path(&self, file: &str) -> PathBuf {
        canonical(&if file.is_empty() { self.project.path.clone() } else { self.project.dir().join(file) })
    }

    /// Where to write `new` for these bytes of a file, and how.
    fn place(&self, file: &str, at: Range<usize>, new: &str) -> (Range<usize>, String) {
        match &self.within {
            Some((s, _)) if file.is_empty() => s.place(at, new),
            _ => (at, new.to_string()),
        }
    }

    fn shown(&self, errors: &[Diagnostic]) -> String {
        render_all(errors, self, crate::color())
    }
}

/// (Errors show the document, not the score alone.)
impl Files for Opened {
    fn included(&self) -> Vec<String> {
        self.project.included()
    }
    fn name(&self, file: &str) -> String {
        self.project.name(file)
    }
    fn text(&self, file: &str) -> Option<String> {
        match &self.within {
            Some((_, document)) if file.is_empty() => Some(document.clone()),
            _ => self.project.text(file),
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
        if hidden || p.is_symlink() || skip.is_some_and(|s| same_file(s, &p)) {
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

pub fn command(args: &Args) -> Result<(), String> {
    let input = args.input.as_deref().ok_or("missing input file")?;
    if input.extension().is_some_and(|e| e == "typ") {
        return document(args, input);
    }
    let pin = versions::pin_of(input.parent().unwrap_or(Path::new("."))).filter(|(_, pin)| versions::is_pin(pin));
    match pin {
        Some((config, pin)) if !args.old_notes => run(args, &config, &pin),
        // (A project that is pinned to a version is newer than the old notes.)
        _ => {
            let mut changes = Changes::default();
            if let Err(errors) = old_notes(&[Score::File(input.to_path_buf())], true, &args.style, &mut changes)? {
                eprintln!("{}\n", errors.trim_end());
                return Err("fix these errors first: nothing was changed".into());
            }
            changes.write(&here(), args.dry_run)
        }
    }
}

/// The folder that paths are shown from.
fn here() -> PathBuf {
    canonical(Path::new("."))
}

/// A file that a Typst document names. Typst looks for `/…` from its root,
/// which is a folder above the document.
fn named(document: &Path, path: &str) -> Option<PathBuf> {
    let dir = document.parent().unwrap_or(Path::new("."));
    let found = match path.strip_prefix('/') {
        Some(p) => dir.ancestors().map(|d| d.join(p)).find(|p| p.is_file())?,
        None => dir.join(path),
    };
    found.is_file().then(|| canonical(&found))
}

/// A Typst document, and the documents it includes and imports.
fn documents(path: &Path) -> Vec<PathBuf> {
    let mut all = vec![canonical(path)];
    let mut i = 0;
    while let Some(f) = all.get(i).cloned() {
        let text = overlay::read(&f).unwrap_or_default();
        for d in typst_doc::find(&text).documents.iter().filter_map(|d| named(&f, d)) {
            // (Not a copy of the package itself.)
            if !all.contains(&d) && !d.with_file_name("rastrum.wasm").is_file() {
                all.push(d);
            }
        }
        i += 1;
    }
    all
}

/// The scores that Typst documents hold and read. Those in a project that is
/// pinned to another version stay as they are, unless it is the one `moving`:
/// they are returned with its pin.
fn scores(documents: &[PathBuf], moving: Option<&Path>) -> (Vec<Score>, Vec<(PathBuf, String)>) {
    let (mut scores, mut others) = (vec![], vec![]);
    for f in documents {
        let found = typst_doc::find(&overlay::read(f).unwrap_or_default());
        scores.extend((0..found.snippets.len()).map(|n| Score::Within(f.clone(), n)));
        for p in found.reads.iter().filter_map(|p| named(f, p)) {
            let pin = versions::pin_of(p.parent().unwrap_or(Path::new("."))).filter(|(config, pin)| !moving.is_some_and(|m| same_file(m, config)) && versions::is_pin(pin) && !versions::matches(pin, versions::OWN));
            match pin {
                Some((_, pin)) if !others.contains(&(p.clone(), pin.clone())) => others.push((p, pin)),
                None if !scores.contains(&Score::File(p.clone())) => scores.push(Score::File(p)),
                _ => {}
            }
        }
    }
    (scores, others)
}

/// Move a Typst document, with those it is made of and the scores they hold
/// and read, from the version of the package it imports to this one.
fn document(args: &Args, path: &Path) -> Result<(), String> {
    let text = overlay::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let own = bundle::PKG_VERSION;
    let rastrum = |i: &Import| matches!(i.space.as_str(), "preview" | "local") && i.name == "rastrum";
    if let Some(i) = imports(&text).into_iter().find(|i| rastrum(i) && versions::newer(&i.version)) {
        return Err(format!("{} is for Rastrum {}, and this is {own}: only a newer version can migrate it", path.display(), i.version));
    }
    let before = args.old_notes || imports(&text).iter().any(|i| rastrum(i) && own_clefs(&i.version));
    let files = documents(path);
    let (scores, others) = scores(&files, None);
    for (p, pin) in &others {
        eprintln!("note: {} belongs to a project for Rastrum {pin}, and stays as it is: move that with `rastrum migrate` in its folder", p.strip_prefix(here()).unwrap_or(p).display());
    }
    let mut changes = Changes::default();
    for space in ["preview", "local"] {
        changes.package(&files, space, "rastrum", None, own);
    }
    crate::fonts::configure_project(args.font_config());
    let left = match fix_all(&scores, &mut changes)? {
        None if before => old_notes(&scores, args.old_notes, &Default::default(), &mut changes)?.err(),
        left => left,
    };
    changes.write(&here(), args.dry_run)?;
    match left {
        Some(errors) => {
            eprintln!("\n{}\n", errors.trim_end());
            let notes = if args.old_notes { " and run this again: no notes were converted" } else { "" };
            Err(format!("Rastrum {own} has no fix for these errors: correct them by hand{notes}"))
        }
        None => Ok(()),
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
    let config = canonical(config);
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
    let main = Score::File(args.input.clone().ok_or("missing input file")?);
    let left = fix(&main, &args.style, &mut changes).and_then(|left| match left {
        Some(l) => Ok(Some(l)),
        None if own_clefs(pin) => match old_notes(std::slice::from_ref(&main), false, &args.style, &mut changes)? {
            Err(l) => Ok(Some(l)),
            Ok(_) => packages(args, &files, &mut changes),
        },
        None => packages(args, &files, &mut changes),
    });
    let typst: Vec<PathBuf> = files.iter().filter(|f| f.extension().is_some_and(|e| e == "typ")).cloned().collect();
    let left = left.and_then(|left| {
        let scores = scores(&typst, Some(&config)).0;
        let mut more = fix_all(&scores, &mut changes)?;
        if more.is_none() && own_clefs(pin) {
            // (The main score is done.)
            let others: Vec<Score> = scores.into_iter().filter(|s| !matches!(s, Score::File(p) if same_file(p, &canonical(args.input.as_deref().unwrap_or(p))))).collect();
            more = old_notes(&others, false, &Default::default(), &mut changes)?.err();
        }
        Ok(left.into_iter().chain(more).reduce(|a, b| format!("{a}\n{b}")))
    });
    crate::QUIET.store(loud, Ordering::Relaxed);
    let left = left?;

    changes.write(root, args.dry_run)?;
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
fn fix(score: &Score, style: &serde_json::Map<String, Value>, changes: &mut Changes) -> Result<Option<String>, String> {
    let mut least = usize::MAX;
    loop {
        let open = score.open()?;
        let project = &open.project;
        let opts = project.with_music_font(&Options { style: Value::Object(style.clone()), ..Default::default() });
        let mut errors = rastrum_core::check_project_with(&project.src, &|p: &str| project.load(p), &opts);
        errors.retain(|d| d.is_error());
        if errors.is_empty() {
            return Ok(None);
        }
        // Each round must leave fewer errors.
        if errors.len() >= least {
            return Ok(Some(open.shown(&errors)));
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
            let path = open.path(&s.file);
            let (at, new) = open.place(&s.file, s.start..s.end, &s.replacement);
            let Some(mut text) = changes.text(&path) else { continue };
            let Some(old) = text.get(at.clone()).map(str::to_string) else { continue };
            text.replace_range(at, &new);
            changes.set(&path, text, format!("line {}: `{old}` → `{new}` ({})", s.line, s.message));
            last = Some((&s.file, s.start));
            any = true;
        }
        if !any {
            return Ok(Some(open.shown(&errors)));
        }
    }
}

/// Fix the scores of Typst documents. Returns the errors that are left.
fn fix_all(scores: &[Score], changes: &mut Changes) -> Result<Option<String>, String> {
    let mut left = vec![];
    for s in scores {
        left.extend(fix(s, &Default::default(), changes)?);
    }
    Ok((!left.is_empty()).then(|| left.join("\n")))
}

/// Whether the first note of a staff was placed from the instrument's own clef,
/// whatever `#clef` the staff starts with, in the version of a pin: up to 0.2.
fn own_clefs(pin: &str) -> bool {
    let n: Vec<u64> = pin.split('.').map_while(|n| n.parse().ok()).collect();
    !versions::matches(pin, versions::OWN) && n[..] < [0, 3][..]
}

/// What of a note is rewritten: its accidental, or its octave marks. (In the
/// order they are written.)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    Accidental,
    Octave,
}

/// Read scores the old way and rewrite the notes so that they mean the same
/// now. The first note of a staff was placed from the instrument's own clef;
/// with `names`, a note without an accidental was natural whatever the key.
/// Returns how many changed, or the errors for which nothing was.
fn old_notes(scores: &[Score], names: bool, style: &serde_json::Map<String, Value>, changes: &mut Changes) -> Result<Result<usize, String>, String> {
    // File and bytes → the spellings for each key the note is played in, and
    // the one that means the same in every key. Of all scores together: two
    // may include the same file.
    let mut notes: BTreeMap<(PathBuf, usize, usize, Of), (Vec<String>, Option<String>)> = Default::default();
    for score in scores {
        let open = score.open()?;
        // Both the score and the part-score template, so music only in part
        // scores is converted too.
        for template in [None, Some("parts".to_string())] {
            let opts = Options { legacy_pitch: names, legacy_octaves: true, template, style: Value::Object(style.clone()), ..Default::default() };
            let diags = match open.project.engrave(&opts) {
                Ok(out) => out.diagnostics,
                Err(d) => d,
            };
            let errors: Vec<Diagnostic> = diags.iter().filter(|d| d.is_error()).cloned().collect();
            if !errors.is_empty() {
                return Ok(Err(open.shown(&errors)));
            }
            for d in &diags {
                let (of, here, anywhere) = match (d.code, &d.suggestions[..]) {
                    (rastrum_core::codes::W0015, [here, anywhere]) => (Of::Accidental, here, Some(anywhere.replacement.clone())),
                    (rastrum_core::codes::W0029, [here]) => (Of::Octave, here, None),
                    _ => continue,
                };
                let e = notes.entry((open.path(&here.file), here.start, here.end, of)).or_insert_with(|| (vec![], anywhere));
                if !e.0.contains(&here.replacement) {
                    e.0.push(here.replacement.clone());
                }
            }
        }
    }
    let mut by_file: BTreeMap<PathBuf, Vec<(Range<usize>, Of, String)>> = Default::default();
    let shown_from = self::here();
    for ((f, s, e, of), (here, anywhere)) in notes {
        // A note played in several keys (in a variable) that would be
        // spelled differently in each keeps its accidental written out.
        let new = match (&here[..], anywhere) {
            ([one], _) => one.clone(),
            (_, Some(anywhere)) => anywhere,
            // No octave marks are right everywhere it is played.
            _ => {
                let line = changes.text(&f).map_or(1, |t| t[..s.min(t.len())].matches('\n').count() + 1);
                eprintln!("note: {} line {line}: this note starts several staves, and needs other octave marks in each now that a `#clef` before it counts: correct them by hand", f.strip_prefix(&shown_from).unwrap_or(&f).display());
                continue;
            }
        };
        by_file.entry(f).or_default().push((s..e, of, new));
    }
    let mut count = 0;
    for (path, list) in by_file {
        let Some(mut text) = changes.text(&path) else { continue };
        let (mut n, mut octaves) = (0, 0);
        for (at, of, new) in list.into_iter().rev() {
            if text.get(at.clone()).is_some_and(|old| old != new) {
                text.replace_range(at, &new);
                *(if of == Of::Octave { &mut octaves } else { &mut n }) += 1;
            }
        }
        for (n, what) in [(n, "to follow the key"), (octaves, "placed from the `#clef` before")] {
            if n > 0 {
                changes.set(&path, text.clone(), format!("{n} {} {what}", if n == 1 { "note" } else { "notes" }));
                count += n;
            }
        }
    }
    Ok(Ok(count))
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

    /// A folder with files for a test.
    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rastrum-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (f, text) in files {
            std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            std::fs::write(dir.join(f), text).unwrap();
        }
        std::fs::canonicalize(dir).unwrap()
    }

    fn migrate(path: PathBuf, more: &[&str]) -> Result<(), String> {
        let argv = ["migrate".to_string(), path.display().to_string()].into_iter().chain(more.iter().map(|s| s.to_string()));
        crate::run_command(&crate::in_project(crate::parse_args(argv).unwrap())?)
    }

    #[test]
    fn moves_a_typst_document_to_this_version() {
        let doc = "#import \"@preview/rastrum:0.0.9\": score, rastrum-blocks\n\
            É: ```rastrum #time(3/4) #part(violin)[ c4 d e ]```\n\
            #score(\"#time(2/4) #part(violin, name: \\\"Vn\\\")[ c4 #stacato d ]\")\n\
            #score(read(\"a.ras\")) #score(read(\"pinned/b.ras\"))\n#include \"/ch/one.typ\"\n```typst #time(1/4)```\n";
        let old = "#time(4/4) #part(violin)[ c1 ]";
        let chapter = "```ras\n  #time(4/4)\n  #part(violin)[ c1 ]\n```";
        let dir = folder("migrate-typ", &[("doc.typ", doc), ("a.ras", old), ("pinned/b.ras", old), ("pinned/rastrum.toml", "[project]\nmain = \"b.ras\"\nrastrum = \"0.0.9\""), ("ch/one.typ", chapter)]);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        migrate(dir.join("doc.typ"), &["--dry-run"]).unwrap();
        assert_eq!((read("doc.typ").as_str(), read("a.ras").as_str()), (doc, old));
        migrate(dir.join("doc.typ"), &[]).unwrap();
        let now = doc.replace("0.0.9", bundle::PKG_VERSION).replace("#time(3", "#meter(3").replace("#time(2", "#meter(2").replace("stacato", "staccato");
        assert_eq!(read("doc.typ"), now);
        assert_eq!((read("a.ras"), read("ch/one.typ")), (old.replace("time", "meter"), chapter.replace("time", "meter")));
        // Another project keeps its version.
        assert_eq!(read("pinned/b.ras"), old);
        // Notes stay as they are, and a second time nothing changes.
        migrate(dir.join("doc.typ"), &[]).unwrap();
        assert_eq!(read("doc.typ"), now);
        std::fs::write(dir.join("doc.typ"), "#import \"@preview/rastrum:99.0.0\": score").unwrap();
        assert!(migrate(dir.join("doc.typ"), &[]).unwrap_err().contains("only a newer version"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn converts_old_notes_in_a_typst_document() {
        let doc = "```rastrum #key(d, major) #part(violin)[ f4 f# fn g | #include \"bar.ras\" ]```\n\
            ```rastrum #key(d, major) #part(viola)[ #include \"bar.ras\" ]```\n\
            ```rastrum #key(c, major) #part(viola)[ f4 f# fn g ]```\n";
        let dir = folder("migrate-notes", &[("doc.typ", doc), ("bar.ras", "c4 c# d e")]);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        migrate(dir.join("doc.typ"), &[]).unwrap();
        assert_eq!(read("doc.typ"), doc);
        migrate(dir.join("doc.typ"), &["--old-notes"]).unwrap();
        // What both scores include is converted once.
        assert_eq!(read("bar.ras"), "cn4 c d e");
        let lines = read("doc.typ");
        assert!(lines.starts_with("```rastrum #key(d, major) #part(violin)[ fn4 f fn! g |"), "{lines}");
        assert!(lines.contains("#part(viola)[ f4 f#"), "{lines}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_notes_keep_their_octave() {
        // `own` starts two staves, which now need different marks.
        let score = "#let own = [ c1 ]\n#part(cello)[ #clef(treble) c1 | d ]\n#part(cello2)[ #own ]\n#part(cello3)[ #clef(treble) #own ]";
        let now = score.replace("c1 | d", "c,,1 | d");
        let notes = format!("#import \"@preview/rastrum:0.0.9\": score\n```rastrum {score}```");
        let dir = folder("migrate-first", &[("rastrum.toml", "[project]\nmain = \"s.ras\"\nrastrum = \"0.0.9\""), ("s.ras", score), ("notes.typ", &notes), ("own/alone.typ", &notes)]);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        for _ in 0..2 {
            // (The second time, it is for this version already.)
            migrate(dir.join("s.ras"), &[]).unwrap();
            migrate(dir.join("own/alone.typ"), &[]).unwrap();
            assert_eq!(read("s.ras"), now);
            assert!(read("notes.typ").contains(&now) && read("own/alone.typ").contains(&now));
        }
        assert!(own_clefs("0.1.0") && own_clefs("0.0") && !own_clefs("0.3") && !own_clefs("1.0.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_moves_with_its_documents() {
        let old = "#time(4/4) #part(violin)[ c1 ]";
        let notes = format!("#import \"@local/rastrum:0.0.9\": score\n#score(read(\"extra.ras\"))\n```rastrum {old}```\n```rastrum #part(violin)[ #xqzzy ]```");
        let dir = folder("migrate-docs", &[("rastrum.toml", "[project]\nmain = \"s.ras\"\nrastrum = \"0.0.9\""), ("s.ras", old), ("extra.ras", old), ("notes.typ", &notes)]);
        assert!(migrate(dir.join("s.ras"), &[]).unwrap_err().contains("by hand"));
        for f in ["s.ras", "extra.ras", "notes.typ"] {
            let text = std::fs::read_to_string(dir.join(f)).unwrap();
            assert!(text.contains("#meter(4/4)") && !text.contains("#time"), "{f}: {text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
