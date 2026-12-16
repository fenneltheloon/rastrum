//! `rastrum` — command-line compiler for Rastrum scores.
//!
//! `.ras` files are engraved natively and typeset with the embedded Typst
//! compiler; `.typ` documents can also be compiled, with the Rastrum package
//! available as `@local/rastrum:0.1.0` (and `@preview/rastrum:0.1.0`).

mod fonts;
mod lsp;
mod mdbook;
mod overlay;
mod preview;
mod profile;
mod srcmap;
mod watch;
mod world;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rastrum_core::{Diagnostic, Options};
use serde_json::{Map, Value};

const HELP: &str = "\
rastrum — a modern music engraver built on Typst

USAGE:
  rastrum compile [<input.ras|input.typ>] [-o <output>] [options]
  rastrum watch   [<input.ras|input.typ>] [-o <output>] [options]
                                                    compile, then recompile on every change
  rastrum preview [<input.ras|input.typ>] [--port <n>] [--open] [--jump <command>] [options]
                                                    live preview in the browser, updated as you type;
                                                    --jump runs a command on a click, e.g.
                                                    --jump \"code -g {file}:{line}:{column}\"
  rastrum build   [<input.ras>] [-o <score.pdf>] [options]   full score and every part score
  rastrum parts   [<input.ras>] [-o <dir>] [options]   one part score per part
  rastrum check   [<input.ras>] [--json]            report errors and warnings
  rastrum explain [<code>]                          explain a diagnostic code, e.g. E0006
  rastrum migrate [<input.ras>] [--dry-run]         rewrite a score from before note names
                                                    followed the key (run it once per file)
  rastrum engrave <input.ras> [options]             raw engraving as JSON
  rastrum svg     <input.ras> [-o out.svg]          standalone SVG of all systems
  rastrum style   [<search>] [--json]               list every style setting; `layout`,
                                                    `notation` or `engraving` lists one kind
  rastrum commands [<search>] [--json]              list every music command
  rastrum instruments [<search>]                    list instrument defaults
  rastrum new <file.ras> [--instruments a,b,c]      start a new score
  rastrum new <folder> --movements \"A,B\" [--layout by-movement|by-player] [--instruments a,b]
                                                    start a project of several movements
  rastrum lsp                                       language server (stdio), with the preview
  rastrum profile [<input.ras>]                     time each phase of a compilation
  rastrum mdbook                                    mdbook preprocessor (see docs)

OPTIONS:
  -o, --output <path>        output file (.pdf, .svg or .png); default: input with .pdf
  -f, --format <fmt>         pdf | svg | png (default: from output extension)
  --paper <size>             a4 (default), a3, a5, letter, legal, tabloid, b4, …
                             any Typst paper name; a custom size like `230mm x 305mm`
                             or `9in x 12in`; or `auto` to fit the page to the music
  --landscape                rotate the paper
  --staff-space <mm>         distance between staff lines (default: by staff count)
  --set <key>=<value>        override a style setting (repeatable), e.g.
                             --set beams.thickness=0.6 --set bar-numbers.show=all
  --condensed                condense like instruments onto shared staves and
                             hide empty staves (style `condense.enabled`)
  --transpose <mode>         written (default) or concert
  --part <label>             engrave the part score of this part (`compile`), or only
                             these parts (`parts`, `build`; repeatable)
  --only <label>             a full score of only these parts (repeatable)
  --template <score|parts|lead-sheet|blank>
                             engrave the input with the score template, the
                             part-score template (e.g. a file of the parts that
                             several players share), the lead-sheet template or
                             `blank` (empty staves filling the page);
                             overrides the file's `#set layout(template: …)`
  --font <name>              text font (style `text.font`, default Noto Serif)
  --music-font <name|file>   SMuFL music font (style `music.font`, default Bravura)
  --font-path <path>         a folder (searched recursively) or font file to load
                             fonts from, text and music (repeatable; also
                             RASTRUM_FONT_PATHS, separated like PATH)
  --ignore-system-fonts      use only the bundled fonts and the font paths
  --width <staff spaces>     system width, overriding the page
  --ppi <n>                  resolution for PNG output (default 144)
  --movement <handle|n>      only this movement of a work (repeatable)
  --watch, -w                rebuild whenever a file of the project changes
                             (`compile`, `build`, `parts`)
  --port <n>                 port for `preview` (default 3737; 0: any free port)
  --open                     open the `preview` in the default browser
  --root <dir>               project root for .typ files (default: input's folder)
  --color <when>             auto (default), always or never: colour diagnostics
                             (auto: when writing to a terminal and NO_COLOR is unset)

PROJECTS:
  A rastrum.toml in the current folder or a parent marks a project:
    [project]
    main = \"score.ras\"          the main file
    output = \"build/\"           where build and parts write (optional)
    [fonts]
    paths = [\"fonts/\"]          font folders or files, relative to rastrum.toml
    ignore-system = false
  With it, commands need no input file. Compiling a file the main file includes
  engraves it in context: that movement, or that part of that movement.
";

#[derive(Default, Clone)]
struct Args {
    cmd: String,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    format: Option<String>,
    style: Map<String, Value>,
    transpose: Option<String>,
    /// `--part`: part scores to engrave.
    parts: Vec<String>,
    /// `--only`: parts to include in a smaller full score.
    only: Vec<String>,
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
}

/// Whether diagnostics are drawn in colour (`--color`).
static COLOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// A `--set` value: JSON when it parses as JSON (numbers, booleans, arrays), else a string.
fn set_value(v: &str) -> Value {
    serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()))
}

fn parse_args(argv: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut it = argv;
    let mut a = Args { ppi: 144.0, ..Default::default() };
    a.cmd = it.next().unwrap_or_else(|| "help".into());
    if a.cmd == "watch" || a.cmd == "w" {
        a.cmd = "compile".into();
        a.watch = true;
    }
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("missing value for {name}"));
        match arg.as_str() {
            "-o" | "--output" => a.output = Some(val(&arg)?.into()),
            "-f" | "--format" => a.format = Some(val(&arg)?),
            "--paper" => {
                let p = val(&arg)?;
                a.style.insert("page.size".into(), Value::String(p));
            }
            "--landscape" => {
                a.style.insert("page.orientation".into(), "landscape".into());
            }
            "--staff-space" => {
                let v = val(&arg)?;
                let v = if v.chars().last().map_or(false, |c| c.is_ascii_digit()) { format!("{v}mm") } else { v };
                a.style.insert("page.staff-space".into(), Value::String(v));
            }
            "--set" => {
                let kv = val(&arg)?;
                let (k, v) = kv.split_once('=').ok_or_else(|| format!("--set expects key=value, got `{kv}`"))?;
                a.style.insert(k.trim().to_string(), set_value(v.trim()));
            }
            "--condensed" => {
                a.style.insert("condense.enabled".into(), Value::Bool(true));
            }
            "--font" => {
                let f = val(&arg)?;
                a.style.insert("text.font".into(), Value::String(f));
            }
            "--music-font" => {
                let f = val(&arg)?;
                a.style.insert("music.font".into(), Value::String(f));
            }
            "--font-path" => a.font_paths.push(val(&arg)?.into()),
            "--ignore-system-fonts" => a.ignore_system_fonts = true,
            "--transpose" => a.transpose = Some(val(&arg)?),
            "--part" => a.parts.push(val(&arg)?),
            "--only" => a.only.push(val(&arg)?),
            "--template" => {
                let v = val(&arg)?;
                if !rastrum_core::style::TEMPLATES.contains(&v.as_str()) {
                    return Err(format!("`--template` is `score`, `parts`, `lead-sheet` or `blank`, not `{v}`"));
                }
                a.template = Some(v);
            }
            "--ppi" => a.ppi = val(&arg)?.parse().map_err(|_| "bad --ppi")?,
            "--width" => a.width = Some(val(&arg)?.parse().map_err(|_| "bad --width")?),
            "--root" => a.root = Some(val(&arg)?.into()),
            "--instruments" => a.instruments = val(&arg)?.split(',').map(|s| s.trim().to_string()).collect(),
            "--json" => a.json = true,
            "--movement" => a.movements.push(val(&arg)?),
            "--movements" => a.new_movements = val(&arg)?.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            "--layout" => a.layout = Some(val(&arg)?),
            "--watch" | "-w" => a.watch = true,
            "--port" => a.port = Some(val(&arg)?.parse().map_err(|_| "--port expects a number")?),
            "--open" => a.open = true,
            "--jump" => a.jump = Some(val(&arg)?),
            "--dry-run" => a.dry_run = true,
            "--color" | "--colour" => a.color = Some(val(&arg)?),
            "-h" | "--help" => a.cmd = "help".into(),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => {
                if a.input.is_none() && !matches!(a.cmd.as_str(), "instruments" | "inst" | "style" | "commands" | "mdbook" | "explain") {
                    a.input = Some(s.into());
                } else {
                    a.query = Some(s.into());
                }
            }
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            let _ = set_color(None);
            print_error(&format!("{e}\n\n{HELP}"));
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = set_color(args.color.as_deref()) {
        print_error(&e);
        return ExitCode::FAILURE;
    }
    let args = match in_project(args) {
        Ok(a) => a,
        Err(e) => {
            print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    let mut paths = args.font_paths.clone();
    paths.extend(fonts::env_paths());
    fonts::configure(fonts::FontConfig { paths, ignore_system: args.ignore_system_fonts });
    if args.cmd == "preview" {
        return watch::preview(&args);
    }
    if args.cmd == "lsp" {
        return lsp::run();
    }
    if args.watch && matches!(args.cmd.as_str(), "compile" | "c" | "build" | "parts") {
        return watch::watch(&args);
    }
    run(&args)
}

fn run(args: &Args) -> ExitCode {
    let args = args.clone();
    let result = match args.cmd.as_str() {
        "compile" | "c" => compile(&args),
        "parts" => parts(&args).map(|_| ()),
        "build" => build(&args),
        "check" => check(&args),
        "migrate" => migrate(&args),
        "engrave" => engrave_json(&args),
        "svg" => svg(&args),
        "style" => style_list(&args),
        "commands" => commands_list(&args),
        "explain" => explain(args.query.as_deref()),
        "instruments" | "inst" => {
            instruments(args.query.as_deref());
            Ok(())
        }
        "new" => new_score(&args),
        "mdbook" => mdbook::run(args.query.as_deref()),
        "profile" => profile::run(&args),
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("rastrum {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n\n{HELP}")),
    };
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

/// A loaded project: the main file plus every file it included.
struct Project {
    path: PathBuf,
    src: String,
    files: RefCell<HashMap<String, String>>,
}

impl Project {
    fn open(args: &Args) -> Result<Project, String> {
        let path = args.input.clone().ok_or("missing input file")?;
        watch::depend_on([path.clone()]);
        let src = overlay::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Ok(Project { path, src, files: RefCell::new(HashMap::new()) })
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
        let text = overlay::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        self.files.borrow_mut().insert(rel.to_string(), text.clone());
        Ok(text)
    }

    fn engrave(&self, opts: &Options) -> Result<rastrum_core::Output, Vec<Diagnostic>> {
        let opts = self.with_music_font(opts);
        rastrum_core::engrave_project(&self.src, &|p: &str| self.load(p), &opts)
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
            eprint!("{}", rastrum_core::diagnostic::render_all(diags, self, color()));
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
}

/// The nearest `rastrum.toml` at or above `dir`: its folder and settings.
fn find_config(dir: &Path) -> Result<Option<(PathBuf, Config)>, String> {
    let start = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    for d in start.ancestors() {
        let f = d.join("rastrum.toml");
        if f.is_file() {
            let text = std::fs::read_to_string(&f).map_err(|e| format!("cannot read {}: {e}", f.display()))?;
            let cfg: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
            return Ok(Some((d.to_path_buf(), cfg)));
        }
    }
    Ok(None)
}

/// Apply the project around the input, if any: the main file when no input is
/// given, the output folder, and for a file the main file includes, which
/// movement and part it is.
fn in_project(mut a: Args) -> Result<Args, String> {
    if !matches!(a.cmd.as_str(), "compile" | "c" | "build" | "parts" | "check" | "engrave" | "svg" | "preview" | "migrate" | "profile") {
        return Ok(a);
    }
    if a.input.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e == "typ")) {
        return Ok(a);
    }
    let here = match &a.input {
        Some(p) => p.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".")),
        None => PathBuf::from("."),
    };
    let Some((root, cfg)) = find_config(&here)? else {
        if a.input.is_none() {
            return Err("missing input file (or a rastrum.toml naming the main file in this folder or a parent)".into());
        }
        return Ok(a);
    };
    // Font paths from the command line come first, then the project's.
    a.font_paths.extend(cfg.fonts.paths.iter().map(|p| root.join(p)));
    a.ignore_system_fonts |= cfg.fonts.ignore_system;
    let Some(main) = cfg.project.main.map(|m| root.join(m)) else {
        if a.input.is_none() {
            return Err(format!("{} does not name the main file: add `main = \"score.ras\"` under [project]", root.join("rastrum.toml").display()));
        }
        return Ok(a);
    };
    let main = std::fs::canonicalize(&main).map_err(|e| format!("cannot read the main file {}: {e}", main.display()))?;
    let input = match &a.input {
        None => main.clone(),
        Some(p) => std::fs::canonicalize(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?,
    };
    if input == main {
        a.input = Some(main.clone());
        if a.output.is_none() && a.cmd != "compile" && a.cmd != "c" {
            if let Some(out) = &cfg.project.output {
                let stem = main.file_stem().and_then(|s| s.to_str()).unwrap_or("score");
                a.output = Some(match a.cmd.as_str() {
                    "parts" => root.join(out).join(format!("{stem}.parts")),
                    _ => root.join(out).join(format!("{stem}.pdf")),
                });
            }
        }
        return Ok(a);
    }
    // An included file: engrave it in the context of the whole work.
    let main_dir = main.parent().unwrap_or(Path::new("."));
    let Ok(rel) = input.strip_prefix(main_dir) else { return Ok(a) };
    let rel = rel.to_string_lossy().replace('\\', "/");
    let src = std::fs::read_to_string(&main).map_err(|e| format!("cannot read {}: {e}", main.display()))?;
    let load = |p: &str| std::fs::read_to_string(main_dir.join(p)).map_err(|e| e.to_string());
    let Some(owner) = rastrum_core::file_owner(&src, &load, &rel) else { return Ok(a) };
    eprintln!("{} is part of {}: engraving it in context", rel, main.display());
    if a.output.is_none() {
        let fmt = a.format.clone().unwrap_or_else(|| "pdf".into());
        a.output = Some(input.with_extension(fmt));
    }
    a.input = Some(main);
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

fn typeset_ras(args: &Args, project: &Project, opts: &Options, out: &Path) -> Result<(), String> {
    let doc = ras_document(project, opts)?;
    export(&doc, out, &output_format(args, out), args.ppi)
}

/// Engrave a score and typeset it, printing its diagnostics.
fn ras_document(project: &Project, opts: &Options) -> Result<typst_layout::PagedDocument, String> {
    let engraved = match project.engrave(opts) {
        Ok(o) => o,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    project.report(&engraved.diagnostics);
    srcmap::record(&engraved, &project.path, &project.dir());
    typeset_with(&engraved, project.dir(), Some(project))
}

/// Marks an error message that is already drawn (diagnostics), so it is
/// printed as it is rather than after `error: `.
pub const RENDERED: &str = "\u{1}";

/// Typeset an engraving as the standalone score document `compile` writes:
/// its paper and margins, title block, footer and the embedded fonts. The
/// documentation's examples go through this too, so they match real output.
pub fn typeset(engraved: &rastrum_core::Output, dir: PathBuf) -> Result<typst_layout::PagedDocument, String> {
    typeset_with(engraved, dir, None)
}

/// Typeset; when Typst fails inside the package and `files` has the score's
/// sources, report mistakes in its Typst markup at their place in the `.ras`
/// files (E0204) rather than in the package.
pub fn typeset_with(engraved: &rastrum_core::Output, dir: PathBuf, files: Option<&dyn rastrum_core::diagnostic::Files>) -> Result<typst_layout::PagedDocument, String> {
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
    let main = "#import \"@local/rastrum:0.1.0\": engraved-document\n\
                #let data = json(\"/__rastrum__.json\")\n\
                #let data = data + (systems: data.systems.map(s => s + (svg: read(s.svg, encoding: none))))\n\
                #engraved-document(data)\n"
        .to_string();
    let mut w = world::RWorld::new(dir, main, true);
    w.add_project_file("/__rastrum__.json", json);
    for (path, svg) in svgs {
        w.add_project_file(&path, svg);
    }
    let errs = match w.compile_raw() {
        Ok(doc) => return Ok(doc),
        Err(errs) => errs,
    };
    if let Some(files) = files {
        if errs.iter().any(|e| w.in_package(e)) {
            let diags = markup_diagnostics(engraved, files);
            if !diags.is_empty() {
                return Err(format!("{RENDERED}{}", rastrum_core::diagnostic::render_all(&diags, files, color())));
            }
        }
    }
    Err(format!("{RENDERED}{}", errs.iter().map(|e| w.format_diag(e)).collect::<Vec<_>>().join("\n")))
}

/// Check each piece of Typst markup in an engraving on its own, and report
/// its errors at the markup's place in the source files.
fn markup_diagnostics(engraved: &rastrum_core::Output, files: &dyn rastrum_core::diagnostic::Files) -> Vec<Diagnostic> {
    let mut names: Vec<String> = engraved.systems.iter().flat_map(|s| s.dynamics.keys().cloned()).collect();
    names.sort();
    names.dedup();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    let file_names: Vec<String> = std::iter::once(String::new()).chain(files_of(files)).collect();
    for t in engraved.systems.iter().flat_map(|s| &s.texts).filter(|t| t.markup && t.role != "chord") {
        if !seen.insert(t.text.clone()) {
            continue;
        }
        for (range, msg, hints) in world::RWorld::markup_errors(&t.text, &names) {
            let mut d = Diagnostic::unlocated(rastrum_core::Severity::Error, msg);
            d.code = rastrum_core::codes::E0204;
            d.label = "in this Typst markup".into();
            d.help = hints;
            d.notes.push("staff and system text in brackets is Typst markup".into());
            // Find the markup in the sources: content inside `[ … ]`.
            if let Some((file, at)) = file_names.iter().find_map(|f| find_markup(&files.text(f)?, &t.text).map(|at| (f.clone(), at))) {
                let text = files.text(&file).unwrap_or_default();
                let (start, end) = (at + range.start, at + range.end.max(range.start + 1).min(t.text.len()));
                let before = &text[..start];
                d.file = file;
                d.start = start;
                d.end = end;
                d.line = before.matches('\n').count() + 1;
                d.column = before[before.rfind('\n').map_or(0, |i| i + 1)..].chars().count() + 1;
            }
            out.push(d);
        }
    }
    out.extend(rule_diagnostics(engraved, files, &file_names));
    out
}

/// Check each of the score's set and show rules on its own, and report its
/// errors at the rule in the source files.
fn rule_diagnostics(engraved: &rastrum_core::Output, files: &dyn rastrum_core::diagnostic::Files, file_names: &[String]) -> Vec<Diagnostic> {
    use rastrum_core::ast::RuleKind;
    let defaults = rastrum_core::rules::defaults();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for r in engraved.scopes.iter().flatten().filter(|r| !defaults.contains(r)) {
        if !seen.insert((r.kind, r.selector.clone(), r.body.clone())) {
            continue;
        }
        let (prefix, code) = match r.kind {
            RuleKind::Set => ("#set text(".to_string(), format!("#set text({})\nx", r.body)),
            RuleKind::Show if r.selector.is_empty() && r.element.is_empty() => ("#show: ".to_string(), format!("#show: {}\nx", r.body)),
            RuleKind::Show if r.element.is_empty() => (format!("#show {}: ", r.selector), format!("#show {}: {}\nx", r.selector, r.body)),
            RuleKind::Show => ("#show <x>: ".to_string(), format!("#show <x>: {}\n#box[x]<x>", r.body)),
        };
        for (range, msg, hints) in world::RWorld::markup_errors(&code, &[]) {
            let mut d = Diagnostic::unlocated(rastrum_core::Severity::Error, msg);
            d.code = rastrum_core::codes::E0204;
            d.label = "in this Typst code".into();
            d.help = hints;
            d.notes.push("set and show rules on text are Typst code, which Typst evaluates on the text they select".into());
            // A show rule's transform is in the source as it is; a set rule
            // is found by its element.
            let found = file_names.iter().find_map(|f| {
                let text = files.text(f)?;
                let at = match r.kind {
                    RuleKind::Show => text.match_indices(&r.body).map(|(i, _)| i).find(|&i| text[..i].trim_end().ends_with(':'))?,
                    RuleKind::Set => text.find(&format!("#set {}(", r.element))?,
                };
                Some((f.clone(), text, at))
            });
            if let Some((file, text, at)) = found {
                let (start, end) = match r.kind {
                    RuleKind::Show => {
                        let s = at + range.start.saturating_sub(prefix.len()).min(r.body.len());
                        (s, (at + range.end.saturating_sub(prefix.len()).min(r.body.len())).max(s + 1))
                    }
                    RuleKind::Set => (at, at + text[at..].find(')').map_or(4, |i| i + 1)),
                };
                let before = &text[..start];
                d.file = file;
                d.start = start;
                d.end = end.min(text.len());
                d.line = before.matches('\n').count() + 1;
                d.column = before[before.rfind('\n').map_or(0, |i| i + 1)..].chars().count() + 1;
            }
            out.push(d);
        }
    }
    out
}

/// Where `markup` starts in `text` as the content of a `[ … ]` block.
fn find_markup(text: &str, markup: &str) -> Option<usize> {
    text.match_indices(markup).map(|(i, _)| i).find(|&i| text[..i].trim_end().ends_with('['))
}

/// The included files a renderer knows about.
fn files_of(files: &dyn rastrum_core::diagnostic::Files) -> Vec<String> {
    files.included()
}

fn compile(args: &Args) -> Result<(), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let out = args.output.clone().unwrap_or_else(|| path.with_extension(args.format.as_deref().unwrap_or("pdf")));
    let doc = document(args)?;
    export(&doc, &out, &output_format(args, &out), args.ppi)?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// Compile the input, a `.ras` score or a `.typ` document, to laid-out pages.
/// Diagnostics are printed; an error comes back as the message to print.
fn document(args: &Args) -> Result<typst_layout::PagedDocument, String> {
    let path = args.input.clone().ok_or("missing input file")?;
    if path.extension().map_or(false, |e| e == "typ") {
        let root = args.root.clone().or_else(|| path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let abs = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        let mut w = world::RWorld::new(root.clone(), String::new(), false);
        w.set_main_path(&abs)?;
        let doc = w.compile();
        watch::depend_on(w.dependencies());
        return doc;
    }
    if args.parts.len() > 1 {
        return Err("`compile` engraves one part score at a time; use `rastrum parts` for several".into());
    }
    let project = Project::open(args)?;
    ras_document(&project, &engrave_opts(args))
}

/// One part score per part (or per `--part`), into `<input>.parts/` or `-o <dir>`.
fn parts(args: &Args) -> Result<PathBuf, String> {
    let project = Project::open(args)?;
    let mut probe = engrave_opts(args);
    probe.part = None;
    let labels = match project.engrave(&probe) {
        Ok(o) => o.part_scores,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    let labels = if args.parts.is_empty() { labels } else { args.parts.clone() };
    let dir = match (args.cmd.as_str(), &args.output) {
        ("parts", Some(o)) => o.clone(),
        ("build", Some(o)) => o.with_extension("parts"),
        _ => project.path.with_extension("parts"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let fmt = args.format.clone().unwrap_or_else(|| "pdf".into());
    for label in &labels {
        let mut opts = engrave_opts(args);
        opts.part = Some(label.clone());
        let out = dir.join(format!("{label}.{fmt}"));
        typeset_ras(args, &project, &opts, &out)?;
        eprintln!("wrote {}", out.display());
    }
    Ok(dir)
}

/// The full score and every part score.
fn build(args: &Args) -> Result<(), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let fmt = args.format.clone().unwrap_or_else(|| "pdf".into());
    let out = args.output.clone().unwrap_or_else(|| path.with_extension(&fmt));
    let project = Project::open(args)?;
    let mut opts = engrave_opts(args);
    opts.part = None;
    typeset_ras(args, &project, &opts, &out)?;
    eprintln!("wrote {}", out.display());
    parts(args)?;
    Ok(())
}

fn check(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let opts = project.with_music_font(&Options { style: Value::Object(args.style.clone()), ..Default::default() });
    let mut diags = rastrum_core::check_project_with(&project.src, &|p: &str| project.load(p), &opts);
    // Typst markup in staff and system text is checked by Typst itself.
    if !diags.iter().any(|d| d.is_error()) {
        if let Ok(out) = project.engrave(&engrave_opts(args)) {
            diags.extend(markup_diagnostics(&out, &project));
        }
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&diags).map_err(|e| e.to_string())?);
        return if diags.iter().any(|d| d.is_error()) { Err(String::new()) } else { Ok(()) };
    }
    if project.report(&diags) {
        Err(String::new())
    } else {
        if diags.is_empty() {
            eprintln!("{}: ok", project.path.display());
        }
        Ok(())
    }
}

/// `rastrum migrate`: read the project the old way, when a note without an
/// accidental was natural whatever the key, and rewrite every note so that
/// it means the same now that note names follow the key signature.
fn migrate(args: &Args) -> Result<(), String> {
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
    match project.engrave(&engrave_opts(args)) {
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
    let docs = rastrum_core::Style::docs();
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
    let all = rastrum_core::commands::COMMANDS;
    if args.json {
        println!("{}", serde_json::to_string_pretty(all).map_err(|e| e.to_string())?);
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
    use rastrum_core::instruments::{ClefKind, INSTRUMENTS};
    let q = query.map(|q| q.to_ascii_lowercase());
    println!("{:<22} {:<24} {:<22} {:<16} {}", "ID", "NAME", "CLEF(S)", "TRANSPOSITION", "TRADITION");
    for i in INSTRUMENTS {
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
                ClefKind::Treble => "treble".into(),
                ClefKind::Treble8vb => "treble_8".into(),
                ClefKind::Bass => "bass".into(),
                ClefKind::Alto => "alto".into(),
                ClefKind::Percussion => format!("perc ({} line{})", i.staff_lines, if i.staff_lines == 1 { "" } else { "s" }),
                other => format!("{other:?}").to_lowercase(),
            })
            .collect();
        println!("{:<22} {:<24} {:<22} {:<16} {}", i.id, i.name, clefs.join(" + "), transposition_name(i.transposition), i.tradition);
    }
}

pub fn transposition_name(t: rastrum_core::pitch::Interval) -> String {
    if t.is_unison() {
        "—".to_string()
    } else if let Some(o) = t.octaves() {
        format!("{} 8ve{}", if o > 0 { "+" } else { "−" }, if o.abs() > 1 { format!(" ×{}", o.abs()) } else { String::new() })
    } else {
        interval_name(t)
    }
}

fn interval_name(iv: rastrum_core::pitch::Interval) -> String {
    let down = iv.steps < 0 || (iv.steps == 0 && iv.semis < 0);
    let steps = iv.steps.abs();
    let semis = iv.semis.abs();
    let simple_steps = steps % 7;
    let simple_semis = semis - 12 * (steps / 7);
    let quality = match (simple_steps, simple_semis) {
        (0, 0) | (3, 5) | (4, 7) => "P",
        (1, 1) | (2, 3) | (5, 8) | (6, 10) => "m",
        (1, 2) | (2, 4) | (5, 9) | (6, 11) => "M",
        _ => "?",
    };
    format!("{} {}{}", if down { "−" } else { "+" }, quality, steps + 1)
}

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
    write("rastrum.toml", "[project]\nmain = \"score.ras\"\noutput = \"build/\"\n".into())?;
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

fn export(doc: &typst_layout::PagedDocument, out: &Path, fmt: &str, ppi: f64) -> Result<(), String> {
    if let Some(dir) = out.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let pages = doc.pages();
    let numbered = |i: usize| -> PathBuf {
        if pages.len() == 1 {
            out.to_path_buf()
        } else {
            let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
            let ext = out.extension().and_then(|s| s.to_str()).unwrap_or(fmt);
            out.with_file_name(format!("{stem}-{}.{ext}", i + 1))
        }
    };
    match fmt {
        "pdf" => {
            let bytes = typst_pdf::pdf(doc, &typst_pdf::PdfOptions::default())
                .map_err(|e| e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>().join("\n"))?;
            std::fs::write(out, bytes).map_err(|e| e.to_string())?;
        }
        "svg" => {
            for (i, page) in pages.iter().enumerate() {
                let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
                std::fs::write(numbered(i), svg).map_err(|e| e.to_string())?;
            }
        }
        "png" => {
            for (i, page) in pages.iter().enumerate() {
                let opts = typst_render::RenderOptions { pixel_per_pt: (ppi / 72.0).into(), ..Default::default() };
                let pixmap = typst_render::render(page, &opts);
                let png = pixmap.encode_png().map_err(|e| e.to_string())?;
                std::fs::write(numbered(i), png).map_err(|e| e.to_string())?;
            }
        }
        other => return Err(format!("unsupported format `{other}` (pdf, svg, png)")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    #[test]
    fn typst_markup_errors_point_into_the_score() {
        let src = "#part(violin)[ c4 d #markup[*dolce* #foo bar] e f-#markup[ok #p] ]\n";
        let out = rastrum_core::engrave(src, &Options::default()).unwrap();
        let files = std::collections::HashMap::new();
        let shown = rastrum_core::diagnostic::MapFiles { main_name: "m.ras", main: src, files: &files };
        let diags = markup_diagnostics(&out, &shown);
        assert_eq!(diags.len(), 1, "{diags:?}");
        let d = &diags[0];
        assert_eq!((d.code, d.line, d.column, &src[d.start..d.end]), ("E0204", 1, 38, "foo"));
        assert!(typeset_with(&out, std::env::temp_dir(), Some(&shown)).unwrap_err().contains("error[E0204]: unknown variable: foo"));
    }

    use super::*;

    #[test]
    fn set_values_are_typed() {
        let a = parse_args(["compile", "x.ras", "--set", "beams.thickness=0.6", "--set", "bar-numbers.show=all", "--paper", "auto", "--condensed"].iter().map(|s| s.to_string())).unwrap();
        assert_eq!(a.style["beams.thickness"], serde_json::json!(0.6));
        assert_eq!(a.style["bar-numbers.show"], serde_json::json!("all"));
        assert_eq!(a.style["page.size"], serde_json::json!("auto"));
        assert_eq!(a.style["condense.enabled"], serde_json::json!(true));
    }
}
