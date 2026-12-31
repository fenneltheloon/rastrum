//! What the installer will do: a list of steps, worked out from the
//! choices before anything runs, so they can be reviewed first.

use std::path::{Path, PathBuf};

use crate::editors::{self, EditorId};
use crate::env::{self, Env};
use crate::fonts::{self, Download, Language, MusicFont};
use crate::release::{self, Program};

/// Which Typst compiler the `rastrum` binary uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum TypstSource {
    /// Built into the binary: nothing else to install.
    Embedded,
    /// The `typst` already installed: a much smaller binary, with a slower
    /// live preview and watch mode.
    System,
}

/// What the user chose.
#[derive(Clone, Debug)]
pub struct Options {
    /// Install the `rastrum` command.
    pub build: bool,
    /// Compile the programs from the checkout instead of downloading the
    /// latest release's. A bundle has them already.
    pub compile: bool,
    pub typst: TypstSource,
    /// Programs go in the `bin` folder here; `None` is cargo's own folder.
    pub root: Option<PathBuf>,
    /// The very folder to put `rastrum` in, for an install from a bundle.
    pub bin: Option<PathBuf>,
    pub typst_package: bool,
    /// Only from a checkout: elsewhere the plugin is built already.
    pub rebuild_plugin: bool,
    /// Install the desktop editor; only from a checkout.
    pub desktop_editor: bool,
    /// Keep the documentation for reading offline.
    pub docs: bool,
    /// Languages to install the Noto fonts for.
    pub languages: Vec<&'static Language>,
    pub music_fonts: Vec<&'static MusicFont>,
    pub editors: Vec<EditorId>,
}

/// What this checkout and this machine offer for Typst.
#[derive(Clone, Debug, Default)]
pub struct TypstInfo {
    /// `rastrum-cli` can be built without the embedded Typst.
    pub slim_build: bool,
    /// The `typst` on `PATH`, and its version line.
    pub system: Option<(PathBuf, String)>,
}

/// The oldest Typst the slim build works with.
pub const TYPST_MIN: (u32, u32) = (0, 15);

impl TypstInfo {
    pub fn detect(env: &Env) -> TypstInfo {
        let system = env::which("typst").and_then(|p| env::version_of(&p).map(|v| (p, v)));
        if let Some(b) = &env.bundle {
            return TypstInfo { slim_build: b.join("bin").join(exe("rastrum-slim")).is_file(), system };
        }
        let manifest = std::fs::read_to_string(env.repo.join("crates/rastrum-cli/Cargo.toml")).unwrap_or_default();
        let slim_build = manifest.lines().any(|l| l.trim_start().starts_with("embed-typst"));
        TypstInfo { slim_build, system }
    }

    /// Why the system Typst cannot be used, if it cannot.
    pub fn system_problem(&self) -> Option<String> {
        if !self.slim_build {
            return Some("this version of Rastrum always embeds Typst".into());
        }
        let Some((_, version)) = &self.system else {
            return Some("no `typst` found on PATH".into());
        };
        match parse_version(version) {
            Some(v) if v < TYPST_MIN => {
                Some(format!("{version} is too old: Rastrum needs Typst {}.{} or later", TYPST_MIN.0, TYPST_MIN.1))
            }
            _ => None,
        }
    }
}

/// `typst 0.15.1 (abcdef)` → `(0, 15)`.
fn parse_version(line: &str) -> Option<(u32, u32)> {
    let v = line.split_whitespace().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut parts = v.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// One thing to do.
#[derive(Clone, Debug)]
pub enum Action {
    /// Run a program and wait for it.
    Run { program: String, args: Vec<String>, cwd: PathBuf },
    /// Build the program `bin` in the checkout and copy it to `dst`.
    Build { bin: &'static str, args: Vec<String>, repo: PathBuf, dst: PathBuf },
    /// Download a finished program from the latest release and install it as
    /// `dst`: a file, or for the desktop editor its folder.
    Release { program: Program, dst: PathBuf },
    /// Make `dst` a link to `src` (a copy where links are not allowed).
    Link { src: PathBuf, dst: PathBuf },
    /// Copy a folder, replacing the one an earlier run copied.
    CopyTree { src: PathBuf, dst: PathBuf },
    /// Copy a file; with `keep`, leave an existing `dst` alone.
    Copy { src: PathBuf, dst: PathBuf, keep: bool },
    /// Write a file; with `keep`, leave an existing file alone.
    Write { path: PathBuf, contents: String, keep: bool },
    /// Put `body` between marker comments in a configuration file,
    /// replacing what an earlier run put there. If the file has no markers
    /// but contains `unless`, it is already set up by hand: leave it.
    Block { path: PathBuf, comment: &'static str, body: String, unless: Option<&'static str> },
    /// Download font files, checking each against its SHA-256; files already
    /// there are left alone.
    Download { files: Vec<Download> },
}

#[derive(Clone, Debug)]
pub struct Step {
    pub title: String,
    /// Steps in the same group depend on each other: once one fails, the
    /// rest of the group is skipped.
    pub group: &'static str,
    pub action: Action,
}

/// Things the installer cannot do and the user does by hand.
#[derive(Clone, Debug)]
pub struct Note {
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub notes: Vec<Note>,
}

impl Plan {
    pub fn step(&mut self, group: &'static str, title: impl Into<String>, action: Action) {
        self.steps.push(Step { title: title.into(), group, action });
    }

    pub fn note(&mut self, title: impl Into<String>, lines: &[&str]) {
        self.notes.push(Note { title: title.into(), lines: lines.iter().map(|l| l.to_string()).collect() });
    }

    pub fn note_lines(&mut self, title: impl Into<String>, lines: Vec<String>) {
        self.notes.push(Note { title: title.into(), lines });
    }
}

pub fn run(program: &str, args: &[&str], cwd: &Path) -> Action {
    Action::Run { program: program.into(), args: args.iter().map(|a| a.to_string()).collect(), cwd: cwd.to_path_buf() }
}

/// Build one of the checkout's programs with cargo, and install it as `dst`.
///
/// The command and the desktop editor have most libraries in common, but the
/// editor needs a few of them with more features. Cargo picks features for the
/// packages it is given, so on its own the command would get other copies, and
/// Typst and the engraver, which use them, would be compiled again for the
/// editor. Naming both packages each time, and only one program, compiles no
/// more than that program needs and lets the other build use all of it.
/// `cargo install` takes one package only, so it cannot do this.
fn build_program(bin: &'static str, typst: TypstSource, repo: &Path, dst: PathBuf) -> Action {
    let packages: &[&str] = match typst {
        TypstSource::Embedded => &["-p", "rastrum-cli", "-p", "rastrum-editor"],
        // The editor has Typst built in, and would bring it along.
        TypstSource::System => &["-p", "rastrum-cli", "--no-default-features"],
    };
    let args = ["build", "--release", "--locked"].iter().chain(packages).chain(&["--bin", bin]).map(|a| a.to_string()).collect();
    Action::Build { bin, args, repo: repo.to_path_buf(), dst }
}

/// The steps for a set of choices.
pub fn build(env: &Env, o: &Options, typst: &TypstInfo) -> Plan {
    let mut plan = Plan::default();
    let repo = &env.repo;

    if let Some(b) = &env.bundle {
        // The editors and the Typst package link to these copies.
        let mut parts = Vec::new();
        if !o.editors.is_empty() {
            parts.push(("editors", "Copy the editor plugins"));
        }
        if o.typst_package {
            parts.push(("typst", "Copy the Typst package"));
        }
        if o.docs {
            parts.push(("docs", "Copy the documentation for reading offline"));
        }
        for (part, title) in parts {
            plan.step("files", title, Action::CopyTree { src: b.join(part), dst: repo.join(part) });
        }
    } else if o.docs {
        plan_docs(env, o.compile, &mut plan);
    }

    if o.rebuild_plugin && env.bundle.is_none() {
        if env::which("rustup").is_some() {
            plan.step("plugin", "Add the WebAssembly target", run("rustup", &["target", "add", "wasm32-unknown-unknown"], repo));
        }
        plan.step(
            "plugin",
            "Build the engraver plugin",
            run("cargo", &["build", "-p", "rastrum-plugin", "--release", "--target", "wasm32-unknown-unknown"], repo),
        );
        plan.step(
            "plugin",
            "Copy the plugin into the Typst package",
            Action::Copy {
                src: repo.join("target/wasm32-unknown-unknown/release/rastrum_plugin.wasm"),
                dst: repo.join("typst/rastrum/rastrum.wasm"),
                keep: false,
            },
        );
    }

    if o.build {
        let title = match o.typst {
            TypstSource::Embedded => "Build and install rastrum",
            TypstSource::System => "Build and install rastrum (using your Typst)",
        };
        let bin = o.bin.clone().or_else(|| Some(o.root.as_ref()?.join("bin"))).unwrap_or_else(|| env.default_bin());
        match &env.bundle {
            None if !o.compile => {
                let program = if o.typst == TypstSource::System { Program::SlimCommand } else { Program::Command };
                plan.step("rastrum", title.replace("Build", "Download"), Action::Release { program, dst: bin.join(exe("rastrum")) });
            }
            None => plan.step("rastrum", title, build_program("rastrum", o.typst, repo, bin.join(exe("rastrum")))),
            Some(b) => {
                let from = if o.typst == TypstSource::System { "rastrum-slim" } else { "rastrum" };
                let title = title.replace("Build and install", "Install");
                plan.step("rastrum", title, Action::Copy { src: b.join("bin").join(exe(from)), dst: bin.join(exe("rastrum")), keep: false });
            }
        }

        if cfg!(windows) && !env::on_path(&bin) {
            // There is no shell profile to add a line to.
            let dir = bin.display().to_string().replace("'", "''");
            let script = format!("$p = [Environment]::GetEnvironmentVariable('Path', 'User'); [Environment]::SetEnvironmentVariable('Path', (@($p -split ';' | Where-Object {{ $_ }}) + '{dir}') -join ';', 'User')");
            plan.step("rastrum", "Put rastrum on your PATH", run("powershell", &["-NoProfile", "-Command", &script], &env.home));
            plan.note("PATH", &["Open a new terminal to use the rastrum command."]);
        } else if !env::on_path(&bin) {
            plan.note_lines(
                "Put rastrum on your PATH",
                vec![
                    format!("{} is not on your PATH. Add it, for example in your shell's profile:", env.show(&bin)),
                    format!("  export PATH=\"{}:$PATH\"", bin.display()),
                ],
            );
        }
        note_other_commands(env, &bin.join(exe("rastrum")), &env.commands(), &mut plan);
        if o.typst == TypstSource::System && typst.system.is_none() {
            plan.note(
                "Point rastrum at Typst",
                &["This rastrum runs an external Typst. Put `typst` on your PATH, or set", "RASTRUM_TYPST to its full path."],
            );
        }
    }

    if o.desktop_editor && env.bundle.is_none() {
        plan_desktop(env, o, &mut plan);
    }

    if o.typst_package {
        let version = package_version(env.source()).unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
        let dst = env.typst_data_dir().join("typst/packages/local/rastrum").join(&version);
        plan.step(
            "typst-package",
            format!("Install the Typst package as @local/rastrum:{version}"),
            Action::Link { src: repo.join("typst/rastrum"), dst },
        );
    }

    fonts::plan(&o.languages, &o.music_fonts, env, &mut plan);

    for id in &o.editors {
        editors::plan(*id, env, &mut plan);
    }
    plan
}

/// Name the other `rastrum` programs: a terminal or an editor may run one of
/// them, perhaps an old one, instead of the one installed as `dst`.
fn note_other_commands(env: &Env, dst: &Path, commands: &[PathBuf], plan: &mut Plan) {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let others: Vec<&PathBuf> = commands.iter().filter(|p| real(p) != real(dst)).collect();
    if others.is_empty() {
        return;
    }
    let mut lines = vec![
        format!("Your terminal or editors may run one of these instead of {}:", env.show(dst)),
    ];
    for p in others {
        let version = env::version_of(p).unwrap_or_else(|| "unknown version".into());
        lines.push(format!("  {} ({version})", env.show(p)));
    }
    lines.push("Delete those you do not need, then reload or restart your editors.".into());
    plan.note_lines("Other copies of rastrum", lines);
}

/// The name of a program's file on this system.
pub fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Install the desktop editor, from the latest release or compiled, and put it
/// in the menu of a Linux desktop. (On macOS and Windows, the release's is an
/// application.)
fn plan_desktop(env: &Env, o: &Options, plan: &mut Plan) {
    let program = o.root.as_ref().map_or_else(|| env.default_bin(), |r| r.join("bin")).join(exe("rastrum-editor"));
    if o.compile {
        plan.step("desktop", "Build and install the desktop editor", build_program("rastrum-editor", TypstSource::Embedded, &env.repo, program.clone()));
    } else {
        let dir = release::editor_dir(env);
        plan.step("desktop", "Download and install the desktop editor", Action::Release { program: Program::DesktopEditor, dst: dir.clone() });
        if cfg!(windows) {
            plan.note("Desktop editor", &["Start Rastrum from the Start menu."]);
            return;
        } else if cfg!(target_os = "macos") {
            plan.note_lines("Desktop editor", vec![format!("Open {}.", env.show(&dir))]);
            return;
        }
        plan.step("desktop", "Add the rastrum-editor command", Action::Link { src: dir.join("AppRun"), dst: program.clone() });
    }
    if cfg!(target_os = "linux") {
        let packaging = env.repo.join("crates/rastrum-editor/packaging");
        let icons = env.xdg_data().join("icons/hicolor/256x256/apps");
        plan.step("desktop", "Install its icon", Action::Copy { src: packaging.join("icon-256.png"), dst: icons.join("rastrum-editor.png"), keep: false });
        let entry = std::fs::read_to_string(packaging.join("rastrum-editor.desktop")).unwrap_or_default();
        let entry = entry.replace("Exec=rastrum-editor", &format!("Exec=\"{}\"", program.display()));
        plan.step("desktop", "Add it to the applications menu", Action::Write { path: env.xdg_data().join("applications/rastrum-editor.desktop"), contents: entry, keep: false });
    } else {
        plan.note_lines("Desktop editor", vec![format!("Start it with {}.", env.show(&program))]);
    }
}

/// The book as web pages: the last release's, or built here when compiling
/// and shiroa is installed.
fn plan_docs(env: &Env, compile: bool, plan: &mut Plan) {
    let dst = env.share_dir().join("docs");
    if compile && env::which("shiroa").is_some() {
        plan.step("docs", "Build the documentation", run("shiroa", &["build", "--root", ".", "--mode", "static-html", "--font-path", "assets/fonts", "docs"], &env.repo));
        plan.step("docs", "Install the documentation", Action::CopyTree { src: env.repo.join("docs/book"), dst: dst.clone() });
    } else {
        let archive = env.repo.join("target/rastrum-docs.tar.gz");
        let unpacked = env.repo.join("target/rastrum-docs");
        let (a, u) = (archive.to_string_lossy().to_string(), unpacked.to_string_lossy().to_string());
        plan.step("docs", "Download the documentation", run("curl", &["--fail", "--location", "--silent", "--show-error", "--create-dirs", "--output", &a, DOCS], &env.repo));
        plan.step("docs", "Make room for it", Action::Write { path: unpacked.join("README"), contents: "The Rastrum documentation, unpacked by the installer.\n".into(), keep: false });
        plan.step("docs", "Unpack it", run("tar", &["-xzf", &a, "-C", &u], &env.repo));
        plan.step("docs", "Install the documentation", Action::CopyTree { src: unpacked.join("docs"), dst: dst.clone() });
    }
    plan.note_lines("Documentation", vec!["The desktop editor opens it with Help → Documentation. In a browser, open".into(), format!("{}.", env.show(&dst.join("index.html")))]);
}

/// The book, attached to each release.
const DOCS: &str = "https://github.com/fenneltheloon/rastrum/releases/latest/download/rastrum-docs.tar.gz";

fn package_version(repo: &Path) -> Option<String> {
    let text = std::fs::read_to_string(repo.join("typst/rastrum/typst.toml")).ok()?;
    let line = text.lines().find(|l| l.trim_start().starts_with("version"))?;
    Some(line.split('"').nth(1)?.to_string())
}

/// One line saying what an action does, for the review screen.
pub fn describe(env: &Env, a: &Action) -> String {
    match a {
        Action::Run { program, args, .. } => format!("run   {program} {}", args.join(" ")),
        Action::Build { args, dst, .. } => format!("run   cargo {} → {}", args.join(" "), env.show(dst)),
        Action::Release { program, dst } => format!("download {} → {}", program.file(release::system().unwrap_or("this system")), env.show(dst)),
        Action::Link { src, dst } => format!("link  {} → {}", env.show(dst), env.show(src)),
        Action::CopyTree { src, dst } => format!("copy  {} → {}", env.show(src), env.show(dst)),
        Action::Copy { src, dst, keep } => {
            format!("copy  {} → {}{}", env.show(src), env.show(dst), if *keep { " (unless it exists)" } else { "" })
        }
        Action::Write { path, keep, .. } => {
            format!("write {}{}", env.show(path), if *keep { " (unless it exists)" } else { "" })
        }
        Action::Download { files } => {
            let mut dirs: Vec<String> = Vec::new();
            for dir in files.iter().filter_map(|d| d.dst.parent()).map(|p| env.show(p)) {
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
            let count = if files.len() == 1 { "1 file".into() } else { format!("{} files", files.len()) };
            format!("download {count} → {}", dirs.join(", "))
        }
        Action::Block { path, .. } => format!("edit  {} (a marked Rastrum section)", env.show(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(env: &Env, typst: TypstSource, compile: bool) -> Options {
        Options { build: true, compile, typst, root: Some(env.home.join("root")), bin: None, typst_package: false, rebuild_plugin: false, desktop_editor: true, docs: true, languages: vec![], music_fonts: vec![], editors: vec![] }
    }

    #[test]
    fn compiles_only_when_asked() {
        let env = Env::new(None).unwrap();
        for (typst, command) in [(TypstSource::Embedded, Program::Command), (TypstSource::System, Program::SlimCommand)] {
            let plan = build(&env, &options(&env, typst, false), &TypstInfo::default());
            let programs: Vec<_> = plan.steps.iter().filter_map(|s| match &s.action {
                Action::Release { program, .. } => Some(*program),
                Action::Build { .. } => panic!("{} compiles", s.title),
                Action::Run { program, .. } => { assert!(!["cargo", "rustup", "shiroa"].contains(&program.as_str()), "{} runs {program}", s.title); None }
                _ => None,
            }).collect();
            assert_eq!(programs, [command, Program::DesktopEditor]);
        }
    }

    /// Cargo picks the features of shared libraries for the packages it is
    /// given: with other ones, the second build would compile them again.
    #[test]
    fn the_editor_reuses_what_the_command_compiled() {
        let env = Env::new(None).unwrap();
        let builds = |typst| -> Vec<(&str, String)> {
            let plan = build(&env, &options(&env, typst, true), &TypstInfo::default());
            plan.steps.iter().filter_map(|s| match &s.action {
                Action::Build { bin, args, .. } => Some((*bin, args.join(" "))),
                _ => None,
            }).collect()
        };
        let shared = "build --release --locked -p rastrum-cli -p rastrum-editor --bin";
        let editor = ("rastrum-editor", format!("{shared} rastrum-editor"));
        assert_eq!(builds(TypstSource::Embedded), [("rastrum", format!("{shared} rastrum")), editor.clone()]);
        // Without Typst in it, `rastrum` must not be built with the editor.
        assert_eq!(builds(TypstSource::System), [("rastrum", "build --release --locked -p rastrum-cli --no-default-features --bin rastrum".into()), editor]);
    }

    #[test]
    fn names_the_other_copies() {
        let env = Env::new(None).unwrap();
        let (new, old) = (env.home.join("no-such/new/rastrum"), env.home.join("no-such/old/rastrum"));
        let mut plan = Plan::default();
        note_other_commands(&env, &new, std::slice::from_ref(&new), &mut plan);
        assert!(plan.notes.is_empty());
        note_other_commands(&env, &new, &[old.clone(), new.clone()], &mut plan);
        assert_eq!(plan.notes[0].lines[1], format!("  {} (unknown version)", env.show(&old)));
        assert_eq!(plan.notes[0].lines.len(), 3);
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("typst 0.15.1 (8ace67d9)"), Some((0, 15)));
        assert_eq!(parse_version("typst 0.13.0"), Some((0, 13)));
        assert_eq!(parse_version("typst"), None);
    }
}
