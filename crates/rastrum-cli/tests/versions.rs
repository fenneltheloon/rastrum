//! A project pinned to another version is engraved by that version: from the
//! command line, in editors, and in the desktop editor. The other version is
//! this one behind a script that says it is 9.9.9 and keeps a list of what it
//! was run for, in a release in a folder.
#![cfg(all(unix, feature = "embed-typst"))]

use std::io::{BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use lsp_server::{Message, Notification, Request};
use rastrum_cli::session::{self, View};
use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_rastrum");
const SCORE: &str = "#part(flute)[ c4 d e f ]\n#part(cello)[ c1 ]\n";

struct Place {
    dir: PathBuf,
}

impl Place {
    /// A folder with a release 9.9.9 and a project pinned to it.
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("rastrum-other-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("song")).unwrap();
        let p = Place { dir: std::fs::canonicalize(dir).unwrap() };
        let system = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "macos-apple-silicon",
            ("macos", _) => "macos-intel",
            (_, "aarch64") => "linux-arm64",
            _ => "linux-x64",
        };
        let folder = format!("rastrum-cli-9.9.9-{system}");
        let release = p.dir.join("releases/download/v9.9.9");
        std::fs::create_dir_all(&release).unwrap();
        std::fs::create_dir_all(p.dir.join(&folder)).unwrap();
        let program = p.dir.join(&folder).join("rastrum");
        std::fs::write(&program, format!("#!/bin/sh\n[ \"$1\" = --version ] && echo rastrum 9.9.9 && exit\necho \"$1\" >> '{}'\nexec '{BIN}' \"$@\"\n", p.dir.join("runs").display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let sh = format!("tar -czf '{0}/{folder}.tar.gz' {folder} && cd '{0}' && (sha256sum *.gz || shasum -a 256 *.gz) > SHA256SUMS.txt", release.display());
        assert!(Command::new("sh").args(["-c", &sh]).current_dir(&p.dir).status().unwrap().success());
        p.write("song/score.ras", SCORE);
        p.pin("9.9.9");
        p
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), text).unwrap();
    }

    fn pin(&self, version: &str) {
        self.write("song/rastrum.toml", &format!("[project]\nmain = \"score.ras\"\nrastrum = \"{version}\"\n"));
    }

    /// What the other version was run for since the last time.
    fn runs(&self) -> Vec<String> {
        let file = self.dir.join("runs");
        let runs = std::fs::read_to_string(&file).unwrap_or_default().lines().map(str::to_string).collect();
        let _ = std::fs::remove_file(file);
        runs
    }

    fn env(&self) -> [(&'static str, String); 3] {
        [("RASTRUM_RELEASES", format!("file://{}", self.dir.join("releases").display())), ("RASTRUM_VERSIONS", self.dir.join("versions").display().to_string()), ("RASTRUM_TYPST", "/nonexistent/typst".into())]
    }

    fn rastrum(&self, args: &[&str]) -> Output {
        Command::new(BIN).args(args).current_dir(self.dir.join("song")).envs(self.env()).output().unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn the_command_line_hands_over() {
    let p = Place::new("cli");
    let first = p.rastrum(&["compile", "-o", "out.pdf"]);
    assert!(first.status.success() && stderr(&first).contains("fetching Rastrum 9.9.9"), "{}", stderr(&first));
    assert!(p.dir.join("song/out.pdf").is_file());
    assert_eq!(p.runs(), ["compile"]);
    // It is kept, and an option only it may know is left to it.
    let again = p.rastrum(&["check", "--news"]);
    assert!(!again.status.success() && !stderr(&again).contains("fetching"));
    assert_eq!(p.runs(), ["check"]);
    // The exit code is its own.
    p.write("song/score.ras", "#part(flute)[ c4 #nosuch ]");
    assert_eq!(p.rastrum(&["check"]).status.code(), Some(1));
    p.write("song/score.ras", SCORE);
    p.runs();
    // Unless told otherwise.
    let own = p.rastrum(&["check", "--any-version", "score.ras"]);
    assert!(own.status.success(), "{}", stderr(&own));
    assert!(p.rastrum(&["versions"]).stdout.windows(5).any(|w| w == b"9.9.9"));
    // One that is not there.
    p.pin("9.9.8");
    let none = p.rastrum(&["check"]);
    assert!(!none.status.success() && stderr(&none).contains("for Rastrum 9.9.8, which cannot be fetched") && stderr(&none).contains("--any-version"), "{}", stderr(&none));
    // Removed again.
    assert!(p.rastrum(&["versions", "remove", "9.9.9"]).status.success());
    assert!(!p.dir.join("versions/9.9.9").exists() && p.runs().is_empty());
}

#[test]
fn the_language_server_passes_messages_on() {
    let p = Place::new("lsp");
    std::fs::create_dir_all(p.dir.join("free")).unwrap();
    p.write("free/score.ras", "#part(flute)[ c4 #nosuch ]");
    p.write("song/score.ras", "#part(flute)[ c4 d #nosuch e f ]");
    let mut server = Command::new(BIN).arg("lsp").envs(p.env()).env_remove("RASTRUM_TYPST").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut input = server.stdin.take().unwrap();
    let output = server.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut output = BufReader::new(output);
        while let Ok(Some(m)) = Message::read(&mut output) {
            if tx.send(m).is_err() {
                break;
            }
        }
    });
    let next = || rx.recv_timeout(std::time::Duration::from_secs(60)).expect("a message");
    let mut send = |m: Message| m.write(&mut input).and_then(|()| input.flush()).unwrap();
    let note = |method: &str, params: Value| Message::Notification(Notification { method: method.into(), params });
    let ask = |id: i32, method: &str, params: Value| Message::Request(Request { id: id.into(), method: method.into(), params });
    let answer = |id: i32| loop {
        if let Message::Response(r) = next() {
            assert_eq!(r.id, id.into());
            assert!(r.error.is_none(), "{:?}", r.error);
            return r.result.unwrap_or_default();
        }
    };
    let uri = |file: &str| format!("file://{}", p.dir.join(file).display());
    // The diagnostics of a file, once there are `n`.
    let diagnostics = |file: &str, n: usize| loop {
        if let Message::Notification(m) = next() {
            let found = m.params["diagnostics"].as_array().cloned().unwrap_or_default();
            if m.params["uri"] == json!(uri(file)) && found.len() == n {
                return found;
            }
        }
    };
    let open = |file: &str| note("textDocument/didOpen", json!({ "textDocument": { "uri": uri(file), "languageId": "rastrum", "version": 1, "text": std::fs::read_to_string(p.dir.join(file)).unwrap() } }));
    send(ask(1, "initialize", json!({ "capabilities": {} })));
    answer(1);
    send(note("initialized", json!({})));

    send(open("free/score.ras"));
    diagnostics("free/score.ras", 1);
    assert!(p.runs().is_empty());
    // What comes while the version is fetched waits for it.
    send(open("song/score.ras"));
    send(note("textDocument/didChange", json!({ "textDocument": { "uri": uri("song/score.ras"), "version": 2 }, "contentChanges": [{ "text": SCORE }] })));
    let everything = json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 9, "character": 0 } });
    send(ask(2, "textDocument/inlayHint", json!({ "textDocument": { "uri": uri("song/score.ras") }, "range": everything })));
    assert_eq!(answer(2)[0]["label"], "m.1");
    assert_eq!(p.runs(), ["lsp"]);
    send(ask(3, "workspace/executeCommand", json!({ "command": "rastrum.export", "arguments": [uri("song/score.ras"), "mid"] })));
    assert_eq!(answer(3)["path"], json!(p.dir.join("song/score.mid")));

    // Pinned to a version that is not there: this one serves it, and says so.
    send(note("textDocument/didChange", json!({ "textDocument": { "uri": uri("song/score.ras"), "version": 3 }, "contentChanges": [{ "text": "#part(flute)[ c4 #nosuch ]" }] })));
    diagnostics("song/score.ras", 1);
    p.pin("9.9.8");
    let changed = || note("workspace/didChangeWatchedFiles", json!({ "changes": [{ "uri": uri("song/rastrum.toml"), "type": 2 }] }));
    send(changed());
    let why = diagnostics("song/rastrum.toml", 1);
    assert!(why[0]["message"].as_str().unwrap().contains("9.9.8, which cannot be fetched"), "{why:?}");
    diagnostics("song/score.ras", 1);
    // And back.
    p.pin("9.9");
    send(changed());
    diagnostics("song/rastrum.toml", 0);
    diagnostics("song/score.ras", 1);
    send(ask(4, "shutdown", Value::Null));
    answer(4);
    send(note("exit", Value::Null));
    assert!(server.wait().unwrap().success());
}

/// (The only test here that uses this process's environment.)
#[test]
fn the_desktop_editor_works_with_it() {
    let p = Place::new("session");
    for (k, v) in p.env() {
        std::env::set_var(k, v);
    }
    session::init();
    let file = p.dir.join("song/score.ras");
    let at = |s: &str| SCORE.find(s).unwrap();
    session::set_text(&file, Some(SCORE.into()));
    assert!(session::to_fetch(&file).unwrap().contains("9.9.9"));
    let checked = session::check(&file).unwrap();
    assert_eq!((session::to_fetch(&file), p.runs()), (None, vec!["session".to_string()]));
    assert_eq!(checked.parts(), ["flute", "cello"]);
    assert!(checked.problems().is_empty());

    let c = session::compile(&file, &View::Score);
    let (pages, map) = (c.pages.unwrap(), c.map.unwrap());
    // The same pages as here: this version is behind it.
    let free = p.dir.join("free.ras");
    session::set_text(&free, Some(SCORE.into()));
    let own = session::compile(&free, &View::Score).pages.unwrap();
    let (a, b) = (pages.render(0, 1.5), own.render(0, 1.5));
    assert_eq!((pages.len(), pages.size(0), a.width, a.height), (own.len(), own.size(0), b.width, b.height));
    assert!(a.rgba == b.rgba);
    let found = map.find(&file, at("e f")).unwrap();
    let jump = map.at(found.page, found.x + found.w / 2.0, found.y + found.h / 2.0).unwrap();
    assert_eq!((jump.path.as_path(), jump.start), (file.as_path(), at("e f")));

    // Typed since: places follow.
    session::set_text(&file, Some(format!("\n{SCORE}")));
    assert_eq!(checked.events_in(&file)[0].start, at("c4") + 1);
    assert_eq!(map.find(&file, at("e f") + 1), Some(found));
    session::set_text(&file, Some("#part(flute)[ c4 #stacato d ]".into()));
    let problems = session::check(&file).unwrap().problems();
    assert_eq!((problems[0].code, problems[0].fixes.len()), ("E0006", 1));
    assert!(session::compile(&file, &View::Score).pages.unwrap_err().contains("stacato"));

    session::set_text(&file, Some(SCORE.into()));
    let out = session::export_path(&file, &View::Part("flute".into()), "pdf");
    assert_eq!(out, p.dir.join("song/score-flute.pdf"));
    assert_eq!(session::export(&file, &View::Part("flute".into()), &out, "pdf").unwrap(), [out.clone()]);
    assert!(out.is_file());

    // A version that is not there: this one does it, and says so.
    p.pin("9.9.8");
    let checked = session::check(&file).unwrap();
    let problems = checked.problems();
    assert!(problems.len() == 1 && problems[0].path == Path::new(&p.dir.join("song/rastrum.toml")) && problems[0].line == 3, "{problems:?}");
    assert!(session::compile(&file, &View::Score).pages.is_ok());
    assert!(p.runs().is_empty());
}
