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
    pub typst_package: bool,
    pub rebuild_plugin: bool,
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
        let manifest = std::fs::read_to_string(env.repo.join("crates/rastrum-cli/Cargo.toml")).unwrap_or_default();
        let slim_build = manifest.lines().any(|l| l.trim_start().starts_with("embed-typst"));
        let system = env::which("typst").and_then(|p| env::version_of(&p).map(|v| (p, v)));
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

    if o.rebuild_plugin {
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
        plan.step("rastrum", title, run("cargo", &args, repo));

        let bin = match &o.root {
            Some(r) => r.join("bin"),
            None => std::env::var_os("CARGO_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| env.home.join(".cargo"))
                .join("bin"),
        };
        if !env::on_path(&bin) {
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

    if o.typst_package {
        let version = package_version(repo).unwrap_or_else(|| "0.1.0".into());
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
