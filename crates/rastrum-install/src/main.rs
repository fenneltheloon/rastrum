//! The Rastrum installer: downloads (or compiles) and installs `rastrum`, installs the Typst
//! package and fonts, and sets up editors. Run it from a checkout with `./install.sh`
//! (or `install.ps1` on Windows), or `cargo run -p rastrum-install`.
//!
//! In a terminal it is an interactive (ratatui) interface; `--yes` runs the
//! same steps without asking, for scripts.

mod tui;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

use rastrum_install::editors::{self, EditorId};
use rastrum_install::exec::{self, Event, Outcome};
use rastrum_install::plan::{self, Options, TypstInfo, TypstSource};
use rastrum_install::{env, fonts, release};

#[derive(Parser)]
#[command(
    name = "rastrum-install",
    version,
    about = "Install Rastrum, download fonts, and set up your editors",
    long_about = "Install Rastrum from its latest release (or compile it, with --compile), download fonts for your languages and music fonts, and set up your editors.\n\nIn a terminal this opens an interactive installer. With --yes it runs without asking, using the options below."
)]
struct Cli {
    /// Run without the interactive interface, using the options given.
    #[arg(short = 'y', long)]
    yes: bool,
    /// Print the steps without carrying them out.
    #[arg(long)]
    dry_run: bool,
    /// Editors to set up: a comma-separated list of vscode, nvim, vim, emacs,
    /// zed, jetbrains, helix and notepad++, or `detected` (the default: every
    /// editor found on this computer), `all` or `none`.
    #[arg(long, value_delimiter = ',', value_name = "LIST")]
    editors: Option<Vec<String>>,
    /// Languages to download Noto fonts for: a comma-separated list of tags
    /// or names such as ja,ar,hi (see --list-fonts), or `detected` (the
    /// languages this computer is set to), `all` or `none`. Latin, Greek and
    /// Cyrillic need no extra font. [default: detected in the interactive
    /// interface, none with --yes]
    #[arg(long, value_delimiter = ',', value_name = "LIST")]
    languages: Option<Vec<String>>,
    /// Music fonts to download, besides the built-in Bravura: a
    /// comma-separated list of leland, petaluma, emmentaler, finale-maestro,
    /// finale-broadway, musejazz, leipzig, sebastian and gootville, or `all`
    /// or `none` (the default).
    #[arg(long, value_delimiter = ',', value_name = "LIST")]
    music_fonts: Option<Vec<String>>,
    /// Compile the programs from this checkout with cargo, instead of
    /// downloading the finished ones of the latest release.
    #[arg(long)]
    compile: bool,
    /// Do not install the `rastrum` command.
    #[arg(long)]
    no_build: bool,
    /// The Typst compiler `rastrum` uses: built in, or the `typst` you have
    /// installed (a much smaller binary; the live preview and watch mode
    /// are slower).
    #[arg(long, value_enum, default_value = "embedded")]
    typst: TypstSource,
    /// Install `rastrum` to DIR/bin instead of where you have it already, or
    /// ~/.cargo/bin (or, without Rust, your folder for programs).
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    /// Do not install the Typst package as @local/rastrum.
    #[arg(long)]
    no_typst_package: bool,
    /// Rebuild the engraver's WebAssembly plugin first (after changing the
    /// engraver's code). Implies --compile, since the programs have the
    /// engraver too.
    #[arg(long)]
    rebuild_plugin: bool,
    /// Also install the desktop editor.
    #[arg(long)]
    desktop_editor: bool,
    /// Also install the documentation for reading offline: the desktop
    /// editor's Help menu opens it.
    #[arg(long)]
    offline_docs: bool,
    /// List the editors found on this computer and exit.
    #[arg(long)]
    list_editors: bool,
    /// List the languages and music fonts there are fonts for and exit.
    #[arg(long)]
    list_fonts: bool,
    /// The Rastrum checkout to install from (default: the one of the script
    /// that started this installer).
    #[arg(long, value_name = "DIR")]
    repo: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match real_main(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn real_main(cli: Cli) -> Result<ExitCode, String> {
    let env = env::Env::new(cli.repo.clone())?;
    let found = editors::detect(&env);

    if cli.list_editors {
        for f in &found {
            match &f.found {
                Some(w) => println!("{:<10} {:<32} found: {w}", f.id.key(), f.id.name()),
                None => println!("{:<10} {:<32} not found", f.id.key(), f.id.name()),
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    if cli.list_fonts {
        println!("Languages (--languages):");
        for b in &fonts::BUILT_IN_TEXT {
            println!("  {:<16} {:<24} {:<30} built in", "", b.covers, b.family);
        }
        for l in fonts::LANGUAGES {
            println!("  {:<16} {:<24} {:<30} {:>8}", l.key, l.name, l.font.family, fonts::megabytes(l.font.size()));
        }
        println!("\nMusic fonts (--music-fonts):");
        for b in &fonts::BUILT_IN_MUSIC {
            println!("  {:<16} {:<24} {} (built in)", "", b.covers, b.family);
        }
        for m in fonts::MUSIC_FONTS {
            println!("  {:<16} {:<24} {} ({})", m.key, m.name, m.summary, fonts::megabytes(m.pack.size()));
        }
        return Ok(ExitCode::SUCCESS);
    }

    let interactive = !cli.yes && !cli.dry_run && std::io::stdout().is_terminal() && std::io::stdin().is_terminal();
    let typst = TypstInfo::detect(&env);
    let detected: Vec<EditorId> = found.iter().filter(|f| f.found.is_some()).map(|f| f.id).collect();
    let editors = match &cli.editors {
        None => detected.clone(),
        Some(list) => parse_editors(list, &detected)?,
    };
    let options = Options {
        build: !cli.no_build,
        compile: cli.compile || cli.rebuild_plugin,
        typst: cli.typst,
        root: cli.root.clone(),
        bin: None,
        typst_package: !cli.no_typst_package,
        rebuild_plugin: cli.rebuild_plugin,
        desktop_editor: cli.desktop_editor,
        docs: cli.offline_docs,
        languages: match &cli.languages {
            Some(list) => fonts::parse_languages(list)?,
            // Some of these fonts are large: a script asks for them by name.
            None if interactive => fonts::detect(),
            None => Vec::new(),
        },
        music_fonts: fonts::parse_music(cli.music_fonts.as_deref().unwrap_or_default())?,
        editors,
    };

    if interactive {
        return tui::run(env, options, typst, found);
    }

    if !options.compile && (options.build || options.desktop_editor) && release::system().is_none() {
        return Err("releases have no finished programs for this system: use --compile".into());
    }
    if options.build && options.typst == TypstSource::System {
        if let Some(problem) = typst.system_problem() {
            if !typst.slim_build {
                return Err(format!("--typst system: {problem}"));
            }
            eprintln!("warning: --typst system: {problem}");
        }
    }
    let plan = plan::build(&env, &options, &typst);
    if cli.dry_run {
        for (i, step) in plan.steps.iter().enumerate() {
            println!("{:>2}. {}\n    {}", i + 1, step.title, plan::describe(&env, &step.action));
        }
        print_notes(&plan);
        return Ok(ExitCode::SUCCESS);
    }
    let failures = std::cell::Cell::new(0);
    exec::run_plan(&env, &plan, &|event| match event {
        Event::Start(i) => println!("==> {}", plan.steps[i].title),
        Event::Line(l) => println!("    {l}"),
        Event::Finish(i, outcome) => match outcome {
            Outcome::Done => {}
            Outcome::Kept(why) => println!("    kept: {why}"),
            Outcome::Skipped => println!("==> {} (skipped: an earlier step failed)", plan.steps[i].title),
            Outcome::Failed(e) => {
                failures.set(failures.get() + 1);
                println!("    FAILED: {e}");
            }
        },
        Event::AllDone => {}
    });
    print_notes(&plan);
    if failures.get() > 0 {
        eprintln!("\n{} step(s) failed.", failures.get());
        return Ok(ExitCode::FAILURE);
    }
    println!("\nRastrum is installed.");
    Ok(ExitCode::SUCCESS)
}

fn parse_editors(list: &[String], detected: &[EditorId]) -> Result<Vec<EditorId>, String> {
    let mut out = Vec::new();
    for item in list {
        match item.trim() {
            "" | "none" => {}
            "detected" => out.extend_from_slice(detected),
            "all" => out.extend(editors::ALL),
            other => out.push(EditorId::from_key(other).ok_or_else(|| {
                format!("unknown editor `{other}` (choose from {})", editors::ALL.map(|e| e.key()).join(", "))
            })?),
        }
    }
    let mut seen = Vec::new();
    out.retain(|e| if seen.contains(e) { false } else { seen.push(*e); true });
    Ok(out)
}

pub fn print_notes(plan: &plan::Plan) {
    if plan.notes.is_empty() {
        return;
    }
    println!("\nNext steps:");
    for note in &plan.notes {
        println!("\n  {}", note.title);
        for line in &note.lines {
            println!("    {line}");
        }
    }
}
