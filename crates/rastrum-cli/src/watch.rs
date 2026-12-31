//! Watch mode and the live preview.
//!
//! Both keep one process alive across compilations, so the caches of the
//! Rastrum engraver and of Typst (see `rastrum_core::incremental`) carry
//! over: after an edit only the work the edit affects is done again. Files
//! are watched with the operating system's change notifications, so a
//! recompilation starts as soon as an editor saves.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};

use crate::Args;

/// The files the current compilation read.
static DEPS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Record files the current compilation depends on.
pub fn depend_on(paths: impl IntoIterator<Item = PathBuf>) {
    let mut deps = DEPS.lock().unwrap();
    for p in paths {
        deps.insert(std::fs::canonicalize(&p).unwrap_or(p));
    }
}

/// The errors the current compilation printed, for the preview to show.
static REPORTED: Mutex<String> = Mutex::new(String::new());

/// Record errors that were printed (without colour).
pub fn reported(text: String) {
    REPORTED.lock().unwrap().push_str(&text);
}

fn take_deps() -> BTreeSet<PathBuf> {
    std::mem::take(&mut *DEPS.lock().unwrap())
}

/// How many compilations a cached result may go unused before it is dropped,
/// as in `typst watch`.
pub const MAX_AGE: usize = 10;

/// Waits for changes to a set of files.
struct Changes {
    watcher: notify::RecommendedWatcher,
    rx: std::sync::mpsc::Receiver<notify::Result<notify::Event>>,
    /// Folders being watched (files are watched through their folder, so
    /// editors that save by replacing the file are seen too).
    dirs: BTreeSet<PathBuf>,
}

impl Changes {
    fn new() -> Result<Changes, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let watcher = notify::recommended_watcher(move |e| {
            let _ = tx.send(e);
        })
        .map_err(|e| format!("cannot watch files: {e}"))?;
        Ok(Changes { watcher, rx, dirs: BTreeSet::new() })
    }

    /// Block until one of `files` changes. Bursts of events (an editor
    /// writing a file in several steps) count as one change.
    fn wait(&mut self, files: &BTreeSet<PathBuf>) {
        let dirs: BTreeSet<PathBuf> = files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)).collect();
        for d in self.dirs.difference(&dirs).cloned().collect::<Vec<_>>() {
            let _ = self.watcher.unwatch(&d);
            self.dirs.remove(&d);
        }
        for d in dirs {
            if !self.dirs.contains(&d) && self.watcher.watch(&d, RecursiveMode::NonRecursive).is_ok() {
                self.dirs.insert(d);
            }
        }
        // Drop events from before this compilation finished.
        while self.rx.try_recv().is_ok() {}
        let relevant = |e: &notify::Result<notify::Event>| match e {
            Ok(e) => !e.kind.is_access() && e.paths.iter().any(|p| files.contains(&std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))),
            Err(_) => false,
        };
        loop {
            match self.rx.recv() {
                Ok(e) if relevant(&e) => break,
                Ok(_) => continue,
                Err(_) => return,
            }
        }
        // Debounce: wait for the burst to end.
        while self.rx.recv_timeout(Duration::from_millis(30)).is_ok() {}
    }
}

fn status(ok: bool, took: Duration) {
    let ms = took.as_secs_f64() * 1000.0;
    if ok {
        if crate::color() {
            eprintln!("\x1b[1;32mcompiled\x1b[0m in {ms:.0} ms");
        } else {
            eprintln!("compiled in {ms:.0} ms");
        }
    } else {
        eprintln!("compilation failed after {ms:.0} ms");
    }
}

/// `rastrum watch`, `compile --watch`: write the output again after every
/// change, until interrupted.
pub fn watch(args: &Args) -> ExitCode {
    let mut changes = match Changes::new() {
        Ok(c) => c,
        Err(e) => {
            crate::print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    loop {
        take_deps();
        let start = Instant::now();
        let ok = crate::run(args) == ExitCode::SUCCESS;
        status(ok, start.elapsed());
        rastrum_core::incremental::evict(MAX_AGE);
        let deps = take_deps();
        if deps.is_empty() {
            return ExitCode::FAILURE;
        }
        eprintln!("watching {} file{} (Ctrl-C to stop)", deps.len(), if deps.len() == 1 { "" } else { "s" });
        changes.wait(&deps);
    }
}

/// `rastrum preview`: serve a page that shows the score and updates as soon
/// as a file of the project changes. With `--jump <command>`, a click on the
/// score runs the command with `{file}`, `{line}` and `{column}` filled in,
/// to open the source in an editor.
pub fn preview(args: &Args) -> ExitCode {
    let port = args.port.unwrap_or(3737);
    let title = args.input.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let on_jump: Option<crate::preview::JumpHandler> = args.jump.clone().map(|cmd| {
        std::sync::Arc::new(move |j: crate::srcmap::Jump, click: bool| {
            if click {
                run_jump(&cmd, &j);
            }
        }) as crate::preview::JumpHandler
    });
    let preview = match crate::preview::Preview::start(port, &title, on_jump) {
        Ok(p) => p,
        Err(e) => {
            crate::print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    eprintln!("preview at {} (Ctrl-C to stop)", preview.url);
    if args.open {
        crate::preview::open_browser(&preview.url);
    }
    let mut changes = match Changes::new() {
        Ok(c) => c,
        Err(e) => {
            crate::print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    loop {
        take_deps();
        let start = Instant::now();
        let (result, map) = compile_for_preview(args);
        let ok = result.is_ok();
        let took = start.elapsed();
        preview.update(result, map, took.as_secs_f64() * 1000.0);
        status(ok, took);
        rastrum_core::incremental::evict(MAX_AGE);
        let deps = take_deps();
        if deps.is_empty() {
            return ExitCode::FAILURE;
        }
        changes.wait(&deps);
    }
}

/// Compile for the preview: the pages and their source map, or the error
/// to show (diagnostics are also printed).
pub fn compile_for_preview(args: &Args) -> (Result<crate::doc::Doc, String>, Option<crate::srcmap::SourceMap>) {
    REPORTED.lock().unwrap().clear();
    crate::srcmap::take();
    let mut args = args.clone();
    let result = crate::layouts::reload(&mut args).and_then(|()| crate::layouts::check(&args)).and_then(|()| crate::document(&args)).and_then(|doc| doc.layout().map(|_| doc));
    let engraving = crate::srcmap::take();
    match result {
        Ok(doc) => {
            let map = engraving.and_then(|e| crate::srcmap::SourceMap::build(&doc, e));
            (Ok(doc), map)
        }
        Err(e) => {
            let e = e.strip_prefix(crate::RENDERED).unwrap_or(&e).to_string();
            if !e.is_empty() {
                eprintln!("{}", e.trim_end());
            }
            (Err(shown(&e)), None)
        }
    }
}

/// The error of a compilation as a program shows it: `e`, or what was
/// printed if that is empty.
pub fn shown(e: &str) -> String {
    let printed = std::mem::take(&mut *REPORTED.lock().unwrap());
    match (e.is_empty(), printed.is_empty()) {
        (false, _) => strip_ansi(e.strip_prefix(crate::RENDERED).unwrap_or(e)),
        (true, false) => printed,
        (true, true) => "the score has errors: see the terminal".into(),
    }
}

/// Run `--jump`'s command for a click.
fn run_jump(cmd: &str, j: &crate::srcmap::Jump) {
    let line = cmd.replace("{file}", &j.path.display().to_string()).replace("{line}", &j.line.to_string()).replace("{column}", &j.column.to_string());
    let (sh, flag) = if cfg!(windows) { ("cmd", "/C") } else { ("sh", "-c") };
    if let Err(e) = std::process::Command::new(sh).args([flag, &line]).spawn() {
        eprintln!("cannot run `{line}`: {e}");
    }
}

pub(crate) fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' && it.peek() == Some(&'[') {
            for c in it.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colours_from_errors() {
        assert_eq!(strip_ansi("\x1b[1;31merror\x1b[0m: x"), "error: x");
    }

    #[test]
    fn records_dependencies() {
        depend_on([PathBuf::from("/nonexistent/a.ras")]);
        assert!(take_deps().contains(Path::new("/nonexistent/a.ras")));
    }
}
