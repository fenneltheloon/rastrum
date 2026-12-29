//! Carrying out the steps of a plan.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use crate::env::{self, Env};
use crate::fonts::{Download, Kind};
use crate::plan::{Action, Plan};
use crate::release;

/// How a step ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Nothing to do, with the reason: an existing file was kept.
    Kept(String),
    /// Not run because an earlier step of its group failed.
    Skipped,
    Failed(String),
}

/// What a running plan reports.
pub enum Event {
    Start(usize),
    Line(String),
    Finish(usize, Outcome),
    AllDone,
}

/// Run every step, reporting through `send`. A failed step skips the rest of
/// its group and the other groups go on.
pub fn run_plan(env: &Env, plan: &Plan, send: &dyn Fn(Event)) {
    let mut failed: Vec<&str> = Vec::new();
    for (i, step) in plan.steps.iter().enumerate() {
        if failed.contains(&step.group) {
            send(Event::Finish(i, Outcome::Skipped));
            continue;
        }
        send(Event::Start(i));
        let outcome = match run_action(env, &step.action, &|l| send(Event::Line(l))) {
            Ok(o) => o,
            Err(e) => Outcome::Failed(e),
        };
        if matches!(outcome, Outcome::Failed(_)) {
            failed.push(step.group);
        }
        send(Event::Finish(i, outcome));
    }
    send(Event::AllDone);
}

fn run_action(env: &Env, action: &Action, log: &dyn Fn(String)) -> Result<Outcome, String> {
    match action {
        Action::Run { program, args, cwd } => {
            run_program(program, args, cwd, &mut |_| false, log)?;
            Ok(Outcome::Done)
        }
        Action::Build { bin, args, repo, dst } => {
            // Cargo says where it put the program: the user's settings can
            // move the target folder, or build for a named target in it.
            let mut args = args.clone();
            args.push("--message-format=json-render-diagnostics".into());
            let mut built = None;
            run_program("cargo", &args, repo, &mut |line| {
                let message = line.starts_with('{').then(|| serde_json::from_str::<serde_json::Value>(line).ok()).flatten();
                let Some(message) = message.filter(|m| m["reason"].is_string()) else { return false };
                if message["target"]["name"] == *bin {
                    if let Some(program) = message["executable"].as_str() {
                        built = Some(PathBuf::from(program));
                    }
                }
                true
            }, log)?;
            let src = built.ok_or_else(|| format!("cargo did not say where it built {bin}"))?;
            replace_file(&src, dst)?;
            log(format!("installed {}", dst.display()));
            Ok(Outcome::Done)
        }
        Action::Release { program, dst } => {
            release::install(env, &release::releases(), *program, dst, log)?;
            Ok(Outcome::Done)
        }
        Action::CopyTree { src, dst } => {
            if !src.is_dir() {
                return Err(format!("{} is missing", src.display()));
            }
            if dst.exists() {
                std::fs::remove_dir_all(dst).map_err(|e| format!("cannot replace {}: {e}", dst.display()))?;
            }
            copy_tree(src, dst).map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dst.display()))?;
            log(format!("copied {}", dst.display()));
            Ok(Outcome::Done)
        }
        Action::Link { src, dst } => {
            if !src.exists() {
                return Err(format!("{} is missing", src.display()));
            }
            make_parent(dst)?;
            if let Ok(meta) = dst.symlink_metadata() {
                if meta.file_type().is_symlink() {
                    if std::fs::read_link(dst).ok().as_deref() == Some(src.as_path()) {
                        return Ok(Outcome::Kept("already linked".into()));
                    }
                    remove_link(dst)?;
                } else {
                    let backup = backup_path(dst);
                    std::fs::rename(dst, &backup).map_err(|e| format!("cannot move {} aside: {e}", dst.display()))?;
                    log(format!("moved the old {} to {}", dst.display(), backup.display()));
                }
            }
            link(src, dst, log)?;
            log(format!("{} → {}", dst.display(), src.display()));
            Ok(Outcome::Done)
        }
        Action::Copy { src, dst, keep } => {
            if *keep && dst.exists() {
                return Ok(Outcome::Kept(format!("{} already exists", env.show(dst))));
            }
            replace_file(src, dst)?;
            log(format!("copied {}", dst.display()));
            Ok(Outcome::Done)
        }
        Action::Write { path, contents, keep } => {
            if *keep && path.exists() {
                return Ok(Outcome::Kept(format!("{} already exists", env.show(path))));
            }
            make_parent(path)?;
            std::fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            log(format!("wrote {}", path.display()));
            Ok(Outcome::Done)
        }
        Action::Download { files } => {
            let mut fetched = false;
            for d in files {
                if d.file.is_at(&d.dst) {
                    log(format!("already there: {}", d.dst.display()));
                } else {
                    make_parent(&d.dst)?;
                    download(d, log)?;
                    fetched = true;
                }
                if cfg!(windows) && d.file.kind == Kind::Font {
                    register_font(&d.dst)?;
                }
            }
            Ok(if fetched { Outcome::Done } else { Outcome::Kept("already installed".into()) })
        }
        Action::Block { path, comment, body, unless } => {
            let old = match std::fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
            };
            let new = match set_block(&old, comment, body, *unless) {
                None => return Ok(Outcome::Kept(format!("{} already sets up Rastrum", env.show(path)))),
                Some(new) if new == old => return Ok(Outcome::Kept("already up to date".into())),
                Some(new) => new,
            };
            make_parent(path)?;
            if !old.is_empty() {
                let backup = backup_path(path);
                std::fs::write(&backup, &old).map_err(|e| format!("cannot back up {}: {e}", path.display()))?;
                log(format!("backed up {} to {}", path.display(), backup.display()));
            }
            std::fs::write(path, new).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            log(format!("updated {}", path.display()));
            Ok(Outcome::Done)
        }
    }
}

/// Run a program and wait for it. Its output goes to `log`, except for the
/// lines that `take` keeps for itself.
fn run_program(program: &str, args: &[String], cwd: &Path, take: &mut dyn FnMut(&str) -> bool, log: &dyn Fn(String)) -> Result<(), String> {
    let exe = env::which(program).ok_or_else(|| format!("`{program}` is not installed (not found on PATH)"))?;
    log(format!("$ {program} {}", args.join(" ")));
    let mut child = Command::new(&exe)
        .args(args)
        .current_dir(cwd)
        // `npm` starts `node`, which has to be found the same way.
        .envs(env::search_path().map(|p| ("PATH", p)))
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    let (tx, rx) = mpsc::channel::<String>();
    let pipes: Vec<Box<dyn Read + Send>> =
        vec![Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    let readers: Vec<_> = pipes
        .into_iter()
        .map(|pipe| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                    // Progress bars redraw with \r: keep the last state.
                    let line = line.rsplit('\r').next().unwrap_or("").to_string();
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            })
        })
        .collect();
    drop(tx);
    let mut last = Vec::new();
    for line in rx {
        if take(&line) {
            continue;
        }
        last.push(line.clone());
        if last.len() > 6 {
            last.remove(0);
        }
        log(line);
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        let tail = last.iter().rev().find(|l| !l.trim().is_empty()).cloned().unwrap_or_default();
        Err(format!("{program} exited with {status}{}", if tail.is_empty() { String::new() } else { format!(": {tail}") }))
    }
}

/// Copy a program or another file over `dst`.
pub(crate) fn replace_file(src: &Path, dst: &Path) -> Result<(), String> {
    make_parent(dst)?;
    // Under another name first: a program that is running cannot be
    // written to, but it can be replaced.
    let part = dst.with_extension("rastrum-part");
    std::fs::copy(src, &part)
        .and_then(|_| std::fs::rename(&part, dst))
        .inspect_err(|_| drop(std::fs::remove_file(&part)))
        .map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dst.display()))
}

/// Download `url` to the file `to` with curl (part of Windows and macOS) or wget.
pub(crate) fn fetch(url: &str, to: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    let (exe, args): (_, &[&str]) = if let Some(curl) = env::which("curl") {
        (curl, &["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--connect-timeout", "30", "--output"])
    } else if let Some(wget) = env::which("wget") {
        (wget, &["-nv", "-t", "3", "-T", "30", "-O"])
    } else {
        return Err("downloading needs `curl` or `wget`, and neither was found on PATH".into());
    };
    log(format!("downloading {url}"));
    let out = Command::new(&exe).args(args).arg(to).arg(url).stdin(Stdio::null()).output().map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let why = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no connection?").trim();
    Err(format!("cannot download {}: {why}", url.rsplit('/').next().unwrap_or(url)))
}

/// Download a font file. It gets its name only once it is complete and its
/// checksum is right.
fn download(d: &Download, log: &dyn Fn(String)) -> Result<(), String> {
    let name = d.dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let part = d.dst.with_file_name(format!("{name}.part"));
    let result = fetch(&d.file.url(), &part, log).and_then(|()| {
        if !d.file.is_at(&part) {
            return Err(format!("the download of {name} is damaged (its checksum is wrong): try again"));
        }
        std::fs::rename(&part, &d.dst).map_err(|e| format!("cannot write {}: {e}", d.dst.display()))
    });
    match result {
        Ok(()) => log(format!("installed {}", d.dst.display())),
        Err(_) => drop(std::fs::remove_file(&part)),
    }
    result
}

/// Windows lists a user's fonts in the registry; other programs do not see a
/// font that is only in the folder.
fn register_font(path: &Path) -> Result<(), String> {
    let name = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let out = Command::new("reg")
        .args(["add", r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts", "/v", &format!("{name} (TrueType)"), "/t", "REG_SZ", "/d"])
        .arg(path)
        .arg("/f")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run reg: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("cannot register {}: {}", path.display(), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

pub const BEGIN: &str = ">>> rastrum (managed by the Rastrum installer)";
pub const END: &str = "<<< rastrum";

/// `text` with `body` between the markers, replacing an earlier block, or
/// `None` when there is no block and `unless` is already in the text.
pub fn set_block(text: &str, comment: &str, body: &str, unless: Option<&str>) -> Option<String> {
    let begin = format!("{comment} {BEGIN}");
    let end = format!("{comment} {END}");
    let block = format!("{begin}\n{}\n{end}\n", body.trim_end());
    if let (Some(b), Some(e)) = (text.find(&begin), text.find(&end)) {
        if b < e {
            let after = &text[e + end.len()..];
            let after = after.strip_prefix('\n').unwrap_or(after);
            return Some(format!("{}{block}{after}", &text[..b]));
        }
    }
    if unless.is_some_and(|u| text.contains(u)) {
        return None;
    }
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str(&block);
    Some(out)
}

pub(crate) fn make_parent(p: &Path) -> Result<(), String> {
    match p.parent() {
        Some(dir) => std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display())),
        None => Ok(()),
    }
}

fn backup_path(p: &Path) -> PathBuf {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut candidate = p.with_file_name(format!("{name}.rastrum-backup"));
    let mut n = 2;
    while candidate.symlink_metadata().is_ok() {
        candidate = p.with_file_name(format!("{name}.rastrum-backup{n}"));
        n += 1;
    }
    candidate
}

#[cfg(unix)]
fn link(src: &Path, dst: &Path, _log: &dyn Fn(String)) -> Result<(), String> {
    std::os::unix::fs::symlink(src, dst).map_err(|e| format!("cannot link {}: {e}", dst.display()))
}

/// Windows allows links only in Developer Mode or as administrator: copy
/// instead, and say so, since a copy does not follow `git pull`.
#[cfg(windows)]
fn link(src: &Path, dst: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    let made = if src.is_dir() { std::os::windows::fs::symlink_dir(src, dst) } else { std::os::windows::fs::symlink_file(src, dst) };
    if made.is_ok() {
        return Ok(());
    }
    log("links are not allowed here: copying instead (run the installer again after updating)".into());
    copy_tree(src, dst).map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dst.display()))
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_file() {
        std::fs::copy(src, dst)?;
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        if entry.file_name() == "node_modules" {
            continue;
        }
        copy_tree(&entry.path(), &dst.join(entry.file_name()))?;
    }
    Ok(())
}

fn remove_link(p: &Path) -> Result<(), String> {
    // A link to a folder is removed with remove_dir on Windows.
    std::fs::remove_file(p).or_else(|_| std::fs::remove_dir(p)).map_err(|e| format!("cannot replace {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_that_is_there_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("rastrum-install-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dst = dir.join("font.otf");
        std::fs::write(&dst, "not a font").unwrap();
        let file = &crate::fonts::MUSIC_FONTS[0].pack.files[0];
        assert!(!file.is_at(&dst), "another file under the same name is replaced");
        assert!(!file.is_at(&dir.join("missing.otf")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The files that come with the desktop editor install without a
    /// checkout, cargo or npm.
    #[test]
    fn installs_from_a_bundle() {
        use crate::plan::{self, Options, TypstInfo, TypstSource};
        let dir = std::env::temp_dir().join(format!("rastrum-install-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bundle = dir.join("app/share");
        let exe = format!("rastrum{}", std::env::consts::EXE_SUFFIX);
        for (path, text) in [(format!("bin/{exe}"), "program"), ("typst/rastrum/typst.toml".into(), "version = \"9.9.9\""), ("docs/index.html".into(), "book")] {
            let path = bundle.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let env = Env { repo: dir.join("share"), home: dir.clone(), bundle: Some(bundle) };
        let typst = TypstInfo::detect(&env);
        assert!(!typst.slim_build, "this bundle has no build without Typst");
        let options = Options { build: true, typst: TypstSource::Embedded, root: Some(dir.join("root")), bin: None, typst_package: false, rebuild_plugin: true, compile: true, desktop_editor: true, docs: true, languages: vec![], music_fonts: vec![], editors: vec![] };
        let plan = plan::build(&env, &options, &typst);
        assert!(!plan.steps.iter().any(|s| matches!(&s.action, Action::Build { .. }) || matches!(&s.action, Action::Run { program, .. } if program == "cargo")));
        for _ in 0..2 {
            for s in plan.steps.iter().filter(|s| !matches!(s.action, Action::Run { .. })) {
                assert_eq!(run_action(&env, &s.action, &|_| {}), Ok(Outcome::Done), "{}", s.title);
            }
        }
        assert_eq!(std::fs::read_to_string(dir.join("root/bin").join(exe)).unwrap(), "program");
        assert_eq!(std::fs::read_to_string(dir.join("share/docs/index.html")).unwrap(), "book");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn builds_and_installs_a_program() {
        let dir = std::env::temp_dir().join(format!("rastrum-install-build-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // The user's cargo settings can put the program anywhere.
        for (path, text) in [
            ("Cargo.toml", "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n"),
            ("src/main.rs", "fn main() {}\n"),
            (".cargo/config.toml", "[build]\ntarget-dir = \"elsewhere\"\n"),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let env = Env { repo: dir.clone(), home: dir.clone(), bundle: None };
        let dst = dir.join("bin").join(format!("tiny{}", std::env::consts::EXE_SUFFIX));
        let build = |bin| Action::Build { bin, args: ["build", "--bin", bin].map(String::from).to_vec(), repo: dir.clone(), dst: dst.clone() };
        // The second time cargo has nothing to compile, and still says where it is.
        for _ in 0..2 {
            assert_eq!(run_action(&env, &build("tiny"), &|l| assert!(!l.starts_with('{'), "{l}")), Ok(Outcome::Done));
            assert!(Command::new(&dst).status().unwrap().success());
            std::fs::remove_file(&dst).unwrap();
        }
        assert!(run_action(&env, &build("other"), &|_| {}).is_err());
        assert!(!dst.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn block_appends_then_replaces() {
        let once = set_block("(setq x 1)", ";;", "(require 'a)", None).unwrap();
        assert_eq!(once, format!("(setq x 1)\n\n;; {BEGIN}\n(require 'a)\n;; {END}\n"));
        let twice = set_block(&format!("{once}(setq y 2)\n"), ";;", "(require 'b)", None).unwrap();
        assert_eq!(twice, format!("(setq x 1)\n\n;; {BEGIN}\n(require 'b)\n;; {END}\n(setq y 2)\n"));
    }

    #[test]
    fn block_leaves_hand_setup_alone() {
        assert_eq!(set_block("(require 'rastrum-mode)\n", ";;", "x", Some("rastrum-mode")), None);
        assert_eq!(set_block("", "#", "x", None).unwrap(), format!("# {BEGIN}\nx\n# {END}\n"));
    }
}
