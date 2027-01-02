//! The command line, declared with clap: every subcommand and its options,
//! turned into the [`Args`] the rest of the compiler works from.

use std::path::PathBuf;

use clap::{ArgMatches, Args as ClapArgs, CommandFactory, FromArgMatches, Parser, Subcommand};
use serde_json::{Map, Value};

use crate::versions::Action;
use crate::Args;

const PROJECTS: &str = "\
Projects:
  A rastrum.toml in the current folder or a parent marks a project:
    [project]
    main = \"score.ras\"          the main file
    output = \"build/\"           where build and parts write (optional)
    rastrum = \"0.2.0\"            the version that engraves it (optional)
    [fonts]
    paths = [\"fonts/\"]          font folders or files, relative to rastrum.toml
    ignore-system = false
    [layouts.score]              what build writes: the full score,
    [layouts.flutes]             a part score that two players share,
    template = \"parts\"
    parts = [\"flute1\", \"flute2\"]
    [layouts.parts]              and one for each of the others
    template = \"parts\"
    per-player = true
  Without [layouts], build writes the full score and every part score.
  With it, commands need no input file. Compiling a file the main file includes
  engraves it in context: that movement, or that part of that movement.";

#[derive(Parser, Debug)]
#[command(
    name = "rastrum",
    version,
    about = "rastrum — a modern music engraver built on Typst",
    after_help = PROJECTS,
    arg_required_else_help = true,
    propagate_version = true
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
    #[command(flatten)]
    global: Global,
}

/// Options every subcommand takes.
#[derive(ClapArgs, Debug)]
struct Global {
    /// A folder (searched recursively) or font file to load fonts from, text
    /// and music (repeatable; also RASTRUM_FONT_PATHS, separated like PATH)
    #[arg(long, global = true, value_name = "PATH", help_heading = "Fonts")]
    font_path: Vec<PathBuf>,
    /// Use only the bundled fonts and the font paths
    #[arg(long, global = true, help_heading = "Fonts")]
    ignore_system_fonts: bool,
    /// Typeset with this installed Typst (0.15 or later) rather than the one
    /// built into rastrum (also RASTRUM_TYPST; a rastrum built without
    /// Typst runs `typst` from PATH by default)
    #[arg(long, global = true, value_name = "PATH")]
    typst: Option<PathBuf>,
    /// Use this rastrum for a project whose rastrum.toml asks for another
    /// version, rather than fetch that version and run it
    #[arg(long, global = true)]
    any_version: bool,
    /// Colour diagnostics (auto: when writing to a terminal and NO_COLOR is unset)
    #[arg(long, visible_alias = "colour", global = true, value_name = "WHEN", value_parser = ["auto", "always", "never"])]
    color: Option<String>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Engrave and typeset a score (.ras) or a Typst document (.typ)
    #[command(visible_alias = "c")]
    Compile {
        #[command(flatten)]
        input: Input,
        /// Project root for .typ files (default: the input's folder)
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Compile again whenever a file of the project changes
        #[arg(short, long)]
        watch: bool,
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        score: Score,
    },
    /// Live preview in the browser, updated as you type
    Preview {
        #[command(flatten)]
        input: Input,
        /// Project root for .typ files (default: the input's folder)
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Port to serve the preview on (0: any free port)
        #[arg(long, value_name = "N", default_value_t = 3737)]
        port: u16,
        /// Open the preview in the default browser
        #[arg(long)]
        open: bool,
        /// Run a command on a click in the preview, with {file}, {line} and
        /// {column} filled in, e.g. "code -g {file}:{line}:{column}"
        #[arg(long, value_name = "COMMAND")]
        jump: Option<String>,
        #[command(flatten)]
        score: Score,
    },
    /// Compile, then compile again on every change (`compile --watch`)
    #[command(visible_alias = "w")]
    Watch {
        #[command(flatten)]
        input: Input,
        /// Project root for .typ files (default: the input's folder)
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        score: Score,
    },
    /// Start a new score, or with --movements or --layout a project folder
    New {
        /// The score file to create, or the project folder
        #[arg(value_name = "FILE.ras|FOLDER")]
        path: PathBuf,
        /// Instruments, comma-separated (default: piano)
        #[arg(long, value_name = "A,B,…", value_delimiter = ',')]
        instruments: Vec<String>,
        /// Who plays, in the shorthand of publishers: 2.2.2.2-4.2.3.1-timp-strings, SATB, 5.4.4.4
        #[arg(long, value_name = "SHORTHAND", conflicts_with = "instruments")]
        ensemble: Option<String>,
        /// Movement titles, comma-separated: create a project folder
        #[arg(long, value_name = "A,B,…")]
        movements: Option<String>,
        /// A project folder with one file per movement, or per player (and movement)
        #[arg(long, value_name = "LAYOUT", value_parser = ["by-movement", "by-player"])]
        layout: Option<String>,
    },
    /// Report errors and warnings
    Check {
        #[command(flatten)]
        input: Input,
        /// Print the diagnostics, with their fixes, as JSON
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        score: Score,
    },
    /// Write the layouts of rastrum.toml, or else the full score and every part score
    Build {
        #[command(flatten)]
        input: Input,
        /// Build again whenever a file of the project changes
        #[arg(short, long)]
        watch: bool,
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        score: Score,
    },
    /// List what build writes: the layouts of rastrum.toml, their players and files
    Layouts {
        #[command(flatten)]
        input: Input,
        /// Print them as JSON
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        score: Score,
    },
    /// Write the part scores only (-o names the folder)
    Parts {
        #[command(flatten)]
        input: Input,
        /// Write them again whenever a file of the project changes
        #[arg(short, long)]
        watch: bool,
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        score: Score,
    },
    /// Read files of other music programs as Rastrum scores
    #[command(after_help = "Reads MusicXML, plain (.musicxml, .xml) and compressed (.mxl), and MIDI (.mid, .midi).\nWhat a file has that Rastrum cannot write is listed.")]
    Import {
        /// The files to import
        #[arg(value_name = "FILE", required = true)]
        files: Vec<PathBuf>,
        /// Score to write, a folder for several, or `-` for standard output
        /// (default: beside the file, with the extension .ras)
        #[arg(short, long, value_name = "FILE.ras|FOLDER")]
        output: Option<PathBuf>,
        /// Write over a score that exists
        #[arg(long)]
        force: bool,
    },
    /// List instrument defaults
    #[command(visible_alias = "inst")]
    Instruments {
        /// Only the instruments matching this
        search: Option<String>,
    },
    /// List every music command
    Commands {
        /// Only the commands matching this
        search: Option<String>,
        /// Print them as JSON
        #[arg(long)]
        json: bool,
    },
    /// List every style setting; `layout`, `notation` or `engraving` lists one kind
    Style {
        /// Only the settings matching this
        search: Option<String>,
        /// Print them as JSON
        #[arg(long)]
        json: bool,
    },
    /// Explain a diagnostic code, e.g. E0006, or list every code
    Explain {
        /// The code to explain
        code: Option<String>,
    },
    /// Write a standalone SVG of all systems
    Svg {
        #[command(flatten)]
        input: Input,
        /// Output file (default: standard output)
        #[arg(short, long, value_name = "PATH")]
        output: Option<PathBuf>,
        #[command(flatten)]
        score: Score,
    },
    /// Move a project or a Typst document from an older version to this one
    #[command(after_help = "Changes the version in rastrum.toml, fixes what this version reads otherwise, and\ngives Typst packages that no longer work a newer version. For a Typst document\n(`rastrum migrate notes.typ`), does the same with the scores in it and with the\nversion of the Rastrum package it imports.\n\nA score without a version in rastrum.toml is converted from before note names\nfollowed the key: run that once per file. `--old-notes` does it for a document.")]
    Migrate {
        #[command(flatten)]
        input: Input,
        /// Show what would change, without writing anything
        #[arg(long)]
        dry_run: bool,
        /// Convert notes from before they followed the key signature (run this once)
        #[arg(long)]
        old_notes: bool,
        #[command(flatten)]
        score: Score,
    },
    /// Time each phase of a compilation
    Profile {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        score: Score,
    },
    /// Language server over standard input and output, with the live preview
    Lsp,
    /// Work for a desktop editor of another version, over standard input and output
    #[command(hide = true)]
    Session,
    /// Print the raw engraving as JSON
    Engrave {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        score: Score,
    },
    /// The mdbook preprocessor (see the docs)
    Mdbook {
        /// Arguments from mdbook, such as `supports html`
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
        args: Vec<String>,
    },
    /// List the versions of Rastrum fetched for projects that ask for them
    Versions {
        #[command(subcommand)]
        action: Option<VersionsAction>,
    },
    /// List the fonts to download for languages and for music
    Fonts {
        #[command(subcommand)]
        action: Option<FontsAction>,
    },
    /// Print the version
    #[command(hide = true)]
    Version,
}

#[derive(Subcommand, Debug)]
enum FontsAction {
    /// Download fonts into your font folder
    Install {
        /// Languages and music fonts, by tag or name: ja, hebrew, leland
        #[arg(value_name = "NAME", required = true)]
        names: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum VersionsAction {
    /// Download a version now, to work without a network later
    Fetch {
        /// The version, such as 0.2.0, or 0.2 for the newest that starts so
        /// (default: the one this folder's project asks for)
        #[arg(value_name = "VERSION")]
        wanted: Option<String>,
    },
    /// Delete a version that was fetched
    Remove {
        #[arg(value_name = "VERSION")]
        unwanted: String,
    },
}

/// The input file, optional in a project.
#[derive(ClapArgs, Debug)]
struct Input {
    /// The score (.ras) or, for compile, watch and preview, a Typst document
    /// (.typ); in a project, the main file by default
    #[arg(value_name = "INPUT")]
    input: Option<PathBuf>,
}

#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Output")]
struct Output {
    /// Output file (.pdf, .svg, .png, .musicxml, .mxl or .mid); default: the
    /// input with .pdf. MusicXML and MIDI hold one movement a file: a work
    /// with several gives a file for each, `score-1-allegro.musicxml`
    #[arg(short, long, value_name = "PATH")]
    output: Option<PathBuf>,
    /// Output format (default: from the output's extension)
    #[arg(short, long, value_name = "FORMAT", value_parser = clap::builder::PossibleValuesParser::new(FORMATS.map(|(f, also)| clap::builder::PossibleValue::new(f).aliases(also))))]
    format: Option<String>,
    /// Resolution for PNG output
    #[arg(long, value_name = "N", default_value_t = 144.0)]
    ppi: f64,
}

/// The formats of `-f`, with their other names.
const FORMATS: [(&str, Option<&str>); 6] = [("pdf", None), ("svg", None), ("png", None), ("musicxml", None), ("mxl", None), ("mid", Some("midi"))];

/// What to engrave, and how. The style flags are read in order, so a later
/// one wins over an earlier one for the same setting.
#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Engraving")]
struct Score {
    /// Paper: auto (default: the page fits the music), a4, letter, …, any
    /// Typst paper name, or a size like `230mm x 305mm` (`page.size`)
    #[arg(long, value_name = "SIZE")]
    paper: Vec<String>,
    /// Rotate the paper given by `--paper` or the score (`page.orientation`)
    #[arg(long)]
    landscape: bool,
    /// Distance between staff lines, in mm unless a unit is given (`page.staff-space`)
    #[arg(long, value_name = "MM")]
    staff_space: Vec<String>,
    /// Override a style setting (repeatable), e.g. --set beams.thickness=0.6;
    /// the value is read as JSON when it parses, else as text
    #[arg(long, value_name = "KEY=VALUE", value_parser = parse_set)]
    set: Vec<(String, String)>,
    /// Condense like instruments onto shared staves and hide empty staves
    /// (`condense.enabled`)
    #[arg(long)]
    condensed: bool,
    /// Text font (`text.font`, default Noto Serif)
    #[arg(long, value_name = "NAME")]
    font: Vec<String>,
    /// SMuFL music font, a name or a file (`music.font`, default Bravura)
    #[arg(long, value_name = "NAME|FILE")]
    music_font: Vec<String>,
    /// Pitch to write transposing instruments at
    #[arg(long, value_name = "MODE", value_parser = ["written", "concert"])]
    transpose: Option<String>,
    /// The part score of this part (compile), or only these parts (parts,
    /// build); repeatable
    #[arg(long, value_name = "LABEL")]
    part: Vec<String>,
    /// A full score of only these parts (repeatable)
    #[arg(long, value_name = "LABEL")]
    only: Vec<String>,
    /// Engrave this layout of the project's rastrum.toml, or with build and
    /// parts write only this one
    #[arg(long, value_name = "NAME", conflicts_with_all = ["part", "only", "template"])]
    layout: Option<String>,
    /// Engrave with this template, overriding the file's
    /// `#set layout(template: …)`
    #[arg(long, value_name = "TEMPLATE", value_parser = clap::builder::PossibleValuesParser::new(rastrum_core::style::TEMPLATES))]
    template: Option<String>,
    /// System width in staff spaces, overriding the page
    #[arg(long, value_name = "SPACES")]
    width: Option<f64>,
    /// Only this movement of a work, by handle or number (repeatable)
    #[arg(long, value_name = "HANDLE|N")]
    movement: Vec<String>,
}

/// `--set key=value`.
fn parse_set(kv: &str) -> Result<(String, String), String> {
    let (k, v) = kv.split_once('=').ok_or_else(|| format!("expected key=value, got `{kv}`"))?;
    Ok((k.trim().to_string(), v.trim().to_string()))
}

/// A `--set` value: JSON when it parses as JSON (numbers, booleans, arrays), else a string.
fn set_value(v: &str) -> Value {
    serde_json::from_str(v).unwrap_or_else(|_| Value::String(v.to_string()))
}

/// The style settings the flags of `m` give, in the order they were given.
fn style(m: &ArgMatches) -> Map<String, Value> {
    let mut items: Vec<(usize, String, Value)> = vec![];
    let mut values = |id: &str, f: &dyn Fn(&str) -> (String, Value)| {
        if let (Some(ix), Some(vs)) = (m.indices_of(id), m.get_raw(id)) {
            for (i, v) in ix.zip(vs) {
                let (k, v) = f(&v.to_string_lossy());
                items.push((i, k, v));
            }
        }
    };
    values("paper", &|v| ("page.size".into(), Value::String(v.into())));
    values("staff_space", &|v| {
        let v = if v.chars().last().is_some_and(|c| c.is_ascii_digit()) { format!("{v}mm") } else { v.to_string() };
        ("page.staff-space".into(), Value::String(v))
    });
    values("set", &|kv| {
        let (k, v) = parse_set(kv).unwrap_or_default();
        (k, set_value(&v))
    });
    values("font", &|v| ("text.font".into(), Value::String(v.into())));
    values("music_font", &|v| ("music.font".into(), Value::String(v.into())));
    let mut flag = |id: &str, key: &str, value: Value| {
        if m.get_flag(id) {
            let i = m.indices_of(id).and_then(|mut i| i.next()).unwrap_or(0);
            items.push((i, key.into(), value));
        }
    };
    flag("landscape", "page.orientation", "landscape".into());
    flag("condensed", "condense.enabled", Value::Bool(true));
    items.sort_by_key(|(i, ..)| *i);
    items.into_iter().map(|(_, k, v)| (k, v)).collect()
}

impl Score {
    fn apply(self, m: &ArgMatches, a: &mut Args) {
        a.style = style(m);
        a.transpose = self.transpose;
        a.parts = self.part;
        a.only = self.only;
        a.named_layout = self.layout;
        a.template = self.template;
        a.width = self.width;
        a.movements = self.movement;
    }
}

impl Output {
    fn apply(self, a: &mut Args) {
        a.output = self.output;
        a.format = self.format;
        a.ppi = self.ppi;
    }
}

/// Parse the command line (without the program name).
pub fn parse_args(argv: impl IntoIterator<Item = String>) -> Result<Args, clap::Error> {
    let m = Cli::command().try_get_matches_from(std::iter::once("rastrum".to_string()).chain(argv))?;
    let cli = Cli::from_arg_matches(&m)?;
    let mut a = Args {
        ppi: 144.0,
        font_paths: cli.global.font_path,
        ignore_system_fonts: cli.global.ignore_system_fonts,
        any_version: cli.global.any_version,
        color: cli.global.color,
        typst: cli.global.typst,
        ..Default::default()
    };
    let (name, sub) = m.subcommand().expect("a subcommand is required");
    a.cmd = name.to_string();
    match cli.cmd {
        Cmd::Compile { input, output, score, root, watch } => {
            a.input = input.input;
            output.apply(&mut a);
            score.apply(sub, &mut a);
            a.root = root;
            a.watch = watch;
        }
        Cmd::Watch { input, output, score, root } => {
            a.cmd = "compile".into();
            a.input = input.input;
            output.apply(&mut a);
            score.apply(sub, &mut a);
            a.root = root;
            a.watch = true;
        }
        Cmd::Preview { input, score, root, port, open, jump } => {
            a.input = input.input;
            score.apply(sub, &mut a);
            a.root = root;
            a.port = Some(port);
            a.open = open;
            a.jump = jump;
        }
        Cmd::Build { input, output, score, watch } | Cmd::Parts { input, output, score, watch } => {
            a.input = input.input;
            output.apply(&mut a);
            score.apply(sub, &mut a);
            a.watch = watch;
        }
        Cmd::Layouts { input, output, score, json } => {
            a.input = input.input;
            output.apply(&mut a);
            score.apply(sub, &mut a);
            a.json = json;
        }
        Cmd::Check { input, score, json } => {
            a.input = input.input;
            score.apply(sub, &mut a);
            a.json = json;
        }
        Cmd::Explain { code } => a.query = code,
        Cmd::Migrate { input, score, dry_run, old_notes } => {
            a.input = input.input;
            score.apply(sub, &mut a);
            a.dry_run = dry_run;
            a.old_notes = old_notes;
        }
        Cmd::Engrave { input, score } | Cmd::Profile { input, score } => {
            a.input = input.input;
            score.apply(sub, &mut a);
        }
        Cmd::Svg { input, output, score } => {
            a.input = input.input;
            a.output = output;
            score.apply(sub, &mut a);
        }
        Cmd::Style { search, json } | Cmd::Commands { search, json } => {
            a.query = search;
            a.json = json;
        }
        Cmd::Instruments { search } => a.query = search,
        Cmd::New { path, instruments, ensemble, movements, layout } => {
            a.ensemble = ensemble;
            a.input = Some(path);
            a.instruments = instruments.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            a.new_movements = movements.map(|m| m.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            a.layout = layout;
        }
        Cmd::Import { files, output, force } => {
            a.inputs = files;
            a.output = output;
            a.force = force;
        }
        Cmd::Mdbook { args } => a.query = args.first().cloned(),
        Cmd::Versions { action } => {
            a.versions = match action {
                None => Action::List,
                Some(VersionsAction::Fetch { wanted }) => Action::Fetch(wanted),
                Some(VersionsAction::Remove { unwanted }) => Action::Remove(unwanted),
            }
        }
        Cmd::Fonts { action } => a.install_fonts = action.map(|FontsAction::Install { names }| names),
        Cmd::Lsp | Cmd::Session | Cmd::Version => {}
    }
    Ok(a)
}

/// The help of `rastrum`, or of one subcommand, as plain text 80 columns
/// wide (for the documentation).
pub fn help(sub: Option<&str>) -> Result<String, String> {
    let mut cmd = Cli::command().term_width(80);
    cmd.build();
    let cmd = match sub {
        None => cmd,
        Some(s) => cmd.find_subcommand(s).cloned().ok_or_else(|| format!("no subcommand `{s}`"))?,
    };
    let mut cmd = cmd.term_width(80);
    Ok(cmd.render_help().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        parse_args(args.iter().map(|s| s.to_string())).unwrap()
    }

    /// The book shows the help text from `docs/integration/cli-help/`
    /// (Typst cannot run the command line). Refresh it with
    /// `RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli`.
    #[test]
    fn the_books_help_text_is_current() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/integration/cli-help");
        for (file, sub) in [("rastrum.txt", None), ("compile.txt", Some("compile")), ("import.txt", Some("import"))] {
            let text = format!("{}\n", help(sub).unwrap().trim_end());
            let path = dir.join(file);
            if std::env::var_os("RASTRUM_UPDATE_DOCS").is_some() {
                std::fs::write(&path, &text).unwrap();
                continue;
            }
            let shown = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(shown == text, "{} is out of date: run `RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli` to update it", path.display());
        }
    }

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn later_style_flags_win() {
        assert_eq!(parse(&["compile", "x.ras", "--paper", "letter", "--set", "page.size=a3"]).style["page.size"], "a3");
        assert_eq!(parse(&["compile", "x.ras", "--set", "page.size=a3", "--paper", "letter"]).style["page.size"], "letter");
        assert_eq!(parse(&["compile", "x.ras", "--landscape", "--set", "page.orientation=portrait"]).style["page.orientation"], "portrait");
        assert_eq!(parse(&["compile", "--set", "page.orientation=portrait", "--landscape"]).style["page.orientation"], "landscape");
        assert_eq!(parse(&["build", "--staff-space", "1.3"]).style["page.staff-space"], "1.3mm");
    }

    #[test]
    fn aliases_and_globals() {
        let a = parse(&["w", "x.ras", "-o", "x.svg"]);
        assert_eq!((a.cmd.as_str(), a.watch, a.output.as_deref()), ("compile", true, Some(std::path::Path::new("x.svg"))));
        let a = parse(&["--color", "never", "c", "--font-path", "f", "--colour", "always", "x.ras"]);
        assert_eq!((a.cmd.as_str(), a.color.as_deref(), a.font_paths.len()), ("compile", Some("always"), 1));
        assert_eq!(parse(&["inst", "violin"]).query.as_deref(), Some("violin"));
        assert_eq!(parse(&["preview"]).port, Some(3737));
        assert_eq!(parse(&["compile", "x.ras"]).ppi, 144.0);
    }

    #[test]
    fn new_takes_lists() {
        let a = parse(&["new", "q", "--instruments", "violin, viola", "--movements", "Allegro, Adagio", "--layout", "by-player"]);
        assert_eq!(a.instruments, ["violin", "viola"]);
        assert_eq!(a.new_movements, ["Allegro", "Adagio"]);
        let a = parse(&["new", "q", "--ensemble", "2.2.2.2 - 2.2.0.0 - timp - strings", "--layout", "by-player"]);
        assert_eq!(a.ensemble.as_deref(), Some("2.2.2.2 - 2.2.0.0 - timp - strings"));
        assert!(parse_args(["new".to_string(), "q".into(), "--ensemble".into(), "SATB".into(), "--instruments".into(), "flute".into()]).is_err());
    }

    #[test]
    fn mdbook_passes_its_arguments_through() {
        assert_eq!(parse(&["mdbook", "supports", "html"]).query.as_deref(), Some("supports"));
        assert!(help(Some("compile")).unwrap().contains("--staff-space"));
    }
}
