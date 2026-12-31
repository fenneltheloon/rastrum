//! The project around an open file, for the language server and the desktop
//! editor: which main file it belongs to, checking it, and exporting it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rastrum_core::analysis::{Analysis, EventInfo};

use crate::overlay::{self, Revision, Side};
use crate::Args;

/// What checking a project found, and the texts it was found in.
pub struct Checked {
    pub analysis: Analysis,
    /// The revision of each file that was analyzed (see `overlay`).
    revisions: HashMap<String, Revision>,
    /// The main file's folder: event and diagnostic files are relative to it.
    pub dir: PathBuf,
    pub main: PathBuf,
}

/// Check the whole project of `args`, every part and movement. `None` if the
/// main file cannot be read.
pub fn check(args: &Args) -> Option<Checked> {
    crate::fonts::configure_project(args.font_config());
    let project = crate::Project::open(args).ok()?;
    let mut opts = project.with_music_font(&crate::plain_opts(args));
    (opts.part, opts.parts, opts.movements) = (None, None, None);
    let mut analysis = rastrum_core::analysis::analyze(&project.src, &|p: &str| project.load(p), &opts);
    if !analysis.diagnostics.iter().any(|d| d.is_error()) {
        analysis.diagnostics.extend(crate::markup_diagnostics(None, &project, &project.dir()));
    }
    Some(Checked { analysis, dir: project.dir(), main: project.path.clone(), revisions: project.revisions.take() })
}

impl Checked {
    /// The events written in `path`. Its text may have been edited since:
    /// events move with the text, and those in rewritten text are left out.
    pub fn events_in(&self, path: &Path) -> Vec<EventInfo> {
        let Some(rel) = relative(path, &self.main, &self.dir) else { return vec![] };
        let events = self.analysis.events.iter().filter(|e| e.file == rel).cloned();
        let rev = self.revision(&rel);
        if !overlay::edited_since(path, rev) {
            return events.collect();
        }
        let text = overlay::read(path).unwrap_or_default();
        events
            .filter_map(|mut e| {
                let (start, kept) = overlay::to_now(path, rev, e.start, Side::Start);
                let (end, _) = overlay::to_now(path, rev, e.end, Side::End);
                (e.start, e.end) = (start, end);
                e.line = overlay::line_column(&text, start).0;
                (kept && start < end).then_some(e)
            })
            .collect()
    }

    /// The revision of a file (named as the analysis names it) that was
    /// checked.
    pub fn revision(&self, rel: &str) -> Revision {
        self.revisions.get(rel).copied().unwrap_or_default()
    }

    /// The path of a file as the analysis names it: "" for the main file.
    #[cfg(feature = "embed-typst")]
    pub fn path_of(&self, rel: &str) -> PathBuf {
        if rel.is_empty() { self.main.clone() } else { self.dir.join(rel) }
    }
}

/// Write the score of `args` as `fmt`: to `out`, else where the project puts
/// it, else beside the main file. Returns the files written: MusicXML
/// and MIDI give one for each movement.
pub fn export(mut args: Args, out: Option<PathBuf>, fmt: &str) -> Result<Vec<PathBuf>, String> {
    let input = args.input.clone().ok_or("no input")?;
    let out = out.or_else(|| args.output.clone().map(|o| o.with_extension(fmt))).unwrap_or_else(|| input.with_extension(fmt));
    args.format = Some(fmt.to_string());
    args.output = Some(out.clone());
    crate::fonts::configure_project(args.font_config());
    if crate::exchange::is_format(fmt) {
        return crate::exchange::compile(&args, &out, fmt);
    }
    let doc = crate::document(&args).map_err(|e| plain(&e))?;
    doc.export(&out, fmt, args.ppi)?;
    Ok(vec![out])
}

/// What [`export`] writes, kept in memory: the files' names and what is in
/// them.
#[cfg(feature = "embed-typst")]
pub fn export_files(mut args: Args, out: PathBuf, fmt: &str) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    args.format = Some(fmt.to_string());
    crate::fonts::configure_project(args.font_config());
    if crate::exchange::is_format(fmt) {
        return crate::exchange::named_files(&crate::Project::open(&args)?, &crate::engrave_opts(&args), &out, fmt);
    }
    if !matches!(fmt, "pdf" | "svg" | "png") {
        return Err(format!("unsupported format `{fmt}`"));
    }
    let crate::doc::Doc::Paged(doc) = crate::document(&args)? else {
        return Err("the pages are laid out by an installed Typst".into());
    };
    let mut files = vec![];
    crate::doc::paged_files(&doc, &out, fmt, args.ppi, &mut |path, bytes| {
        files.push((path, bytes));
        Ok(())
    })?;
    Ok(files)
}

/// Write the full score and every part score of the project `path` is in, as
/// `rastrum build` there. Returns the folder of the part scores.
pub fn export_parts(path: &Path, extra: &[String]) -> Result<PathBuf, String> {
    let main = project_args(path, extra).input.ok_or("no input")?;
    let mut args = project_args_for("build", &main, extra);
    args.parts.clear();
    crate::layouts::check(&args)?;
    crate::fonts::configure_project(args.font_config());
    crate::build(&args).map_err(|e| plain(&e))?;
    Ok(args.output.unwrap_or(main).with_extension("parts"))
}

/// An error message without the marks and colours for a terminal.
fn plain(e: &str) -> String {
    crate::watch::strip_ansi(e.strip_prefix(crate::RENDERED).unwrap_or(e))
}

/// Write the files of a new project to a folder that is not there yet, or is
/// empty.
pub fn create(folder: &Path, files: &[(String, String)]) -> Result<(), String> {
    let problem = |p: &Path, e: std::io::Error| format!("cannot write {}: {e}", p.display());
    if folder.exists() && std::fs::read_dir(folder).map_err(|e| problem(folder, e))?.next().is_some() {
        return Err(format!("{} already exists, and is not empty", folder.display()));
    }
    for (rel, text) in files {
        let p = folder.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| problem(d, e))?;
        }
        std::fs::write(&p, text).map_err(|e| problem(&p, e))?;
    }
    Ok(())
}

/// `path` first, then the main file of its project and every file that
/// includes, with their text.
pub fn project_files(path: &Path, extra: &[String]) -> (Vec<PathBuf>, Vec<String>) {
    let text_of = |p: &Path| overlay::read(p).unwrap_or_default();
    let main = project_args(path, extra).input.unwrap_or_else(|| path.to_path_buf());
    let mut paths = vec![path.to_path_buf()];
    let mut queue = vec![main];
    while let Some(f) = queue.pop() {
        if !paths.iter().any(|p| same_file(p, &f)) {
            paths.push(f.clone());
        }
        let text = text_of(&f);
        let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
        for (_, inc) in rastrum_ide::nav::includes(&text) {
            let p = dir.join(inc);
            if !paths.iter().any(|q| same_file(q, &p)) && paths.len() < 500 {
                paths.push(p.clone());
                queue.push(p);
            }
        }
    }
    let texts = paths.iter().map(|p| text_of(p)).collect();
    (paths, texts)
}

/// The compile arguments for a file: its project's main file (from
/// rastrum.toml, or a file nearby that includes it), and for an included
/// file the part and movement it holds.
pub fn project_args(path: &Path, extra: &[String]) -> Args {
    project_args_for("compile", path, extra)
}

/// The arguments for a layout of the project a file is in.
pub fn layout_args(path: &Path, layout: &str, extra: &[String]) -> Result<Args, String> {
    let argv = ["compile".to_string(), path.display().to_string()].into_iter().chain(extra.iter().cloned());
    let mut args = crate::parse_args(argv).unwrap_or_default();
    // The layout says what to engrave.
    (args.parts, args.only, args.template) = (vec![], vec![], None);
    args.named_layout = Some(layout.to_string());
    let args = crate::in_project(args)?;
    crate::layouts::check(&args)?;
    Ok(args)
}

/// The arguments the preview of a file compiles with, or with `layout` of
/// that layout of its project. A layout that is not there (any more) shows
/// the file.
pub fn preview_args(path: &Path, layout: Option<&str>, extra: &[String]) -> Args {
    let mut args = layout.and_then(|l| layout_args(path, l, extra).ok()).unwrap_or_else(|| project_args(path, extra));
    args.cmd = "preview".into();
    args
}

pub fn project_args_for(cmd: &str, path: &Path, extra: &[String]) -> Args {
    let argv = ["compile".to_string(), path.display().to_string()].into_iter().chain(extra.iter().cloned());
    let mut a = crate::parse_args(argv).unwrap_or_default();
    a.cmd = cmd.into();
    let mut a = crate::in_project(a.clone()).unwrap_or(a);
    if a.input.as_deref().is_some_and(|i| same_file(i, path)) {
        if let Some((main, owner)) = includer(path) {
            a.input = Some(main);
            if let (Some(p), true) = (owner.part, a.parts.is_empty()) {
                a.parts.push(p);
            }
            if let Some(m) = owner.movement {
                a.movements = vec![(m + 1).to_string()];
            }
        }
    }
    a
}

/// A `.ras` file near `path` (same folder or up to two above) that includes
/// it, and where in it the file is.
fn includer(path: &Path) -> Option<(PathBuf, rastrum_core::ast::FileOwner)> {
    let path = std::fs::canonicalize(path).ok()?;
    for dir in path.ancestors().skip(1).take(3) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten().take(200) {
            let cand = e.path();
            if cand.extension().map_or(true, |x| x != "ras") || cand == path {
                continue;
            }
            let Ok(src) = overlay::read(&cand) else { continue };
            if !src.contains("#include") {
                continue;
            }
            let Ok(rel) = path.strip_prefix(dir) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let load = |p: &str| overlay::read(&dir.join(p)).map_err(|e| e.to_string());
            if rastrum_core::project_files(&src, &load).iter().any(|f| *f == rel) {
                let owner = rastrum_core::file_owner(&src, &load, &rel).unwrap_or(rastrum_core::ast::FileOwner { file: rel, movement: None, part: None });
                return Some((cand, owner));
            }
        }
    }
    None
}

pub fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    canonical(a) == canonical(b)
}

/// `path` as the analysis names files: "" for the main file.
pub fn relative(path: &Path, main: &Path, dir: &Path) -> Option<String> {
    if same_file(path, main) {
        return Some(String::new());
    }
    Some(canonical(path).strip_prefix(canonical(dir)).ok()?.to_string_lossy().replace('\\', "/"))
}
