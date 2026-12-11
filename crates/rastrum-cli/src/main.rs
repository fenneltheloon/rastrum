//! `rastrum` — command-line compiler for Rastrum scores.
//!
//! `.ras` files are engraved natively and typeset with the embedded Typst
//! compiler; `.typ` documents can also be compiled, with the Rastrum package
//! available as `@local/rastrum:0.1.0` (and `@preview/rastrum:0.1.0`).

mod world;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rastrum_core::{Diagnostic, Options, Severity};

const HELP: &str = "\
rastrum — a modern music engraver built on Typst

USAGE:
  rastrum compile <input.ras|input.typ> [-o <output>] [options]
  rastrum parts   <input.ras> [-o <dir>] [options]   one file per part
  rastrum check   <input.ras>                       report errors and warnings
  rastrum engrave <input.ras> [--width <staff spaces>] raw engraving as JSON
  rastrum instruments [<search>]                    list instrument defaults
  rastrum new <file.ras> [--instruments a,b,c]      start a new score

OPTIONS:
  -o, --output <path>        output file (.pdf, .svg or .png); default: input with .pdf
  -f, --format <fmt>         pdf | svg | png (default: from output extension)
  --paper <name>             a4, a3, b4, letter, legal, tabloid (default a4)
  --landscape                rotate the paper
  --staff-space <mm>         distance between staff lines (default: by staff count,
                             1.75 for up to 4 staves down to 1.1 for large scores)
  --transpose <mode>         written (default) or concert
  --part <name>              only engrave this part (repeatable)
  --spacing <factor>         horizontal spacing multiplier (default 1.0)
  --font <name>              text font for titles and lyrics
  --ppi <n>                  resolution for PNG output (default 144)
  --root <dir>               project root for .typ files (default: input's folder)
";

#[derive(Default, Clone)]
struct Args {
    cmd: String,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    format: Option<String>,
    paper: String,
    landscape: bool,
    staff_space: f64,
    staff_space_auto: bool,
    transpose: Option<String>,
    parts: Vec<String>,
    spacing: f64,
    font: Option<String>,
    ppi: f64,
    width: Option<f64>,
    root: Option<PathBuf>,
    instruments: Vec<String>,
    query: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut a = Args { paper: "a4".into(), staff_space: 1.75, staff_space_auto: true, spacing: 1.0, ppi: 144.0, ..Default::default() };
    a.cmd = it.next().unwrap_or_else(|| "help".into());
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("missing value for {name}"));
        match arg.as_str() {
            "-o" | "--output" => a.output = Some(val(&arg)?.into()),
            "-f" | "--format" => a.format = Some(val(&arg)?),
            "--paper" => a.paper = val(&arg)?,
            "--landscape" => a.landscape = true,
            "--staff-space" => {
                a.staff_space = val(&arg)?.trim_end_matches("mm").parse().map_err(|_| "bad --staff-space")?;
                a.staff_space_auto = false;
            }
            "--transpose" => a.transpose = Some(val(&arg)?),
            "--part" => a.parts.push(val(&arg)?),
            "--spacing" => a.spacing = val(&arg)?.parse().map_err(|_| "bad --spacing")?,
            "--font" => a.font = Some(val(&arg)?),
            "--ppi" => a.ppi = val(&arg)?.parse().map_err(|_| "bad --ppi")?,
            "--width" => a.width = Some(val(&arg)?.parse().map_err(|_| "bad --width")?),
            "--root" => a.root = Some(val(&arg)?.into()),
            "--instruments" => a.instruments = val(&arg)?.split(',').map(|s| s.trim().to_string()).collect(),
            "-h" | "--help" => a.cmd = "help".into(),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => {
                if a.input.is_none() && a.cmd != "instruments" {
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
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}\n\n{HELP}");
            return ExitCode::FAILURE;
        }
    };
    let result = match args.cmd.as_str() {
        "compile" | "c" => compile(&args),
        "parts" => parts(&args),
        "check" => check(&args),
        "engrave" => engrave_json(&args),
        "instruments" | "inst" => {
            instruments(args.query.as_deref().or(args.input.as_ref().and_then(|p| p.to_str())));
            Ok(())
        }
        "new" => new_score(&args),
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

fn input(args: &Args) -> Result<(PathBuf, String), String> {
    let path = args.input.clone().ok_or("missing input file")?;
    let src = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok((path, src))
}

/// Print diagnostics with a source excerpt. Returns true if any were errors.
fn report(path: &Path, src: &str, diags: &[Diagnostic]) -> bool {
    let mut errors = false;
    for d in diags {
        let kind = match d.severity {
            Severity::Error => {
                errors = true;
                "\x1b[1;31merror\x1b[0m"
            }
            Severity::Warning => "\x1b[1;33mwarning\x1b[0m",
        };
        eprintln!("{kind}: {}", d.message);
        eprintln!("  \x1b[34m-->\x1b[0m {}:{}:{}", path.display(), d.line, d.column);
        if let Some(line) = src.lines().nth(d.line - 1) {
            let width = (d.end.saturating_sub(d.start)).clamp(1, line.len().saturating_sub(d.column - 1).max(1));
            eprintln!("   \x1b[34m|\x1b[0m {line}");
            eprintln!("   \x1b[34m|\x1b[0m {}{}", " ".repeat(d.column - 1), "^".repeat(width));
        }
    }
    errors
}

#[allow(dead_code)] // height kept for future page-fit heuristics
struct Paper {
    w: f64,
    h: f64,
}

fn paper(name: &str, landscape: bool) -> Result<Paper, String> {
    let (w, h) = match name.to_ascii_lowercase().as_str() {
        "a4" => (210.0, 297.0),
        "a3" => (297.0, 420.0),
        "a5" => (148.0, 210.0),
        "b4" => (250.0, 353.0),
        "letter" | "us-letter" => (215.9, 279.4),
        "legal" | "us-legal" => (215.9, 355.6),
        "tabloid" => (279.4, 431.8),
        "concert" | "9x12" => (228.6, 304.8),
        other => return Err(format!("unknown paper `{other}`")),
    };
    Ok(if landscape { Paper { w: h, h: w } } else { Paper { w, h } })
}

const MARGIN_X: f64 = 15.0;

fn engrave_opts(args: &Args, paper: &Paper) -> Options {
    Options {
        width: args.width.unwrap_or((paper.w - 2.0 * MARGIN_X) / args.staff_space),
        transpose: args.transpose.clone(),
        parts: if args.parts.is_empty() { None } else { Some(args.parts.clone()) },
        spacing: args.spacing,
        ..Default::default()
    }
}

fn output_format(args: &Args, out: &Path) -> String {
    args.format.clone().unwrap_or_else(|| out.extension().and_then(|e| e.to_str()).unwrap_or("pdf").to_ascii_lowercase())
}

/// Conventional rastral size for a score with `staves` staves (in mm).
pub fn auto_staff_space(staves: usize) -> f64 {
    match staves {
        0..=4 => 1.75,
        5..=8 => 1.5,
        9..=14 => 1.25,
        _ => 1.1,
    }
}

fn typeset_ras(args: &Args, path: &Path, src: &str, opts: &Options, out: &Path) -> Result<(), String> {
    let p = paper(&args.paper, args.landscape)?;
    let mut args = args.clone();
    let mut opts = opts.clone();
    if args.staff_space_auto {
        if let Ok(probe) = rastrum_core::engrave(src, &opts) {
            let n = probe.systems.first().map_or(1, |s| s.staves.len());
            args.staff_space = auto_staff_space(n);
            if args.width.is_none() {
                opts.width = (p.w - 2.0 * MARGIN_X) / args.staff_space;
            }
        }
    }
    let args = &args;
    let opts = &opts;
    let engraved = match rastrum_core::engrave(src, opts) {
        Ok(o) => o,
        Err(diags) => {
            report(path, src, &diags);
            return Err(String::new());
        }
    };
    report(path, src, &engraved.diagnostics);
    let json = serde_json::to_vec(&engraved).map_err(|e| e.to_string())?;
    let font = match &args.font {
        Some(f) => format!("(\"{}\", \"Libertinus Serif\")", f.replace('"', "")),
        None => "(\"Libertinus Serif\", \"New Computer Modern\")".into(),
    };
    let main = format!(
        "#import \"@local/rastrum:0.1.0\": engraved-document\n\
         #engraved-document(json(\"/__rastrum__.json\"), paper: \"{}\", flipped: {}, staff-space: {}mm, \
         font: {font}, margin: (x: {MARGIN_X}mm, top: 15mm, bottom: 18mm))\n",
        paper_typst_name(&args.paper),
        args.landscape,
        args.staff_space,
    );
    let _ = p;
    let root = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut w = world::RWorld::new(root, main, true);
    w.add_project_file("/__rastrum__.json", json);
    let doc = w.compile()?;
    export(&doc, out, &output_format(args, out), args.ppi)
}

fn paper_typst_name(p: &str) -> String {
    match p.to_ascii_lowercase().as_str() {
        "letter" => "us-letter".into(),
        "legal" => "us-legal".into(),
        "tabloid" => "us-tabloid".into(),
        "b4" => "iso-b4".into(),
        "concert" | "9x12" => "us-letter".into(),
        o => o.into(),
    }
}

fn compile(args: &Args) -> Result<(), String> {
    let (path, src) = input(args)?;
    let out = args.output.clone().unwrap_or_else(|| path.with_extension(args.format.as_deref().unwrap_or("pdf")));
    let is_typ = path.extension().map_or(false, |e| e == "typ");
    if is_typ {
        let root = args.root.clone().or_else(|| path.parent().map(Path::to_path_buf)).unwrap_or_default();
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let abs = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        let mut w = world::RWorld::new(root.clone(), String::new(), false);
        w.set_main_path(&abs)?;
        let doc = w.compile()?;
        export(&doc, &out, &output_format(args, &out), args.ppi)?;
    } else {
        let p = paper(&args.paper, args.landscape)?;
        let opts = engrave_opts(args, &p);
        typeset_ras(args, &path, &src, &opts, &out)?;
    }
    eprintln!("wrote {}", out.display());
    Ok(())
}

fn parts(args: &Args) -> Result<(), String> {
    let (path, src) = input(args)?;
    let (doc, diags) = rastrum_core::parser::parse(&src);
    if report(&path, &src, &diags) {
        return Err(String::new());
    }
    let dir = args.output.clone().unwrap_or_else(|| path.with_extension("parts"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let fmt = args.format.clone().unwrap_or_else(|| "pdf".into());
    let p = paper(&args.paper, args.landscape)?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("score").to_string();
    for (i, part) in doc.parts.iter().enumerate() {
        let mut opts = engrave_opts(args, &p);
        opts.parts = Some(vec![i.to_string()]);
        opts.condense_rests = Some(true);
        let label = part.name.clone().unwrap_or_else(|| part.instrument.clone());
        let slug: String = label.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let out = dir.join(format!("{stem}-{:02}-{slug}.{fmt}", i + 1));
        typeset_ras(args, &path, &src, &opts, &out)?;
        eprintln!("wrote {}", out.display());
    }
    Ok(())
}

fn check(args: &Args) -> Result<(), String> {
    let (path, src) = input(args)?;
    let diags = rastrum_core::check(&src);
    let errors = report(&path, &src, &diags);
    if errors {
        Err(String::new())
    } else {
        if diags.is_empty() {
            eprintln!("{}: ok", path.display());
        }
        Ok(())
    }
}

fn engrave_json(args: &Args) -> Result<(), String> {
    let (path, src) = input(args)?;
    let p = paper(&args.paper, args.landscape)?;
    let opts = engrave_opts(args, &p);
    match rastrum_core::engrave(&src, &opts) {
        Ok(out) => {
            println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
            Ok(())
        }
        Err(d) => {
            report(&path, &src, &d);
            Err(String::new())
        }
    }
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
        let t = i.transposition;
        let trans = if t.is_unison() {
            "—".to_string()
        } else if let Some(o) = t.octaves() {
            format!("{} 8ve{}", if o > 0 { "+" } else { "−" }, if o.abs() > 1 { format!(" ×{}", o.abs()) } else { String::new() })
        } else {
            interval_name(t)
        };
        println!("{:<22} {:<24} {:<22} {:<16} {}", i.id, i.name, clefs.join(" + "), trans, i.tradition);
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
    let mut s = format!("title \"{title}\"\ncomposer \"\"\nkey c major\ntime 4/4\ntempo \"Moderato\" 4=96\n\n");
    for id in &insts {
        let inst = rastrum_core::instruments::lookup(id).ok_or_else(|| format!("unknown instrument `{id}` (see `rastrum instruments`)"))?;
        if inst.clefs.len() > 1 {
            s.push_str(&format!("part {} {{\n", inst.id));
            for _ in inst.clefs {
                s.push_str("  staff { c4 d e f | g1 |. }\n");
            }
            s.push_str("}\n\n");
        } else if inst.percussion {
            s.push_str(&format!("part {} {{\n  {}\n}}\n\n", inst.id, if inst.staff_lines >= 5 { "hh8 hh <hh sn> hh hh hh <hh sn> hh | <cr bd>1 |." } else { "x4 x x x | x1 |." }));
        } else {
            s.push_str(&format!("part {} {{\n  c4 d e f | g1 |.\n}}\n\n", inst.id));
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
