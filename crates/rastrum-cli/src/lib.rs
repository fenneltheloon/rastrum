//! `rastrum` — command-line compiler for Rastrum scores.
//!
//! `.ras` files are engraved natively and typeset with the embedded Typst
//! compiler (or, in a build without the `embed-typst` feature or with
//! `--typst`, the installed `typst` command; see `external`); `.typ`
//! documents can also be compiled, with the Rastrum package available as
//! `@local/rastrum:0.1.0` (and `@preview/rastrum:0.1.0`).
//!
//! [`main`] is the command. [`session`] is the part of it an editor linked
//! with this crate works with: unsaved buffers, checking, the pages of the
//! preview and exports. It follows the needs of Rastrum's own desktop editor
//! and may change in any release.

mod bundle;
mod cli;
mod clock;
mod doc;
mod external;
mod fonts;
mod import;
#[cfg(not(target_family = "wasm"))]
mod lsp;
#[cfg(not(target_family = "wasm"))]
mod lsp_versions;
mod exchange;
mod musicxml;
mod mdbook;
mod migrate;
#[cfg(test)]
mod highlighting;
#[cfg(test)]
mod sublime_syntax;
mod overlay;
mod layouts;
mod preview;
mod profile;
mod project;
#[cfg(feature = "embed-typst")]
pub mod session;
#[cfg(feature = "embed-typst")]
mod engine;
mod srcmap;
mod versions;
mod watch;
#[cfg(feature = "embed-typst")]
mod world;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cli::parse_args;
use doc::Doc;
use rastrum_core::{Diagnostic, Options};
use serde_json::{Map, Value};

#[derive(Default, Clone)]
struct Args {
    cmd: String,
    input: Option<PathBuf>,
    /// `import`: the files to read.
    inputs: Vec<PathBuf>,
    /// `import --force`: write over a score that exists.
    force: bool,
    output: Option<PathBuf>,
    format: Option<String>,
    style: Map<String, Value>,
    transpose: Option<String>,
    /// `--part`: part scores to engrave.
    parts: Vec<String>,
    /// `--only`: parts to include in a smaller full score.
    only: Vec<String>,
    /// `--layout`: the layout of `layouts` to engrave.
    named_layout: Option<String>,
    /// `--any-version`: engrave a project that is pinned to another version.
    any_version: bool,
    /// The command line refuses such a project; editors show the problem in
    /// `rastrum.toml` and go on.
    strict_version: bool,
    /// The `rastrum.toml` of the project the input is in, and its layouts.
    config: Option<PathBuf>,
    layouts: rastrum_core::named_layout::NamedLayouts,
    /// `--template`: `score`, `parts` or `lead-sheet`.
    template: Option<String>,
    ppi: f64,
    width: Option<f64>,
    root: Option<PathBuf>,
    instruments: Vec<String>,
    query: Option<String>,
    json: bool,
    /// `--movement`: movements to engrave.
    movements: Vec<String>,
    /// `--movements "A,B"` for `new`.
    new_movements: Vec<String>,
    /// `new --layout`: how to divide the files.
    layout: Option<String>,
    watch: bool,
    /// `preview --port`.
    port: Option<u16>,
    /// `preview --open`: open the preview in the browser.
    open: bool,
    color: Option<String>,
    /// `--font-path`: font folders and files.
    font_paths: Vec<PathBuf>,
    /// `--ignore-system-fonts`.
    ignore_system_fonts: bool,
    /// `migrate --dry-run`: show the changes without writing them.
    dry_run: bool,
    /// `preview --jump <command>`: run on a click in the preview, with
    /// `{file}`, `{line}` and `{column}` filled in.
    jump: Option<String>,
    /// `versions`: what to do.
    versions: versions::Action,
    /// `--typst <PATH>`: typeset with this installed Typst.
    typst: Option<PathBuf>,
}

impl Args {
    /// Where the command line and the project look for fonts.
    fn font_config(&self) -> fonts::FontConfig {
        fonts::FontConfig { paths: self.font_paths.clone(), ignore_system: self.ignore_system_fonts }
    }
}

/// Whether diagnostics are drawn in colour (`--color`).
static COLOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set by a program that shows the problems itself.
pub(crate) static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn color() -> bool {
    COLOR.load(std::sync::atomic::Ordering::Relaxed)
}

fn set_color(when: Option<&str>) -> Result<(), String> {
    use std::io::IsTerminal;
    let on = match when.unwrap_or("auto") {
        "always" => true,
        "never" => false,
        "auto" => std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
        other => return Err(format!("--color is auto, always or never, not `{other}`")),
    };
    COLOR.store(on, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// `error: message`, as rustc writes errors without a place in the source.
fn print_error(msg: &str) {
    if color() {
        eprintln!("\x1b[1;31merror\x1b[0m\x1b[1m: {msg}\x1b[0m");
    } else {
        eprintln!("error: {msg}");
    }
}

/// Run the `rastrum` command with the process's arguments.
pub fn main() -> ExitCode {
    versions::handed_over();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(argv.iter().cloned()) {
        Ok(a) => Args { strict_version: true, ..a },
        Err(e) => {
            // Another version may know what this one does not.
            if e.use_stderr() {
                if let Some(code) = versions::hand_over(None, &argv) {
                    return code;
                }
            }
            e.exit()
        }
    };
    if let Err(e) = set_color(args.color.as_deref()) {
        print_error(&e);
        return ExitCode::FAILURE;
    }
    external::configure(args.typst.clone());
    if let Some(code) = versions::hand_over(Some(&args), &argv) {
        return code;
    }
    let args = match in_project(args) {
        Ok(a) => a,
        Err(e) => {
            print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    let mut font_config = args.font_config();
    font_config.paths.extend(fonts::env_paths());
    fonts::configure(font_config);
    if args.cmd == "preview" {
        return watch::preview(&args);
    }
    #[cfg(not(target_family = "wasm"))]
    if args.cmd == "lsp" {
        return lsp::run();
    }
    #[cfg(feature = "embed-typst")]
    if args.cmd == "session" {
        return session::serve();
    }
    if args.watch && matches!(args.cmd.as_str(), "compile" | "c" | "build" | "parts") {
        return watch::watch(&args);
    }
    run(&args)
}

fn run(args: &Args) -> ExitCode {
    let mut args = args.clone();
    let result = layouts::reload(&mut args).and_then(|()| layouts::check(&args)).and_then(|()| run_command(&args));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if let Some(r) = e.strip_prefix(RENDERED) {
                eprintln!("{}", r.trim_end());
            } else if !e.is_empty() {
                print_error(&e);
            }
            ExitCode::FAILURE
        }
    }
}

fn run_command(args: &Args) -> Result<(), String> {
    match args.cmd.as_str() {
        "compile" | "c" => compile(args),
        "parts" => parts(args),
        "layouts" => layouts::list(args),
        "versions" => versions::command(&args.versions),
        "build" => build(args),
        "check" => check(args),
        "migrate" => migrate(args),
        "engrave" => engrave_json(args),
        "svg" => svg(args),
        "style" => style_list(args),
        "commands" => commands_list(args),
        "explain" => explain(args.query.as_deref()),
        "instruments" | "inst" => {
            instruments(args.query.as_deref());
            Ok(())
        }
        "new" => new_score(args),
        "import" => import::run(args),
        "mdbook" => mdbook::run(args.query.as_deref()),
        "profile" => profile::run(args),
        "version" => {
            println!("rastrum {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => Err(format!("unknown command `{other}`")),
    }
}

/// A loaded project: the main file plus every file it included.
struct Project {
    path: PathBuf,
    src: String,
    files: RefCell<HashMap<String, String>>,
    /// The revision of each file's text, "" for the main file (see `overlay`).
    revisions: RefCell<HashMap<String, overlay::Revision>>,
}

impl Project {
    fn open(args: &Args) -> Result<Project, String> {
        let path = args.input.clone().ok_or("missing input file")?;
        watch::depend_on([path.clone()]);
        let (src, rev) = overlay::read_revision(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Ok(Project { path, src, files: RefCell::new(HashMap::new()), revisions: RefCell::new(HashMap::from([(String::new(), rev)])) })
    }

    fn dir(&self) -> PathBuf {
        self.path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
    }

    /// Read an included file (path relative to the main file's folder).
    fn load(&self, rel: &str) -> Result<String, String> {
        if let Some(t) = self.files.borrow().get(rel) {
            return Ok(t.clone());
        }
        let p = self.dir().join(rel);
        watch::depend_on([p.clone()]);
        let (text, rev) = overlay::read_revision(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        self.revisions.borrow_mut().insert(rel.to_string(), rev);
        self.files.borrow_mut().insert(rel.to_string(), text.clone());
        Ok(text)
    }

    fn engrave(&self, opts: &Options) -> Result<rastrum_core::Output, Vec<Diagnostic>> {
        let opts = self.with_music_font(opts);
        rastrum_core::engrave_project(&self.src, &|p: &str| self.load(p), &opts)
    }

    /// Engrave for typesetting: with the real sizes of the score's texts
    /// (see [`with_measured_texts`]).
    fn engrave_measured(&self, opts: &Options) -> Result<rastrum_core::Output, Vec<Diagnostic>> {
        let opts = self.with_music_font(opts);
        with_measured_texts(&self.src, &|p: &str| self.load(p), &opts, &self.dir())
    }

    /// The options with the music font the score asks for, found and loaded
    /// (see `fonts::music_font`). A font that cannot be loaded is reported
    /// and the score is drawn in Bravura.
    fn with_music_font(&self, opts: &Options) -> Options {
        let mut opts = opts.clone();
        let req = rastrum_core::music_font_request(&self.src, &|p: &str| self.load(p), &opts);
        match fonts::music_font(&req, &self.dir()) {
            Ok(f) => opts.music_font = f.map(|f| f.key.to_string()),
            Err(e) => print_error(&e),
        }
        opts
    }

    /// Print diagnostics as rustc does, with a summary line. Returns true if
    /// any were errors.
    fn report(&self, diags: &[Diagnostic]) -> bool {
        if !diags.is_empty() {
            if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
                eprint!("{}", rastrum_core::diagnostic::render_all(diags, self, color()));
            }
            if diags.iter().any(|d| d.is_error()) {
                watch::reported(rastrum_core::diagnostic::render_all(diags, self, false));
            }
        }
        diags.iter().any(|d| d.is_error())
    }
}

impl rastrum_core::diagnostic::Files for Project {
    fn included(&self) -> Vec<String> {
        self.files.borrow().keys().cloned().collect()
    }
    fn name(&self, file: &str) -> String {
        if file.is_empty() {
            self.path.display().to_string()
        } else {
            self.dir().join(file).display().to_string()
        }
    }
    fn text(&self, file: &str) -> Option<String> {
        if file.is_empty() {
            Some(self.src.clone())
        } else {
            self.files.borrow().get(file).cloned()
        }
    }
}

fn engrave_opts(args: &Args) -> Options {
    let mut opts = plain_opts(args);
    if let Some((_, layout)) = layouts::chosen(args) {
        layout.apply(&mut opts);
    }
    opts
}

/// [`engrave_opts`] without the project's layouts.
fn plain_opts(args: &Args) -> Options {
    Options {
        width: args.width,
        transpose: args.transpose.clone(),
        parts: if args.only.is_empty() { None } else { Some(args.only.clone()) },
        part: args.parts.first().cloned(),
        template: args.template.clone(),
        style: Value::Object(args.style.clone()),
        movements: if args.movements.is_empty() { None } else { Some(args.movements.clone()) },
        ..Default::default()
    }
}

/// `rastrum.toml`: the project's settings.
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Config {
    #[serde(default)]
    project: ProjectConfig,
    #[serde(default)]
    fonts: FontsConfig,
    /// `[layouts.<name>]`: scores and part scores of some of the players.
    #[serde(default)]
    layouts: rastrum_core::named_layout::NamedLayouts,
}

/// `[fonts]`: where to find fonts, text and music.
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct FontsConfig {
    /// Font folders and files, relative to rastrum.toml.
    #[serde(default)]
    paths: Vec<PathBuf>,
    /// Use only the bundled fonts and `paths`.
    #[serde(default)]
    ignore_system: bool,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct ProjectConfig {
    main: Option<PathBuf>,
    output: Option<PathBuf>,
    /// The version of Rastrum the project is for: `0.1.0`, or `0.1` for any
    /// that starts with it.
    rastrum: Option<String>,
}

/// The nearest `rastrum.toml` at or above `dir`.
fn config_file(dir: &Path) -> Option<PathBuf> {
    let start = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    start.ancestors().map(|d| d.join("rastrum.toml")).find(|f| f.is_file())
}

/// The nearest `rastrum.toml` at or above `dir`: its folder and settings.
fn find_config(dir: &Path) -> Result<Option<(PathBuf, Config)>, String> {
    let Some(f) = config_file(dir) else { return Ok(None) };
    let text = std::fs::read_to_string(&f).map_err(|e| format!("cannot read {}: {e}", f.display()))?;
    let cfg: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
    Ok(Some((f.parent().unwrap_or(dir).to_path_buf(), cfg)))
}

/// What is wrong with a `rastrum.toml`, for editors to show in it: the
/// message and the bytes it is about.
fn config_problem(text: &str, root: &Path) -> Option<(String, std::ops::Range<usize>)> {
    /// Only where the main file is named.
    #[derive(serde::Deserialize)]
    struct Main {
        main: Option<toml::Spanned<PathBuf>>,
        rastrum: Option<toml::Spanned<String>>,
    }
    #[derive(serde::Deserialize)]
    struct Named {
        project: Option<Main>,
    }
    // First: another version may know settings that this one does not.
    if let Some(pin) = toml::from_str::<Named>(text).ok().and_then(|n| n.project?.rastrum) {
        if let Some(problem) = layouts::version_problem(pin.get_ref()) {
            return Some((problem, pin.span()));
        }
    }
    if let Err(e) = toml::from_str::<Config>(text) {
        return Some((e.message().to_string(), e.span().unwrap_or(0..0)));
    }
    let project = toml::from_str::<Named>(text).ok()?.project?;
    let main = project.main?;
    let path = root.join(main.get_ref());
    match std::fs::canonicalize(&path) {
        Ok(main) => layouts::problem(text, &main, None),
        Err(e) => Some((format!("cannot read the main file {}: {e}", path.display()), main.span())),
    }
}

/// Apply the project around the input, if any: the main file when no input is
/// given, the output folder, and for a file the main file includes, which
/// movement and part it is.
fn in_project(mut a: Args) -> Result<Args, String> {
    if !matches!(a.cmd.as_str(), "compile" | "c" | "build" | "parts" | "check" | "engrave" | "svg" | "preview" | "migrate" | "profile" | "layouts") {
        return Ok(a);
    }
    if a.input.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e == "typ")) {
        return layouts::no_project(a);
    }
    let here = match &a.input {
        Some(p) => p.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".")),
        None => PathBuf::from("."),
    };
    let Some((root, cfg)) = find_config(&here)? else {
        if a.input.is_none() {
            return Err("missing input file (or a rastrum.toml naming the main file in this folder or a parent)".into());
        }
        return layouts::no_project(a);
    };
    if let Some(problem) = cfg.project.rastrum.as_deref().filter(|_| !a.any_version && a.cmd != "migrate").and_then(layouts::version_problem) {
        if a.strict_version {
            return Err(format!("{}: {problem}", root.join("rastrum.toml").display()));
        }
    }
    // Font paths from the command line come first, then the project's.
    a.font_paths.extend(cfg.fonts.paths.iter().map(|p| root.join(p)));
    a.ignore_system_fonts |= cfg.fonts.ignore_system;
    let Some(main) = cfg.project.main.map(|m| root.join(m)) else {
        if a.input.is_none() {
            return Err(format!("{} does not name the main file: add `main = \"score.ras\"` under [project]", root.join("rastrum.toml").display()));
        }
        return layouts::no_project(a);
    };
    let main = std::fs::canonicalize(&main).map_err(|e| format!("cannot read the main file {}: {e}", main.display()))?;
    let input = match &a.input {
        None => main.clone(),
        Some(p) => std::fs::canonicalize(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?,
    };
    if input == main {
        a.input = Some(main.clone());
        layouts::set(&mut a, root.join("rastrum.toml"), cfg.layouts)?;
        if a.output.is_none() && a.cmd != "compile" && a.cmd != "c" {
            if let Some(out) = &cfg.project.output {
                let stem = main.file_stem().and_then(|s| s.to_str()).unwrap_or("score");
                a.output = Some(match a.cmd.as_str() {
                    "parts" => root.join(out).join(format!("{stem}.parts")),
                    _ => root.join(out).join(format!("{stem}.{}", a.format.as_deref().unwrap_or("pdf"))),
                });
            }
        }
        return Ok(a);
    }
    // An included file: engrave it in the context of the whole work.
    let main_dir = main.parent().unwrap_or(Path::new("."));
    let Ok(rel) = input.strip_prefix(main_dir) else { return layouts::no_project(a) };
    let rel = rel.to_string_lossy().replace('\\', "/");
    let src = overlay::read(&main).map_err(|e| format!("cannot read {}: {e}", main.display()))?;
    let load = |p: &str| overlay::read(&main_dir.join(p)).map_err(|e| e.to_string());
    let Some(owner) = rastrum_core::file_owner(&src, &load, &rel) else { return layouts::no_project(a) };
    eprintln!("{} is part of {}: engraving it in context", rel, main.display());
    if a.named_layout.is_some() {
        // A layout is of the whole work, whichever file asks for it.
        a.input = Some(main);
        layouts::set(&mut a, root.join("rastrum.toml"), cfg.layouts)?;
        return Ok(a);
    }
    if a.output.is_none() {
        let fmt = a.format.clone().unwrap_or_else(|| "pdf".into());
        a.output = Some(input.with_extension(fmt));
    }
    a.input = Some(main);
    layouts::set(&mut a, root.join("rastrum.toml"), cfg.layouts)?;
    if let Some(n) = owner.movement {
        if a.movements.is_empty() {
            a.movements.push((n + 1).to_string());
        }
    }
    if let Some(p) = owner.part {
        if a.parts.is_empty() && matches!(a.cmd.as_str(), "compile" | "c" | "engrave" | "svg") {
            a.parts.push(p);
        }
    }
    Ok(a)
}

fn output_format(args: &Args, out: &Path) -> String {
    args.format.clone().unwrap_or_else(|| out.extension().and_then(|e| e.to_str()).unwrap_or("pdf").to_ascii_lowercase())
}

/// Write a score or part score to `out`, in the format its name or `-f` gives.
fn typeset_ras(args: &Args, project: &Project, opts: &Options, out: &Path) -> Result<(), String> {
    let format = output_format(args, out);
    if exchange::is_format(&format) {
        return exchange::write(project, opts, out, &format).map(drop);
    }
    let doc = ras_document(project, opts)?;
    doc.export(out, &format, args.ppi)?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// Engrave a score and typeset it, printing its diagnostics.
fn ras_document(project: &Project, opts: &Options) -> Result<Doc, String> {
    let engraved = match project.engrave_measured(opts) {
        Ok(o) => o,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    project.report(&engraved.diagnostics);
    srcmap::record(&engraved, &project.path, &project.dir(), project.revisions.borrow().clone());
    typeset_with(&engraved, project.dir(), Some(project))
}

/// Lay a project out, have Typst measure the texts whose size the engraver
/// could only guess (markup, other fonts, show rules), and engrave it with what
/// it measured, so that texts neither collide nor leave gaps. If Typst cannot
/// measure them (a mistake in the score's markup), the estimates stand:
/// typesetting the engraving reports what is wrong.
/// `dir` is the score's folder, for files its Typst code imports.
pub fn with_measured_texts(src: &str, loader: rastrum_core::source::Loader, opts: &Options, dir: &Path) -> Result<rastrum_core::Output, Vec<Diagnostic>> {
    let texts = rastrum_core::measure::text_requests(&rastrum_core::outline_project(src, loader, opts)?, false);
    let extents = if texts.texts.is_empty() { None } else { measure_texts(&texts, dir) };
    match extents {
        Some(text_extents) => rastrum_core::engrave_project(src, loader, &Options { text_extents, ..opts.clone() }),
        None => rastrum_core::engrave_project(src, loader, opts),
    }
}

/// The extents of texts, in staff spaces, as the package typesets them.
fn measure_texts(texts: &rastrum_core::measure::TextRequests, dir: &Path) -> Option<std::collections::BTreeMap<String, rastrum_core::measure::Extent>> {
    let data = serde_json::to_value(texts).ok()?;
    let mut files = vec![("/__texts__.json".to_string(), serde_json::to_vec(&data).ok()?)];
    let (evaluators, evaluate, folders) = evaluators(&texts.typst);
    files.extend(evaluators);
    let main = format!("#import \"@local/rastrum:{}\": measure-texts\n{}", bundle::PKG_VERSION, evaluate.0)
        + &format!("#context [#metadata(measure-texts(json(\"/__texts__.json\"), evaluate: {})) <rastrum-text-extents>]\n", evaluate.1);
    if external::active() {
        let mut job = external::Job::generated(&main, files, &folders, dir).ok()?;
        if !external::needs_system_fonts(&data) {
            job = job.without_system_fonts();
        }
        return serde_json::from_str(&job.query("<rastrum-text-extents>").ok()?).ok();
    }
    #[cfg(feature = "embed-typst")]
    {
        let mut w = world::RWorld::new(dir.to_path_buf(), main, true);
        for (path, data) in files {
            w.add_project_file(&path, data);
        }
        let found = w.query_value("rastrum-text-extents");
        watch::depend_on(w.dependencies());
        serde_json::from_value(found?).ok()
    }
    #[cfg(not(feature = "embed-typst"))]
    unreachable!("without embedded Typst, the installed one is always used")
}

/// What evaluates the code of a score's ```` ```typst ```` blocks: Typst finds
/// the files that code names from the file that evaluates it, so each folder
/// with a block has a file of ours that does. Returns the files, the document's
/// imports of them with the `evaluate:` argument, and the folders.
fn evaluators(blocks: &[rastrum_core::embed::TypstOut]) -> (Vec<(String, Vec<u8>)>, (String, String), Vec<String>) {
    let mut dirs: Vec<&str> = blocks.iter().map(|b| b.dir.as_str()).collect();
    dirs.sort();
    dirs.dedup();
    let (mut files, mut imports, mut entries, mut folders) = (vec![], String::new(), String::new(), vec![]);
    for (i, d) in dirs.into_iter().enumerate() {
        let path = in_folder(d, EVALUATOR);
        files.push((path.clone(), b"#let evaluate(code, ..args) = eval(code, ..args)\n".to_vec()));
        imports.push_str(&format!("#import {}: evaluate as evaluate-{i}\n", quoted(&path)));
        entries.push_str(&format!("{}: evaluate-{i}, ", quoted(d)));
        folders.push(d.to_string());
    }
    files.dedup();
    let arg = if folders.is_empty() { "none".to_string() } else { format!("({entries})") };
    (files, (imports, arg), folders)
}

/// The file in each folder that evaluates its Typst code.
const EVALUATOR: &str = "__rastrum_eval__.typ";

/// The path of `file` in folder `dir` of a project, from its root. (Typst
/// reads nothing outside the root, so a folder beside it is taken as the
/// root.)
fn in_folder(dir: &str, file: &str) -> String {
    if dir.is_empty() || dir.starts_with("..") { format!("/{file}") } else { format!("/{dir}/{file}") }
}

/// A Typst string.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Marks an error message that is already drawn (diagnostics), so it is
/// printed as it is rather than after `error: `.
pub const RENDERED: &str = "\u{1}";

/// Typeset an engraving as the standalone score document `compile` writes:
/// its paper and margins, title block, footer and the embedded fonts. The
/// documentation's examples go through this too, so they match real output.
pub fn typeset(engraved: &rastrum_core::Output, dir: PathBuf) -> Result<Doc, String> {
    typeset_with(engraved, dir, None)
}

/// Typeset; when Typst fails inside the package and `files` has the score's
/// sources, report mistakes in its Typst markup at their place in the `.ras`
/// files (E0204) rather than in the package. With an installed Typst (see
/// `external`) the document is laid out only when it is written.
pub fn typeset_with(engraved: &rastrum_core::Output, dir: PathBuf, files: Option<&dyn rastrum_core::diagnostic::Files>) -> Result<Doc, String> {
    // Each system's SVG is a file of its own, so the JSON stays small and a
    // system that did not change since the last compilation is the same file:
    // Typst reuses its decoded image and layout (see `watch`).
    let mut data = serde_json::to_value(engraved).map_err(|e| e.to_string())?;
    let mut svgs = vec![];
    if let Some(systems) = data.get_mut("systems").and_then(|s| s.as_array_mut()) {
        for (i, sys) in systems.iter_mut().enumerate() {
            if let Some(svg) = sys.get_mut("svg") {
                let path = format!("/__rastrum__/system-{i}.svg");
                let text = std::mem::replace(svg, serde_json::Value::String(path.clone()));
                svgs.push((path, text.as_str().unwrap_or_default().as_bytes().to_vec()));
            }
        }
    }
    let json = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
    let system_fonts = !external::active() || external::needs_system_fonts(&data);
    let (evaluators, evaluate, folders) = evaluators(&engraved.typst);
    let main = format!("#import \"@local/rastrum:{}\": engraved-document\n{}", bundle::PKG_VERSION, evaluate.0)
        + "#let data = json(\"/__rastrum__.json\")\n\
                #let data = data + (systems: data.systems.map(s => s + (svg: read(s.svg, encoding: none))))\n\
"
        + &format!("#engraved-document(data, evaluate: {})\n", evaluate.1);
    let mut generated = vec![("/__rastrum__.json".to_string(), json)];
    generated.extend(svgs);
    generated.extend(evaluators);
    if external::active() {
        let mut job = external::Job::generated(&main, generated, &folders, &dir)?.booklet(engraved.style.page.binding == "booklet");
        if !system_fonts {
            job = job.without_system_fonts();
        }
        let Some(files) = files else { return Ok(Doc::External(job)) };
        // Typst runs later, when the document is written: keep what it
        // takes to report the score's markup errors then.
        let (engraved, files) = (engraved.clone(), FileSnapshot::of(files));
        let explain = move || {
            let diags = markup_diagnostics(Some(&engraved), &files, &dir);
            (!diags.is_empty()).then(|| format!("{RENDERED}{}", rastrum_core::diagnostic::render_all(&diags, &files, color())))
        };
        return Ok(Doc::External(job.on_package_error(Box::new(explain))));
    }
    #[cfg(feature = "embed-typst")]
    return typeset_embedded(engraved, dir, files, main, generated);
    #[cfg(not(feature = "embed-typst"))]
    unreachable!("without embedded Typst, the installed one is always used")
}

#[cfg(feature = "embed-typst")]
fn typeset_embedded(engraved: &rastrum_core::Output, dir: PathBuf, files: Option<&dyn rastrum_core::diagnostic::Files>, main: String, generated: Vec<(String, Vec<u8>)>) -> Result<Doc, String> {
    let mut w = world::RWorld::new(dir.clone(), main, true);
    for (path, data) in generated {
        w.add_project_file(&path, data);
    }
    let compiled = w.compile_raw();
    // The files the score's Typst code imports and reads.
    watch::depend_on(w.dependencies());
    let errs = match compiled {
        // A booklet is written as its sheets, ready to print and fold.
        Ok(doc) if engraved.style.page.binding == "booklet" => return Ok(Doc::Paged(doc::impose_booklet(&doc))),
        Ok(doc) => return Ok(Doc::Paged(doc)),
        Err(errs) => errs,
    };
    if let Some(files) = files {
        if errs.iter().any(|e| w.in_score_code(e)) {
            let diags = markup_diagnostics(Some(engraved), files, &dir);
            if !diags.is_empty() {
                return Err(format!("{RENDERED}{}", rastrum_core::diagnostic::render_all(&diags, files, color())));
            }
        }
    }
    Err(format!("{RENDERED}{}", errs.iter().map(|e| w.format_diag(e)).collect::<Vec<_>>().join("\n")))
}

/// The sources of a score, copied, to report diagnostics in after the
/// project that read them is gone.
struct FileSnapshot {
    names: HashMap<String, String>,
    texts: HashMap<String, String>,
    included: Vec<String>,
}

impl FileSnapshot {
    fn of(files: &dyn rastrum_core::diagnostic::Files) -> FileSnapshot {
        let included = files.included();
        let all = std::iter::once(String::new()).chain(included.iter().cloned());
        let (mut names, mut texts) = (HashMap::new(), HashMap::new());
        for f in all {
            names.insert(f.clone(), files.name(&f));
            if let Some(t) = files.text(&f) {
                texts.insert(f, t);
            }
        }
        FileSnapshot { names, texts, included }
    }
}

impl rastrum_core::diagnostic::Files for FileSnapshot {
    fn name(&self, file: &str) -> String {
        self.names.get(file).cloned().unwrap_or_else(|| file.to_string())
    }
    fn text(&self, file: &str) -> Option<String> {
        self.texts.get(file).cloned()
    }
    fn included(&self) -> Vec<String> {
        self.included.clone()
    }
}

/// Check each piece of Typst code in a score's sources on its own (markup in
/// text and header fields, `text()` arguments, show rules) and report its
/// errors where it is written. With the score's engraving, markup that is not
/// in the sources (from `--style`) is checked too, and reported without a
/// place if nothing else is wrong. `dir` is the score's folder.
fn markup_diagnostics(engraved: Option<&rastrum_core::Output>, files: &dyn rastrum_core::diagnostic::Files, dir: &Path) -> Vec<Diagnostic> {
    use rastrum_core::source::TypstKind;
    let main = files.text("").unwrap_or_default();
    let parsed = rastrum_core::parse(&main, &|p: &str| files.text(p).ok_or_else(|| format!("cannot read `{p}`")));
    let sources = &parsed.sources;
    let texts: Vec<&str> = engraved.iter().flat_map(|e| &e.systems).flat_map(|s| &s.texts).filter(|t| t.markup && !rastrum_core::ast::SymbolKind::is_role(t.role)).map(|t| t.text.as_str()).collect();
    // A system's texts share the dynamics any of them names.
    let mut names: Vec<String> = sources.typst.iter().filter(|t| matches!(t.kind, TypstKind::Text | TypstKind::Block)).map(|t| t.code.as_str()).chain(texts.iter().copied()).flat_map(rastrum_core::render::markup_dynamics).map(str::to_string).collect();
    names.sort();
    names.dedup();
    let mut seen: std::collections::HashSet<&str> = sources.typst.iter().map(|t| t.code.as_str()).collect();
    let unwritten: Vec<&str> = texts.into_iter().filter(|t| seen.insert(t)).collect();
    // All of it checked at once: with an installed Typst, one run.
    let modules = definition_modules(&sources.definitions);
    let mut queries: Vec<MarkupQuery> = sources
        .typst
        .iter()
        .map(|t| MarkupQuery {
            text: t.program(),
            names: if matches!(t.kind, TypstKind::Text | TypstKind::Block) { names.clone() } else { vec![] },
            dir: t.dir.clone(),
            modules: modules[..sources.definitions_for(t).len()].to_vec(),
            reads: t.kind == TypstKind::Block,
        })
        .collect();
    queries.extend(unwritten.iter().map(|t| MarkupQuery { text: t.to_string(), names: names.clone(), modules: modules.clone(), ..Default::default() }));
    let mut results = markup_errors_all(&queries, dir);
    let unwritten = results.split_off(sources.typst.len());
    let mut out: Vec<Diagnostic> = vec![];
    for (t, errors) in sources.typst.iter().zip(results) {
        for (range, msg, hints) in errors {
            let d = t.error(sources, range, msg, hints);
            // A file included twice is read twice.
            if !out.iter().any(|o| (&o.file, o.start, o.end, &o.message) == (&d.file, d.start, d.end, &d.message)) {
                out.push(d);
            }
        }
    }
    if out.is_empty() {
        for (_, msg, hints) in unwritten.into_iter().flatten() {
            let mut d = Diagnostic::unlocated(rastrum_core::Severity::Error, msg);
            d.code = rastrum_core::codes::E0204;
            d.help = hints;
            out.push(d);
        }
    }
    out
}

/// A Typst error in a piece of markup: its byte range in the markup, the
/// message and the hints.
pub(crate) type MarkupError = (std::ops::Range<usize>, String, Vec<String>);

/// A piece of a score's Typst code to check.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct MarkupQuery {
    pub text: String,
    /// The dynamics it may name.
    pub names: Vec<String>,
    /// The folder its paths are relative to.
    pub dir: String,
    /// The definitions it sees, as Typst files: (path from the root, text).
    pub modules: Vec<(String, String)>,
    /// It may read files, which can change.
    pub reads: bool,
}

impl MarkupQuery {
    /// What goes before the text to have all it may use.
    fn prefix(&self) -> String {
        let modules = self.modules.iter().map(|(path, _)| format!("#import {}: *\n", quoted(path)));
        self.names.iter().map(|n| format!("#let {n} = []\n")).chain(modules).collect()
    }
}

/// What the ```` ```typst ```` blocks of a score define, as a Typst file for
/// each, which sees those before it.
fn definition_modules(definitions: &[rastrum_core::source::Definitions]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (i, d) in definitions.iter().enumerate() {
        let seen: String = out.iter().map(|(path, _)| format!("#import {}: *\n", quoted(path))).collect();
        let own: String = d.statements.iter().map(|s| format!("#{s}\n")).collect();
        out.push((in_folder(&d.dir, &format!("__rastrum_typst_{i}__.typ")), seen + &own));
    }
    out
}

/// The Typst errors of each piece of markup, evaluated on its own with its
/// names (dynamics) defined: by the embedded Typst when rastrum has one,
/// else by the installed one. Results are kept, so that the language server
/// evaluates only what an edit changed.
fn markup_errors_all(queries: &[MarkupQuery], dir: &Path) -> Vec<Vec<MarkupError>> {
    type Known = HashMap<MarkupQuery, Vec<MarkupError>>;
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_with(HashMap::new);
    if known.len() > 10_000 {
        known.clear();
    }
    // What reads files is checked again each time.
    known.retain(|q, _| !q.reads && !q.modules.iter().any(|(_, text)| text.contains("import")));
    let mut seen = std::collections::HashSet::new();
    let new: Vec<MarkupQuery> = queries.iter().filter(|q| !known.contains_key(*q) && seen.insert(*q)).cloned().collect();
    #[cfg(feature = "embed-typst")]
    let results = Some(new.iter().map(|q| world::RWorld::markup_errors(q, dir)).collect::<Vec<_>>());
    #[cfg(not(feature = "embed-typst"))]
    let results = external::markup_errors(&new, dir);
    if let Some(results) = results {
        known.extend(new.into_iter().zip(results));
    }
    queries.iter().map(|q| known.get(q).cloned().unwrap_or_default()).collect()
}

fn compile(args: &Args) -> Result<(), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let out = args.output.clone().unwrap_or_else(|| {
        let out = path.with_extension(args.format.as_deref().unwrap_or("pdf"));
        args.named_layout.as_ref().map_or(out.clone(), |name| layouts::beside(&out, name))
    });
    let format = output_format(args, &out);
    if exchange::is_format(&format) {
        return exchange::compile(args, &out, &format).map(drop);
    }
    let doc = document(args)?;
    doc.export(&out, &format, args.ppi)?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// Compile the input, a `.ras` score or a `.typ` document, to laid-out pages.
/// Diagnostics are printed; an error comes back as the message to print.
fn document(args: &Args) -> Result<Doc, String> {
    let path = args.input.clone().ok_or("missing input file")?;
    if path.extension().map_or(false, |e| e == "typ") {
        let root = args.root.clone().or_else(|| path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let abs = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        if external::active() {
            if !abs.starts_with(&root) {
                return Err(format!("{} is outside the project root", abs.display()));
            }
            watch::depend_on([abs.clone()]);
            return Ok(Doc::External(external::Job::document(root, abs)));
        }
        #[cfg(feature = "embed-typst")]
        {
            let mut w = world::RWorld::new(root.clone(), String::new(), false);
            w.set_main_path(&abs)?;
            let doc = w.compile();
            watch::depend_on(w.dependencies());
            return doc.map(Doc::Paged);
        }
    }
    one_part(args)?;
    let project = Project::open(args)?;
    ras_document(&project, &engrave_opts(args))
}

fn one_part(args: &Args) -> Result<(), String> {
    if args.parts.len() > 1 {
        return Err("`compile` engraves one part score at a time; use `rastrum parts` for several".into());
    }
    Ok(())
}

/// Where `build` and `parts` write: the full score, the folder of the part
/// scores, and the format.
fn build_paths(args: &Args) -> Result<(PathBuf, PathBuf, String), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let fmt = args.format.clone().unwrap_or_else(|| "pdf".into());
    let (out, parts) = match (args.cmd.as_str(), &args.output) {
        ("parts", Some(dir)) => (path.with_extension(&fmt), dir.clone()),
        (_, Some(out)) => (out.clone(), out.with_extension("parts")),
        (_, None) => (path.with_extension(&fmt), path.with_extension("parts")),
    };
    Ok((out, parts, fmt))
}

/// The part scores, into `<input>.parts/` or `-o <dir>`.
fn parts(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let (_, dir, fmt) = build_paths(args)?;
    let plan = layouts::plan(args, &project, None, &dir, &fmt)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    layouts::write(args, &project, &plan)
}

/// Every layout of the project (see `layouts::plan`).
fn build(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let (out, dir, fmt) = build_paths(args)?;
    let plan = layouts::plan(args, &project, Some(&out), &dir, &fmt)?;
    if plan.iter().any(|p| p.def.is_part_score()) {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    layouts::write(args, &project, &plan)
}

fn check(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let opts = project.with_music_font(&Options { style: Value::Object(args.style.clone()), ..Default::default() });
    let mut diags = rastrum_core::check_project_with(&project.src, &|p: &str| project.load(p), &opts);
    // Typst code in the score (markup, `text()` arguments, show rules) is
    // checked by Typst itself.
    if !diags.iter().any(|d| d.is_error()) {
        if let Ok(out) = project.engrave(&plain_opts(args)) {
            diags.extend(markup_diagnostics(Some(&out), &project, &project.dir()));
        }
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&diags).map_err(|e| e.to_string())?);
        return if diags.iter().any(|d| d.is_error()) { Err(String::new()) } else { Ok(()) };
    }
    if project.report(&diags) {
        Err(String::new())
    } else {
        if diags.iter().all(|d| d.severity == rastrum_core::Severity::Info) {
            eprintln!("{}: ok", project.path.display());
        }
        Ok(())
    }
}

/// `rastrum migrate`: read the project the old way, when a note without an
/// accidental was natural whatever the key, and rewrite every note so that
/// it means the same now that note names follow the key signature.
///
/// A project pinned to a version is newer than that: [`migrate::run`] moves it
/// to this version.
fn migrate(args: &Args) -> Result<(), String> {
    let folder = args.input.as_deref().and_then(Path::parent).unwrap_or(Path::new("."));
    if let Some((config, pin)) = versions::pin_of(folder).filter(|(_, pin)| versions::is_pin(pin)) {
        return migrate::run(args, &config, &pin);
    }
    let project = Project::open(args)?;
    // (file, start, end) → the spellings for each key the note is played in,
    // and the spelling that means the same in every key. Both the score and
    // the part-score template, so music only in part scores is converted too.
    let mut notes: std::collections::BTreeMap<(String, usize, usize), (Vec<String>, String)> = Default::default();
    for template in [None, Some("parts".to_string())] {
        let opts = Options { legacy_pitch: true, template, style: Value::Object(args.style.clone()), ..Default::default() };
        let diags = match project.engrave(&opts) {
            Ok(out) => out.diagnostics,
            Err(d) => d,
        };
        let errors: Vec<Diagnostic> = diags.iter().filter(|d| d.is_error()).cloned().collect();
        if !errors.is_empty() {
            project.report(&errors);
            return Err("fix these errors first: nothing was changed".into());
        }
        for d in diags.iter().filter(|d| d.code == rastrum_core::codes::W0015) {
            let [here, anywhere] = &d.suggestions[..] else { continue };
            let e = notes.entry((here.file.clone(), here.start, here.end)).or_insert_with(|| (vec![], anywhere.replacement.clone()));
            if !e.0.contains(&here.replacement) {
                e.0.push(here.replacement.clone());
            }
        }
    }
    let mut by_file: std::collections::BTreeMap<String, Vec<(usize, usize, String)>> = Default::default();
    for ((f, s, e), (here, anywhere)) in notes {
        // A note played in several keys (in a variable) that would be
        // spelled differently in each keeps its accidental written out.
        let r = if here.len() == 1 { here[0].clone() } else { anywhere };
        let text = rastrum_core::diagnostic::Files::text(&project, &f).unwrap_or_default();
        if text.get(s..e) != Some(r.as_str()) {
            by_file.entry(f).or_default().push((s, e, r));
        }
    }
    let mut changed = 0;
    for (file, mut list) in by_file {
        let Some(mut text) = rastrum_core::diagnostic::Files::text(&project, &file) else { continue };
        list.sort_by(|a, b| b.0.cmp(&a.0));
        for (s, e, r) in &list {
            text.replace_range(*s..*e, r);
        }
        let path = if file.is_empty() { project.path.clone() } else { project.dir().join(&file) };
        if args.dry_run {
            eprintln!("{}: {} notes would change", path.display(), list.len());
        } else {
            std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            eprintln!("{}: {} notes converted", path.display(), list.len());
        }
        changed += list.len();
    }
    if changed == 0 {
        eprintln!("{}: nothing to change", project.path.display());
    }
    Ok(())
}

fn engrave_json(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    match project.engrave_measured(&engrave_opts(args)) {
        Ok(out) => {
            println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
            Ok(())
        }
        Err(d) => {
            project.report(&d);
            Err(String::new())
        }
    }
}

fn svg(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let out = project.engrave(&engrave_opts(args)).map_err(|d| {
        project.report(&d);
        String::new()
    })?;
    project.report(&out.diagnostics);
    let svg = out.to_combined_svg(out.style.page.system_gap + 2.0, 8.0);
    match &args.output {
        Some(p) => {
            std::fs::write(p, svg).map_err(|e| e.to_string())?;
            eprintln!("wrote {}", p.display());
        }
        None => print!("{svg}"),
    }
    Ok(())
}

/// `rastrum explain E0006`: the explanation of a code, as `rustc --explain`;
/// without a code, the list of codes.
fn explain(code: Option<&str>) -> Result<(), String> {
    use rastrum_core::codes;
    let Some(code) = code else {
        for c in codes::CODES {
            println!("{}  {}", c.code, c.title);
        }
        return Ok(());
    };
    let c = codes::explain(code).ok_or_else(|| format!("no diagnostic has the code `{code}`; `rastrum explain` lists them"))?;
    println!("{}: {}\n", c.code, c.title);
    print!("{}", c.explanation);
    Ok(())
}

fn style_list(args: &Args) -> Result<(), String> {
    let docs = rastrum_core::usage::style_docs();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&docs).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let q = args.query.as_deref().map(str::to_ascii_lowercase);
    // `rastrum style engraving`: the settings of one category.
    let cat = q.as_deref().and_then(rastrum_core::style::Category::from_name);
    for g in docs {
        let settings: Vec<_> = g
            .settings
            .iter()
            .filter(|s| match (cat, &q) {
                (Some(c), _) => s.category == c,
                (None, Some(q)) => s.key.contains(q.as_str()) || s.doc.to_ascii_lowercase().contains(q.as_str()),
                (None, None) => true,
            })
            .collect();
        if settings.is_empty() {
            continue;
        }
        println!("\x1b[1m{}\x1b[0m ({})", g.title, g.key);
        for s in settings {
            println!("  {:<36} {:<8} = {:<14} [{}]", s.key, s.ty, s.default.to_string(), s.category.name());
            println!("      {}", s.doc);
        }
        println!();
    }
    Ok(())
}

fn commands_list(args: &Args) -> Result<(), String> {
    let all = rastrum_core::usage::commands();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let q = args.query.as_deref().map(str::to_ascii_lowercase);
    for c in all {
        let hay = format!("{} {} {}", c.names.join(" "), c.category, c.doc).to_ascii_lowercase();
        if q.as_ref().map_or(false, |q| !hay.contains(q.as_str())) {
            continue;
        }
        let names: Vec<String> = c.names.iter().map(|n| format!("#{n}")).collect();
        println!("{}    [{}; {}]", c.signature(), c.category, c.place());
        println!("    {}", c.doc);
        for p in c.params {
            let kind = match p.kind {
                rastrum_core::commands::ParamKind::Required => "",
                rastrum_core::commands::ParamKind::Optional => ", optional",
                rastrum_core::commands::ParamKind::Named => ", named",
            };
            println!("    {} ({}{kind}): {}", p.name, p.values, p.doc);
        }
        if let Some(names) = c.common_names() {
            println!("    as every object: {}", names.replace('`', ""));
        }
        if names.len() > 1 {
            println!("    also: {}", names[1..].join(", "));
        }
        if !c.example.is_empty() {
            println!("    e.g.  {}", c.example);
        }
        println!();
    }
    Ok(())
}

fn instruments(query: Option<&str>) {
    use rastrum_core::instruments::ClefKind;
    let q = query.map(|q| q.to_ascii_lowercase());
    println!("{:<22} {:<24} {:<22} {:<16} {}", "ID", "NAME", "CLEF(S)", "TRANSPOSITION", "TRADITION");
    for i in rastrum_core::usage::instruments_by_family() {
        if let Some(q) = &q {
            let hay = format!("{} {} {} {} {:?}", i.id, i.name, i.tradition, i.aliases.join(" "), i.family).to_ascii_lowercase();
            if !hay.contains(q.as_str()) {
                continue;
            }
        }
        let clefs: Vec<String> = i
            .clefs
            .iter()
            .map(|c| match c {
                ClefKind::Percussion => format!("perc ({} line{})", i.staff_lines, if i.staff_lines == 1 { "" } else { "s" }),
                other => other.name().to_string(),
            })
            .collect();
        let others: Vec<&str> = i.other_clefs().iter().map(|c| c.name()).collect();
        let clefs = if others.is_empty() { clefs.join(" + ") } else { format!("{} ({})", clefs.join(" + "), others.join(", ")) };
        println!("{:<22} {:<24} {:<22} {:<16} {}", i.id, i.name, clefs, transposition_name(i.transposition), i.tradition);
    }
}

pub use rastrum_core::instruments::transposition_name;

/// Labels for a list of instrument ids: numbered when one appears more than once.
fn labels_for(insts: &[String]) -> Result<Vec<(String, &'static rastrum_core::instruments::Instrument)>, String> {
    let mut out = vec![];
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for id in insts {
        let inst = rastrum_core::instruments::lookup(id).ok_or_else(|| format!("unknown instrument `{id}` (see `rastrum instruments`)"))?;
        let total = insts.iter().filter(|i| rastrum_core::instruments::lookup(i).map(|x| x.id) == Some(inst.id)).count();
        let n = seen.entry(inst.id).or_default();
        *n += 1;
        out.push((if total > 1 { format!("{}{}", inst.id, n) } else { inst.id.to_string() }, inst));
    }
    Ok(out)
}

/// Starting music for a part body, one line per staff, each line indented by `indent`.
fn starter_music(inst: &rastrum_core::instruments::Instrument, indent: &str) -> String {
    if inst.clefs.len() > 1 {
        inst.clefs.iter().map(|_| format!("{indent}#staff[ c4 d e f | g1 |. ]\n")).collect()
    } else if inst.percussion {
        format!("{indent}{}\n", if inst.staff_lines >= 5 { "hh8 hh <hh sn> hh hh hh <hh sn> hh | <cr bd>1 |." } else { "x4 x x x | x1 |." })
    } else {
        format!("{indent}c4 d e f | g1 |.\n")
    }
}

/// A file name or handle from a title: `Allegro con brio` → `allegro-con-brio`.
fn slug(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("m-{s}") } else { s }
}

fn new_score(args: &Args) -> Result<(), String> {
    if !args.new_movements.is_empty() {
        return new_project(args);
    }
    let path = args.input.clone().ok_or("usage: rastrum new <file.ras> [--instruments violin,cello]")?;
    if path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    let insts = if args.instruments.is_empty() { vec!["piano".to_string()] } else { args.instruments.clone() };
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").replace(['-', '_'], " ");
    let mut s = format!("#set info(title: [{title}], composer: [])\n#key(c, major)\n#time(4/4)\n#tempo[Moderato]\n\n");
    for (label, inst) in labels_for(&insts)? {
        s.push_str(&format!("#part({label})[\n{}]\n\n", starter_music(inst, "  ")));
    }
    std::fs::write(&path, s).map_err(|e| e.to_string())?;
    eprintln!("created {} — compile with `rastrum compile {}`", path.display(), path.display());
    Ok(())
}

/// The `rastrum.toml` of a new project: it pins the version, and lists what
/// `rastrum build` writes.
fn new_config() -> String {
    format!(
        "[project]
main = \"score.ras\"
output = \"build/\"
rastrum = \"{}\"    # the version of Rastrum it is for

# What `rastrum build` writes: the full score, and a part score for each player.
[layouts.score]

[layouts.parts]
template = \"parts\"
per-player = true
",
        env!("CARGO_PKG_VERSION")
    )
}

/// `rastrum new <folder> --movements "A,B" [--layout by-movement|by-player]`:
/// a project folder with `rastrum.toml`, a main file, and
/// one file per movement or per player and movement.
fn new_project(args: &Args) -> Result<(), String> {
    let dir = args.input.clone().ok_or("usage: rastrum new <folder> --movements \"Allegro,Adagio\" [--layout by-movement|by-player]")?;
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    let by_player = match args.layout.as_deref() {
        None | Some("by-movement") => false,
        Some("by-player") => true,
        Some(other) => return Err(format!("unknown layout `{other}` (by-movement or by-player)")),
    };
    let insts = if args.instruments.is_empty() { vec!["piano".to_string()] } else { args.instruments.clone() };
    let players = labels_for(&insts)?;
    let title = dir.file_name().and_then(|s| s.to_str()).unwrap_or("Untitled").replace(['-', '_'], " ");
    let write = |rel: &str, text: String| -> Result<(), String> {
        let p = dir.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, text).map_err(|e| format!("cannot write {}: {e}", p.display()))
    };
    write("rastrum.toml", new_config())?;
    let mut main = format!("#set info(title: [{title}], composer: [])\n\n");
    // Each movement names its players; the first gives their names. A player
    // with no part in a movement is tacet there.
    for (i, name) in args.new_movements.iter().enumerate() {
        let n = i + 1;
        let handle = slug(name);
        let head = format!("#movement({handle}, title: \"{name}\")[\n  #key(c, major)\n  #time(4/4)\n");
        let part = |label: &str, inst: &rastrum_core::instruments::Instrument| -> String {
            if n == 1 {
                format!("#part({label}, name: \"{}\", short: \"{}\")", inst.name, inst.short)
            } else {
                format!("#part({label})")
            }
        };
        if by_player {
            let mut m = head;
            for (label, inst) in &players {
                m.push_str(&format!("  {}[ #include \"parts/{label}/{n}.ras\" ]\n", part(label, inst)));
                write(&format!("parts/{label}/{n}.ras"), starter_music(inst, ""))?;
            }
            main.push_str(&format!("{m}]\n\n"));
        } else {
            let file = format!("{n}-{handle}.ras");
            let mut m = head;
            for (label, inst) in &players {
                m.push_str(&format!("  {}[\n{}  ]\n", part(label, inst), starter_music(inst, "    ")));
            }
            m.push_str("]\n");
            write(&file, m)?;
            main.push_str(&format!("#include \"{file}\"\n"));
        }
    }
    write("score.ras", main)?;
    eprintln!("created {}/ — build it with `cd {} && rastrum build`", dir.display(), dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {

    /// With the embedded Typst, or the installed one in a build without it.
    #[test]
    fn typst_markup_errors_point_into_the_score() {
        let src = "#part(violin)[ c4 d #markup[*dolce* #foo bar] e f-#markup[ok #p] ]\n";
        let out = rastrum_core::engrave(src, &Options::default()).unwrap();
        let files = std::collections::HashMap::new();
        let shown = rastrum_core::diagnostic::MapFiles { main_name: "m.ras", main: src, files: &files };
        let diags = markup_diagnostics(Some(&out), &shown, &std::env::temp_dir());
        assert_eq!(diags.len(), 1, "{diags:?}");
        let d = &diags[0];
        assert_eq!((d.code, d.line, d.column, &src[d.start..d.end]), ("E0204", 1, 38, "foo"));
        let pdf = std::env::temp_dir().join(format!("rastrum-markup-{}.pdf", std::process::id()));
        let err = typeset_with(&out, std::env::temp_dir(), Some(&shown)).and_then(|d| d.export(&pdf, "pdf", 72.0)).unwrap_err();
        assert!(err.contains("error[E0204]: unknown variable: foo"), "{err}");
    }

    /// Blocks of Typst find their files from the folder they are written in,
    /// and what they define is there for the music's texts.
    #[test]
    fn typst_blocks_read_files_and_define_names() {
        let dir = std::env::temp_dir().join(format!("rastrum-blocks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mv")).unwrap();
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        write("mv/h.typ", "#let soft(it) = text(fill: red, it)");
        write("mv/a.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>");
        write("mv/one.ras", "```typst\n#import \"h.typ\": soft\n#image(\"a.svg\", width: 1cm)\n```\n");
        write("m.ras", "#set page(size: a5)\n#include \"mv/one.ras\"\n#part(violin)[ c4^#markup[#soft[x]] d e f ]\n```typst\n#pagebreak()\n#soft[end]\n```\n");
        let args = Args { input: Some(dir.join("m.ras")), ..Default::default() };
        let project = Project::open(&args).unwrap();
        let out = project.engrave_measured(&engrave_opts(&args)).unwrap();
        assert_eq!(markup_diagnostics(None, &project, &dir).iter().map(|d| d.full_text()).collect::<Vec<_>>(), Vec::<String>::new());
        assert_eq!(typeset(&out, dir.clone()).unwrap().svgs().unwrap().len(), 2);
        // A mistake in one is reported in its file.
        write("mv/one.ras", "```typst\n#image(\"b.svg\")\n```\n");
        let project = Project::open(&args).unwrap();
        project.engrave(&engrave_opts(&args)).unwrap();
        let found: Vec<_> = markup_diagnostics(None, &project, &dir).into_iter().map(|d| (d.code, d.file, d.line, d.column)).collect();
        assert_eq!(found, [("E0204", "mv/one.ras".to_string(), 2, 8), ("E0204", String::new(), 3, 28), ("E0204", String::new(), 6, 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every kind of Typst code in a score is reported where it is written,
    /// each time it is, and not where the same text stands in a comment.
    #[test]
    fn typst_errors_are_found_wherever_typst_code_is_written() {
        let part = "// not here: [#foo]\n#show mark: nope\n#part(violin)[ c4^#markup[ #foo ] d_#markup(fill: rde)[x] e^#markup[é #foo] f ]\n";
        let src = "#set info(title: [A #bar])\n#set text(fill: blu)\n#include \"violin.ras\"\n#part(cello)[ c4 #line(dashed, text: [#baz]) d e f #endline | c1^#markup[#p #emph(p)] ]\n";
        let files = std::collections::HashMap::from([("violin.ras".to_string(), part.to_string())]);
        let shown = rastrum_core::diagnostic::MapFiles { main_name: "m.ras", main: src, files: &files };
        let mut found: Vec<_> = markup_diagnostics(None, &shown, &std::env::temp_dir())
            .into_iter()
            .map(|d| {
                assert_eq!(d.code, "E0204");
                let text = if d.file.is_empty() { src } else { part };
                (d.file.clone(), d.line, text[d.start..d.end].to_string())
            })
            .collect();
        found.sort();
        let at = |f: &str, l: usize, t: &str| (f.to_string(), l, t.to_string());
        assert_eq!(found, [at("", 1, "bar"), at("", 2, "blu"), at("", 4, "baz"), at("violin.ras", 2, "nope"), at("violin.ras", 3, "foo"), at("violin.ras", 3, "foo"), at("violin.ras", 3, "rde")]);
    }

    use super::*;

    /// Typst measures markup the engraver cannot read, and the texts stack
    /// by their real widths.
    #[test]
    fn markup_is_laid_out_with_its_real_width() {
        // The estimate sees no text in `#upper("…")`, and too much in `#hide`.
        let src = r#"#part(violin)[ b4^#markup[#upper("molto espressivo")] b^#markup[x] b b | b4^#markup[#text(size: 1pt)[molto espressivo]] b^#markup[y] b b ]"#;
        let opts = Options { width: Some(100.0), ..Default::default() };
        let engrave = |o: &Options| rastrum_core::engrave(src, o);
        let raised = |out: &rastrum_core::Output| {
            let y: Vec<f64> = out.systems[0].texts.iter().filter(|t| t.role == "expression").map(|t| t.y).collect();
            (y[1] < y[0] - 1.0, y[3] < y[2] - 1.0)
        };
        assert_eq!(raised(&engrave(&opts).unwrap()), (false, true));
        assert_eq!(raised(&with_measured_texts(src, &rastrum_core::source::no_loader, &opts, Path::new(".")).unwrap()), (true, false));
        // Markup Typst cannot evaluate keeps its estimate, for typesetting to report.
        assert!(with_measured_texts("#part(violin)[ c4^#markup[#foo] d e f ]", &rastrum_core::source::no_loader, &opts, Path::new(".")).is_ok());
    }

    /// Show rules that make a text larger or put it in a frame make room for it.
    #[test]
    fn show_rules_that_enlarge_a_text_move_it() {
        let ys = |rule: &str, music: &str, role: &str| {
            let src = format!("{rule}\n#part(violin)[ {music} ]");
            let out = with_measured_texts(&src, &rastrum_core::source::no_loader, &Options { width: Some(60.0), ..Default::default() }, Path::new(".")).unwrap();
            let sys = &out.systems[0];
            sys.texts.iter().find(|t| t.role == role).unwrap().y - sys.staves[0]
        };
        // 1.75 mm to a staff space: a 7 mm frame reaches 4 spaces further.
        let frame = |e: &str| format!("#show {e}: box.with(inset: 7mm)");
        let moved = |e: &str, music: &str, role: &str| ys(&frame(e), music, role) - ys("", music, role);
        let near = |a: f64, b: f64| (a - b).abs() < 0.06;
        let mark = moved("mark", "#mark b1", "rehearsal");
        assert!(near(mark, -4.0), "round the mark's box: {mark}");
        // Without an enclosure the frame holds the descenders, a quarter of the size.
        let text = moved("markup", "b1^\"x\"", "expression");
        assert!((-4.0..-3.0).contains(&text), "{text}");
        assert!(near(moved("markup", "b1_\"x\"", "expression"), 4.0));
        // Twice the size doubles the descent, and the ascent of a text below.
        let double = "#show markup: set text(size: 2em)";
        let up = ys(double, "b1^\"x\"", "expression") - ys("", "b1^\"x\"", "expression");
        let down = ys(double, "b1_\"x\"", "expression") - ys("", "b1_\"x\"", "expression");
        assert!((-0.7..-0.4).contains(&up) && (1.3..1.6).contains(&down), "{up} {down}");
        // A rule that leaves the size alone leaves the text where it was.
        assert!(near(ys("#show markup: set text(fill: red)", "b1^\"x\"", "expression"), ys("", "b1^\"x\"", "expression")));
    }

    /// Headings are in the middle of the page (`movements.heading-align`), on paper and on pages that fit the music, whether or not the
    /// movement has credits.
    #[cfg(feature = "embed-typst")]
    #[test]
    fn centered_movement_headings_are_in_the_middle() {
        use typst::layout::{Frame, FrameItem};
        // The left and right ends of every text on a page, in points.
        fn texts(frame: &Frame, x: f64, out: &mut Vec<(String, f64, f64)>) {
            for (pos, item) in frame.items() {
                let x = x + pos.x.to_pt();
                match item {
                    FrameItem::Group(g) => texts(&g.frame, x + g.transform.tx.to_pt(), out),
                    FrameItem::Text(t) => out.push((t.text.to_string(), x, x + t.width().to_pt())),
                    _ => {}
                }
            }
        }
        let head = "#set info(title: [Sonatina with a title wider than its music])\n";
        let short = "#movement(title: \"One\")[ #part(fl)[ c1 |. ] ]\n#movement(title: \"Two\")[ #set info(composer: [A. Composer]) #part(fl)[ c1 | d1 | e1 |. ] ]\n";
        let long = "#movement(title: \"One\")[ #part(fl)[ c1 |. ] ]\n#movement(title: \"Two, whose name is much wider than any of its music\")[ #part(fl)[ c1 |. ] ]\n";
        assert_eq!(rastrum_core::style::Style::default().movements.heading_align, "center");
        for (src, align, start, paper) in ["", head]
            .iter()
            .flat_map(|h| [short, long].map(|m| format!("{h}{m}")))
            .flat_map(|s| ["left", "center"].map(|a| (s.clone(), a)))
            .flat_map(|(s, a)| ["system", "page"].map(|b| (s.clone(), a, b)))
            .flat_map(|(s, a, b)| ["auto", "a4"].map(|p| (s.clone(), a, b, p)))
        {
            let style = serde_json::json!({"movements.heading-align": align, "movements.start": start, "page.size": paper});
            let out = rastrum_core::engrave(&src, &Options { style, ..Default::default() }).unwrap();
            let margin = out.page.margin_left_mm * 72.0 / 25.4;
            let Doc::Paged(doc) = typeset(&out, std::env::temp_dir()).unwrap() else { unreachable!() };
            let mut seen = 0;
            for page in doc.pages() {
                let width = page.frame.width().to_pt();
                let mut found = vec![];
                texts(&page.frame, 0.0, &mut found);
                for (text, a, b) in found {
                    let case = format!("{text} at {a}..{b} of {width}: {align}, {start}, {paper}\n{src}");
                    assert!(a > margin - 0.5 && b < width - margin + 0.5, "off the page: {case}");
                    if text.starts_with("I. ") || text.starts_with("II. ") {
                        seen += 1;
                        let off = if align == "center" { (a + b) / 2.0 - width / 2.0 } else { a - margin };
                        assert!(off.abs() < 0.5, "{off} off: {case}");
                    } else if text.starts_with("Sonatina") {
                        assert!(((a + b) / 2.0 - width / 2.0).abs() < 0.5, "title: {case}");
                    }
                }
            }
            assert_eq!(seen, 2, "{align}, {start}, {paper}\n{src}");
        }
    }

    /// The systems of a full page move apart to reach its bottom margin.
    #[cfg(feature = "embed-typst")]
    #[test]
    fn systems_fill_the_page() {
        use typst::layout::{Frame, FrameItem};
        // The top and bottom of every system on a page, in points.
        fn systems(frame: &Frame, y: f64, out: &mut Vec<(f64, f64)>) {
            for (pos, item) in frame.items() {
                let y = y + pos.y.to_pt();
                match item {
                    FrameItem::Group(g) => systems(&g.frame, y, out),
                    FrameItem::Image(_, size, _) if size.x.to_pt() > 150.0 => out.push((y, y + size.y.to_pt())),
                    _ => {}
                }
            }
        }
        // For each page: the space left under its systems, and between them.
        let pages = |src: &str, style: serde_json::Value| {
            let out = rastrum_core::engrave(src, &Options { style, ..Default::default() }).unwrap();
            let Doc::Paged(doc) = typeset(&out, std::env::temp_dir()).unwrap() else { unreachable!() };
            let bottom = out.page.margin_bottom_mm * 72.0 / 25.4;
            doc.pages()
                .iter()
                .map(|p| {
                    let mut found = vec![];
                    systems(&p.frame, 0.0, &mut found);
                    let gaps = found.windows(2).map(|w| w[1].0 - w[0].1).collect::<Vec<_>>();
                    (p.frame.height().to_pt() - bottom - found.last().unwrap().1, gaps)
                })
                .collect::<Vec<_>>()
        };
        // Bar 5 has a very high note.
        let music = |lines: usize| format!("#set info(title: [Study])\n#set page(paper: \"a5\")\n#part(fl)[ c'8 d e f g a b c | c, d e f g a b c | c, d e f g a b c | c, d e f g a b c | c, d e f g'' a,, b c | {} c1 |. ]", "c,8 d e f g a b c | ".repeat(lines));
        let gap = 4.0 * 1.75 * 72.0 / 25.4;
        let none = pages(&music(40), serde_json::json!({"page.justify": "none"}));
        assert!(none[0].0 > 5.0 && none.iter().all(|p| p.1.iter().all(|g| (g - gap).abs() < 0.1)), "{none:?}");
        let auto = pages(&music(40), serde_json::json!({}));
        assert_eq!(none.len(), auto.len());
        for (left, gaps) in &auto[..auto.len() - 1] {
            assert!(left.abs() < 0.1, "{auto:?}");
            assert!(gaps.iter().all(|g| *g > gap - 0.1), "{auto:?}");
        }
        // Less goes where one high note already keeps the systems apart.
        let least = auto[0].1.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(auto[0].1.iter().any(|g| *g > least + 2.0), "{auto:?}");
        // One system too many for the pages: they close up to take it in.
        let short = |lines| {
            let last = |justify: &str| pages(&music(lines), serde_json::json!({"page.justify": justify}));
            (last("none"), last("auto"))
        };
        assert!((10..40).any(|n| { let (none, auto) = short(n); none.last().unwrap().1.is_empty() && auto.len() < none.len() }));
        // Large systems fill their pages too: their staves move apart.
        let parts = ["flute", "oboe", "clarinet", "bassoon", "horn", "trumpet", "violin", "cello"];
        let score = parts.map(|p| format!("#part({p})[ {} c1 |. ]\n", "c4 d e f | ".repeat(60))).concat();
        let score = format!("#set page(paper: \"a4\")\n#time(4/4)\n{score}");
        for (left, _) in pages(&score, serde_json::json!({})).iter().rev().skip(1) {
            assert!(left.abs() < 0.5, "{left}");
        }
        let still = pages(&score, serde_json::json!({"page.max-staff-spread": 0}));
        assert!(still[0].0 > 5.0 || still[0].1.iter().any(|g| *g > 30.0), "{still:?}");
        // Pages a little too low for two systems: the staves close up, rather
        // than leave each system a page.
        let high = rastrum_core::engrave(&score, &Options::default()).unwrap();
        let mm = high.systems[..4].iter().map(|s| s.height).fold(0.0, f64::max) * high.page.staff_space_mm;
        let low = score.replace("\"a4\"", &format!("\"210mm x {}mm\"", 2.0 * mm + 33.0 + 2.0));
        let (apart, close) = (pages(&low, serde_json::json!({"staves.least-gap": 20})), pages(&low, serde_json::json!({})));
        assert!(apart[0].1.is_empty() && close[0].1.len() == 1 && close.len() < apart.len(), "{apart:?} {close:?}");
        assert!(close.iter().all(|p| p.0 > -0.01) && close[0].0 < 0.5, "{close:?}");
        // And systems are shared out: no page gets one where another has three.
        let count = |p: &[(f64, Vec<f64>)]| p[..p.len() - 1].iter().map(|p| p.1.len() + 1).collect::<Vec<_>>();
        assert!(count(&close).iter().all(|n| *n == 2), "{close:?}");
        // A page with little on it is not stretched, unless asked.
        let few = pages(&music(0), serde_json::json!({}));
        assert!(few[0].0 > 50.0, "{few:?}");
        let all = pages(&music(0), serde_json::json!({"page.justify": "all"}));
        assert!(all[0].0.abs() < 0.1, "{all:?}");
    }

    /// An edit in one system leaves the other pages as they were, to the hash
    /// the preview names them by, so that it renders and loads only one.
    #[cfg(feature = "embed-typst")]
    #[test]
    fn an_edit_changes_only_its_page() {
        let line = "c'8 d e f g a b c | ".repeat(6);
        let part = |note: &str| format!("#part(fl, name: \"Flute\")[ {line} #mark {line} c'8 d e {note} g a b c | {line} c1 |. ]");
        let head = "#set info(title: [Study], composer: [A. Composer], copyright: [Free])\n#set page(paper: \"a6\")\n";
        let one = |note: &str| format!("{head}{}", part(note));
        let two = |note: &str| format!("{head}#movement(title: \"One\")[ {} ]\n#movement(title: \"Two\")[ #set info(composer: [B. Composer]) {} ]", part("f"), part(note));
        let pages = |src: &str, style: &serde_json::Value| {
            let out = rastrum_core::engrave(src, &Options { style: style.clone(), ..Default::default() }).unwrap();
            let Doc::Paged(doc) = typeset(&out, std::env::temp_dir()).unwrap() else { unreachable!() };
            doc.pages().iter().map(typst::utils::hash128).collect::<Vec<_>>()
        };
        let edits: [&dyn Fn(&str) -> String; 2] = [&one, &two];
        for score in edits {
            for style in [serde_json::json!({}), serde_json::json!({"layout.template": "parts"}), serde_json::json!({"page.binding": "duplex"}), serde_json::json!({"system-dividers.show": "all"})] {
                let (a, b) = (pages(&score("f"), &style), pages(&score("a"), &style));
                let changed: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
                assert!(a.len() == b.len() && a.len() >= 3, "{style}: {} pages", a.len());
                assert_eq!(changed.len(), 1, "{style}: pages {changed:?} of {} changed", a.len());
            }
        }
    }

    /// A booklet's pages, padded to a multiple of four, go two to a sheet.
    #[cfg(feature = "embed-typst")]
    #[test]
    fn booklets_are_imposed_on_sheets() {
        let bars = "c'8 d e f g a b c | ".repeat(8);
        let src = format!("#set page(paper: \"a6\")\n#time(4/4)\n#part(fl)[ {bars} c1 |. ]\n");
        let pages = |style: serde_json::Value| {
            let out = rastrum_core::engrave(&src, &Options { style, ..Default::default() }).unwrap();
            match typeset(&out, std::env::temp_dir()).unwrap() {
                Doc::Paged(d) => d.pages().iter().map(|p| (p.frame.width().to_mm().round(), p.frame.height().to_mm().round())).collect::<Vec<_>>(),
                _ => unreachable!(),
            }
        };
        let plain = pages(serde_json::json!({}));
        assert!(plain.len() >= 2 && plain.iter().all(|&p| p == (105.0, 148.0)), "{plain:?}");
        // Music that starts on the left gets a title page before it.
        let lead = if plain.len() % 2 == 0 { 1 } else { 0 };
        let sheets = pages(serde_json::json!({"page.binding": "booklet"}));
        assert_eq!(sheets, vec![(210.0, 148.0); (plain.len() + lead).div_ceil(4) * 2], "{} pages", plain.len());
    }

    #[test]
    fn set_values_are_typed() {
        let a = parse_args(["compile", "x.ras", "--set", "beams.thickness=0.6", "--set", "bar-numbers.show=all", "--paper", "auto", "--condensed"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!(a.style["beams.thickness"], serde_json::json!(0.6));
        assert_eq!(a.style["bar-numbers.show"], serde_json::json!("all"));
        assert_eq!(a.style["page.size"], serde_json::json!("auto"));
        assert_eq!(a.style["condense.enabled"], serde_json::json!(true));
    }
}
