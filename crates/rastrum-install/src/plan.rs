//! What the installer will do: a list of steps, worked out from the
//! choices before anything runs, so they can be reviewed first.

use std::path::{Path, PathBuf};

use crate::editors::{self, EditorId};
use crate::env::{self, Env};
use crate::fonts::{self, Download, Language, MusicFont};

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
    pub build: bool,
    pub typst: TypstSource,
    /// `cargo install --root`; `None` installs to `~/.cargo/bin`.
    pub root: Option<PathBuf>,
    /// The very folder to put `rastrum` in, for an install from a bundle.
    pub bin: Option<PathBuf>,
    pub typst_package: bool,
    /// Only from a checkout: elsewhere the plugin is built already.
    pub rebuild_plugin: bool,
    /// Build the desktop editor; only from a checkout.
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
        plan_docs(env, &mut plan);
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
        let mut args = vec!["install", "--path", "crates/rastrum-cli", "--locked", "--force"];
        let root;
        if let Some(r) = &o.root {
            root = r.to_string_lossy().to_string();
            args.extend(["--root", &root]);
        }
        let title = match o.typst {
            TypstSource::Embedded => "Build and install rastrum",
            TypstSource::System => {
                args.push("--no-default-features");
                "Build and install rastrum (using your Typst)"
            }
        };
        let bin = o.bin.clone().or_else(|| Some(o.root.as_ref()?.join("bin"))).unwrap_or_else(|| env.default_bin());
        match &env.bundle {
            None => plan.step("rastrum", title, run("cargo", &args, repo)),
            Some(b) => {
                let from = if o.typst == TypstSource::System { "rastrum-slim" } else { "rastrum" };
                let title = title.replace("Build and install", "Install");
                plan.step("rastrum", title, Action::Copy { src: b.join("bin").join(exe(from)), dst: bin.join(exe("rastrum")), keep: false });
            }
        }

        if cfg!(windows) && env.bundle.is_some() && !env::on_path(&bin) {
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
        let version = package_version(env.source()).unwrap_or_else(|| "0.1.0".into());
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

/// The name of a program's file on this system.
pub fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Build the desktop editor from the checkout, and put it in the menu of a
/// Linux desktop. (The downloads for macOS and Windows are applications.)
fn plan_desktop(env: &Env, o: &Options, plan: &mut Plan) {
    let mut args = vec!["install", "--path", "crates/rastrum-editor", "--locked", "--force"];
    let root = o.root.as_ref().map(|r| r.to_string_lossy().to_string());
    if let Some(r) = &root {
        args.extend(["--root", r]);
    }
    plan.step("desktop", "Build and install the desktop editor", run("cargo", &args, &env.repo));
    let program = o.root.as_ref().map_or_else(|| env.default_bin(), |r| r.join("bin")).join(exe("rastrum-editor"));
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

/// The book as web pages: built here if shiroa is, else the last release's.
fn plan_docs(env: &Env, plan: &mut Plan) {
    let dst = env.share_dir().join("docs");
    if env::which("shiroa").is_some() {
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

    #[test]
    fn versions() {
        assert_eq!(parse_version("typst 0.15.1 (8ace67d9)"), Some((0, 15)));
        assert_eq!(parse_version("typst 0.13.0"), Some((0, 13)));
        assert_eq!(parse_version("typst"), None);
    }
}
