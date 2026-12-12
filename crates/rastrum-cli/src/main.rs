//! `rastrum` — command-line compiler for Rastrum scores.
//!
//! `.ras` files are engraved natively and typeset with the embedded Typst
//! compiler; `.typ` documents can also be compiled, with the Rastrum package
//! available as `@local/rastrum:0.1.0` (and `@preview/rastrum:0.1.0`).

mod mdbook;
mod world;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rastrum_core::{Diagnostic, Options, Severity};
use serde_json::{Map, Value};

const HELP: &str = "\
rastrum — a modern music engraver built on Typst

USAGE:
  rastrum compile <input.ras|input.typ> [-o <output>] [options]
  rastrum build   <input.ras> [-o <score.pdf>] [options]   full score and every part score
  rastrum parts   <input.ras> [-o <dir>] [options]   one part score per part
  rastrum check   <input.ras>                       report errors and warnings
  rastrum engrave <input.ras> [options]             raw engraving as JSON
  rastrum svg     <input.ras> [-o out.svg]          standalone SVG of all systems
  rastrum style   [<search>] [--json]               list every style setting
  rastrum commands [<search>] [--json]              list every music command
  rastrum instruments [<search>]                    list instrument defaults
  rastrum new <file.ras> [--instruments a,b,c]      start a new score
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
  --font <name>              text font (style `text.font`, default Noto Serif)
  --width <staff spaces>     system width, overriding the page
  --ppi <n>                  resolution for PNG output (default 144)
  --root <dir>               project root for .typ files (default: input's folder)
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
    ppi: f64,
    width: Option<f64>,
    root: Option<PathBuf>,
    instruments: Vec<String>,
    query: Option<String>,
    json: bool,
}

/// A `--set` value: JSON when it parses as JSON (numbers, booleans, arrays), else a string.
fn set_value(v: &str) -> Value {
    serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()))
}

fn parse_args(argv: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut it = argv;
    let mut a = Args { ppi: 144.0, ..Default::default() };
    a.cmd = it.next().unwrap_or_else(|| "help".into());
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
            "--transpose" => a.transpose = Some(val(&arg)?),
            "--part" => a.parts.push(val(&arg)?),
            "--only" => a.only.push(val(&arg)?),
            "--ppi" => a.ppi = val(&arg)?.parse().map_err(|_| "bad --ppi")?,
            "--width" => a.width = Some(val(&arg)?.parse().map_err(|_| "bad --width")?),
            "--root" => a.root = Some(val(&arg)?.into()),
            "--instruments" => a.instruments = val(&arg)?.split(',').map(|s| s.trim().to_string()).collect(),
            "--json" => a.json = true,
            "-h" | "--help" => a.cmd = "help".into(),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => {
                if a.input.is_none() && !matches!(a.cmd.as_str(), "instruments" | "inst" | "style" | "commands" | "mdbook") {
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
            eprintln!("error: {e}\n\n{HELP}");
            return ExitCode::FAILURE;
        }
    };
    let result = match args.cmd.as_str() {
        "compile" | "c" => compile(&args),
        "parts" => parts(&args).map(|_| ()),
        "build" => build(&args),
        "check" => check(&args),
        "engrave" => engrave_json(&args),
        "svg" => svg(&args),
        "style" => style_list(&args),
        "commands" => commands_list(&args),
        "instruments" | "inst" => {
            instruments(args.query.as_deref());
            Ok(())
        }
        "new" => new_score(&args),
        "mdbook" => mdbook::run(args.query.as_deref()),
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
            if !e.is_empty() {
                eprintln!("error: {e}");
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
        let src = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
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
        let text = std::fs::read_to_string(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        self.files.borrow_mut().insert(rel.to_string(), text.clone());
        Ok(text)
    }

    fn engrave(&self, opts: &Options) -> Result<rastrum_core::Output, Vec<Diagnostic>> {
        rastrum_core::engrave_project(&self.src, &|p: &str| self.load(p), opts)
    }

    /// Print diagnostics with a source excerpt. Returns true if any were errors.
    fn report(&self, diags: &[Diagnostic]) -> bool {
        let mut errors = false;
        for d in diags {
            let kind = match d.severity {
                Severity::Error => {
                    errors = true;
                    "\x1b[1;31merror\x1b[0m"
                }
                Severity::Warning => "\x1b[1;33mwarning\x1b[0m",
            };
            let (shown, text) = if d.file.is_empty() {
                (self.path.display().to_string(), Some(self.src.clone()))
            } else {
                (self.dir().join(&d.file).display().to_string(), self.files.borrow().get(&d.file).cloned())
            };
            eprintln!("{kind}: {}", d.message);
            eprintln!("  \x1b[34m-->\x1b[0m {shown}:{}:{}", d.line, d.column);
            if let Some(line) = text.as_deref().and_then(|t| t.lines().nth(d.line.saturating_sub(1))) {
                let col = d.column.max(1);
                let width = (d.end.saturating_sub(d.start)).clamp(1, line.len().saturating_sub(col - 1).max(1));
                eprintln!("   \x1b[34m|\x1b[0m {line}");
                eprintln!("   \x1b[34m|\x1b[0m {}{}", " ".repeat(col - 1), "^".repeat(width));
            }
        }
        errors
    }
}

fn engrave_opts(args: &Args) -> Options {
    Options {
        width: args.width,
        transpose: args.transpose.clone(),
        parts: if args.only.is_empty() { None } else { Some(args.only.clone()) },
        part: args.parts.first().cloned(),
        style: Value::Object(args.style.clone()),
        ..Default::default()
    }
}

fn output_format(args: &Args, out: &Path) -> String {
    args.format.clone().unwrap_or_else(|| out.extension().and_then(|e| e.to_str()).unwrap_or("pdf").to_ascii_lowercase())
}

fn typeset_ras(args: &Args, project: &Project, opts: &Options, out: &Path) -> Result<(), String> {
    let engraved = match project.engrave(opts) {
        Ok(o) => o,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    project.report(&engraved.diagnostics);
    let json = serde_json::to_vec(&engraved).map_err(|e| e.to_string())?;
    let main = "#import \"@local/rastrum:0.1.0\": engraved-document\n#engraved-document(json(\"/__rastrum__.json\"))\n".to_string();
    let mut w = world::RWorld::new(project.dir(), main, true);
    w.add_project_file("/__rastrum__.json", json);
    let doc = w.compile()?;
    export(&doc, out, &output_format(args, out), args.ppi)
}

fn compile(args: &Args) -> Result<(), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let out = args.output.clone().unwrap_or_else(|| path.with_extension(args.format.as_deref().unwrap_or("pdf")));
    let is_typ = path.extension().map_or(false, |e| e == "typ");
    if is_typ {
        let root = args.root.clone().or_else(|| path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let abs = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        let mut w = world::RWorld::new(root.clone(), String::new(), false);
        w.set_main_path(&abs)?;
        let doc = w.compile()?;
        export(&doc, &out, &output_format(args, &out), args.ppi)?;
    } else {
        if args.parts.len() > 1 {
            return Err("`compile` engraves one part score at a time; use `rastrum parts` for several".into());
        }
        let project = Project::open(args)?;
        typeset_ras(args, &project, &engrave_opts(args), &out)?;
    }
    eprintln!("wrote {}", out.display());
    Ok(())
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
    let diags = rastrum_core::check_project(&project.src, &|p: &str| project.load(p));
    if project.report(&diags) {
        Err(String::new())
    } else {
        if diags.is_empty() {
            eprintln!("{}: ok", project.path.display());
        }
        Ok(())
    }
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

fn style_list(args: &Args) -> Result<(), String> {
    let docs = rastrum_core::Style::docs();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&docs).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let q = args.query.as_deref().map(str::to_ascii_lowercase);
    for g in docs {
        let settings: Vec<_> = g
            .settings
            .iter()
            .filter(|s| q.as_ref().map_or(true, |q| s.key.contains(q.as_str()) || s.doc.to_ascii_lowercase().contains(q.as_str())))
            .collect();
        if settings.is_empty() {
            continue;
        }
        println!("\x1b[1m{}\x1b[0m ({})", g.title, g.key);
        for s in settings {
            println!("  {:<36} {:<8} = {}", s.key, s.ty, s.default);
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
        println!("{}    [{}; {}]", c.signature(), c.category, c.scope.describe());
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

fn new_score(args: &Args) -> Result<(), String> {
    let path = args.input.clone().ok_or("usage: rastrum new <file.ras> [--instruments violin,cello]")?;
    if path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    let insts = if args.instruments.is_empty() { vec!["piano".to_string()] } else { args.instruments.clone() };
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").replace(['-', '_'], " ");
    let mut s = format!("title \"{title}\"\ncomposer \"\"\n#key(c, major)\n#time(4/4)\n#tempo[Moderato]\n\n");
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for id in &insts {
        let inst = rastrum_core::instruments::lookup(id).ok_or_else(|| format!("unknown instrument `{id}` (see `rastrum instruments`)"))?;
        // Labels are unique: number instruments that appear more than once.
        let total = insts.iter().filter(|i| rastrum_core::instruments::lookup(i).map(|x| x.id) == Some(inst.id)).count();
        let n = seen.entry(inst.id).or_default();
        *n += 1;
        let label = if total > 1 { format!("{}{}", inst.id, n) } else { inst.id.to_string() };
        if inst.clefs.len() > 1 {
            s.push_str(&format!("part <{label}> {{\n"));
            for _ in inst.clefs {
                s.push_str("  staff { c4 d e f | g1 |. }\n");
            }
            s.push_str("}\n\n");
        } else if inst.percussion {
            s.push_str(&format!("part <{label}> {{\n  {}\n}}\n\n", if inst.staff_lines >= 5 { "hh8 hh <hh sn> hh hh hh <hh sn> hh | <cr bd>1 |." } else { "x4 x x x | x1 |." }));
        } else {
            s.push_str(&format!("part <{label}> {{\n  c4 d e f | g1 |.\n}}\n\n"));
        }
    }
    std::fs::write(&path, s).map_err(|e| e.to_string())?;
    eprintln!("created {} — compile with `rastrum compile {}`", path.display(), path.display());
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
