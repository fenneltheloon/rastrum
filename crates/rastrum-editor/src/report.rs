//! Reporting a bug: the report the user writes, what the editor can add to
//! it, and the GitHub issue it becomes.
//!
//! The editor sends nothing itself. It opens GitHub's form for a new issue,
//! filled in, and the user files it there with an account of their own. The
//! issue is public, so the window shows every word of it first.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iced::system::Information;
use iced::widget::text_editor::{self, Content};
use serde::{Deserialize, Serialize};

use crate::docs::WEBSITE;

/// How the engraver's error begins when it panicked: the preview then
/// offers to report it.
pub const BUG: &str = "Rastrum ran into a bug";

/// The longest link to open. Windows passes programs links of about 2000
/// characters; GitHub takes about 8000, and fewer if one has to sign in
/// first.
const LINK: usize = if cfg!(windows) { 2000 } else { 6000 };
/// GitHub takes 65536 characters.
const BODY: usize = 60_000;

// ── Crashes ─────────────────────────────────────────────────────────────

/// A panic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crash {
    pub message: String,
    /// The line of Rastrum's source.
    pub place: String,
    /// The functions it happened in, innermost first.
    pub trace: Vec<String>,
    pub version: String,
}

/// The last panic since the editor started.
static LAST: Mutex<Option<Crash>> = Mutex::new(None);

/// Keep every panic for a report. One of the main thread ends the editor, so
/// it also goes to a file, which the next start finds.
pub fn catch_crashes() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let message = info.payload().downcast_ref::<String>().cloned().or_else(|| info.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        let place = info.location().map(|l| format!("{}:{}:{}", source(l.file()), l.line(), l.column())).unwrap_or_default();
        let trace = functions(&std::backtrace::Backtrace::force_capture().to_string());
        let crash = Crash { message, place, trace, version: version() };
        if std::thread::current().name() == Some("main") {
            if let Some(f) = file() {
                let _ = keep(&f, &crash);
            }
        }
        // Not `lock`: this must not wait for a thread that panicked.
        if let Ok(mut last) = LAST.try_lock() {
            *last = Some(crash);
        }
    }));
}

fn file() -> Option<PathBuf> {
    Some(crate::settings::folder()?.join("crash.json"))
}

fn keep(f: &Path, crash: &Crash) -> std::io::Result<()> {
    std::fs::create_dir_all(f.parent().unwrap_or(Path::new("")))?;
    std::fs::write(f, serde_json::to_string_pretty(crash)?)
}

fn take(f: &Path) -> Option<Crash> {
    let text = std::fs::read_to_string(f).ok()?;
    let _ = std::fs::remove_file(f);
    serde_json::from_str(&text).ok()
}

/// The crash that ended the last run, told once.
pub fn last_run() -> Option<Crash> {
    take(&file()?)
}

/// A source file without the folders of the machine that built it.
fn source(file: &str) -> String {
    let file = file.replace('\\', "/");
    match file.find("/registry/src/") {
        // …/registry/src/index.crates.io-0123/crate-1.0/src/lib.rs
        Some(i) => file[i + "/registry/src/".len()..].split_once('/').map_or(file.clone(), |(_, rest)| rest.to_string()),
        None => file.rfind("/crates/").map_or(file.clone(), |i| file[i + 1..].to_string()),
    }
}

/// The names of the functions in a backtrace, from where the panic began.
fn functions(trace: &str) -> Vec<String> {
    let names: Vec<&str> = trace.lines().filter_map(|l| l.trim().split_once(": ").filter(|(n, _)| n.parse::<u32>().is_ok()).map(|(_, name)| name.trim())).collect();
    let start = names.iter().rposition(|n| n.contains("core::panicking::") || n.contains("begin_panic")).map_or(0, |i| i + 1);
    // The standard library's own functions say little, and the types in some
    // names go on for pages.
    let library = |n: &str| ["std::", "core::", "alloc::"].iter().any(|l| n.trim_start_matches(['<', '&']).starts_with(l));
    let short = |n: &str| if n.chars().count() > 120 { n.chars().take(119).chain(['…']).collect() } else { n.to_string() };
    names[start..].iter().filter(|n| !library(n) && !n.contains("<unknown>")).take(16).map(|n| short(n)).collect()
}

// ── The report ──────────────────────────────────────────────────────────

/// What the editor knows that may help, gathered as the window opens.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The window, the theme and the like.
    pub window: String,
    /// The messages that show about the score.
    pub messages: String,
    /// The name and the text of the score.
    pub score: Option<(String, String)>,
    /// Folders to leave out of what the messages say.
    pub folders: Vec<PathBuf>,
}

/// What the user can leave out or add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    System,
    Crash,
    Messages,
    Score,
}

#[derive(Clone, Debug)]
pub enum Message {
    Title(String),
    Edit(text_editor::Action),
    Include(Part, bool),
    System(Box<Information>),
    /// Look for issues like this one.
    Similar,
    /// Open GitHub's form with the report in it.
    Send,
    Copy,
    /// Back from "sent" to the report.
    Back,
    /// It was filed: the next report starts empty.
    Finish,
}

pub struct Report {
    pub title: String,
    pub what: Content,
    pub facts: Facts,
    pub crash: Option<Crash>,
    /// Whether this is about the crash that ended the last run.
    pub crashed: bool,
    system: Option<Box<Information>>,
    include: Vec<Part>,
    /// The text of the issue, as it will be filed.
    pub body: String,
    /// The browser has it, whole or not.
    pub sent: Option<Link>,
    pub copied: bool,
    pub problem: Option<String>,
}

/// Where to file a report.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub url: String,
    /// Too long for a link: the report has to be pasted.
    pub paste: bool,
}

impl Report {
    pub fn new() -> Report {
        Report {
            title: String::new(),
            what: Content::new(),
            facts: Facts::default(),
            crash: None,
            crashed: false,
            system: None,
            // The score is the user's work and the messages may quote it.
            include: vec![Part::System, Part::Crash],
            body: String::new(),
            sent: None,
            copied: false,
            problem: None,
        }
    }

    pub fn of_crash(crash: Crash) -> Report {
        let mut r = Report { crashed: true, title: "The editor closed unexpectedly".into(), crash: Some(crash), ..Report::new() };
        r.write();
        r
    }

    /// Bring up to date what the editor knows; what the user wrote stays.
    pub fn refresh(&mut self, facts: Facts) {
        self.facts = facts;
        if !self.crashed {
            self.crash = LAST.lock().unwrap_or_else(|e| e.into_inner()).clone();
        }
        self.sent = None;
        self.copied = false;
        self.problem = None;
        self.write();
    }

    /// The parts there are, and whether each goes into the report.
    pub fn parts(&self) -> Vec<(Part, bool)> {
        let there = |p: &Part| match p {
            Part::System => true,
            Part::Crash => self.crash.is_some(),
            Part::Messages => !self.facts.messages.is_empty(),
            Part::Score => self.facts.score.is_some(),
        };
        [Part::System, Part::Crash, Part::Messages, Part::Score].into_iter().filter(there).map(|p| (p, self.include.contains(&p))).collect()
    }

    /// Whether there is enough to send.
    pub fn ready(&self) -> bool {
        !self.title.trim().is_empty() && (self.crashed || !self.what.text().trim().is_empty())
    }

    /// Change the report. Opening links and the clipboard are the caller's.
    pub fn update(&mut self, m: Message) {
        self.copied = false;
        match m {
            Message::Title(t) => self.title = t,
            Message::Edit(a) => {
                let edit = a.is_edit();
                self.what.perform(a);
                if !edit {
                    return;
                }
            }
            Message::Include(p, on) => {
                self.include.retain(|i| *i != p);
                if on {
                    self.include.push(p);
                }
            }
            Message::System(i) => self.system = Some(i),
            Message::Back => self.sent = None,
            Message::Similar | Message::Send | Message::Copy | Message::Finish => return,
        }
        self.problem = None;
        self.write();
    }

    fn write(&mut self) {
        let has = |p| self.include.contains(&p);
        let clean = |t: &str| scrub(t, &self.facts.folders, dirs::home_dir().as_deref());
        let mut out = self.what.text().trim().to_string();
        let mut section = |title: &str, text: String| {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&format!("### {title}\n\n{text}"));
        };
        if has(Part::System) {
            section("System", self.about_system());
        }
        if let Some(c) = self.crash.as_ref().filter(|_| has(Part::Crash)) {
            let mut text = format!("{}\nat {}", c.message, c.place);
            if c.version != version() {
                text.push_str(&format!("\nin version {}", c.version));
            }
            for f in &c.trace {
                text.push_str(&format!("\n  {f}"));
            }
            section("Crash", fenced(&clean(&text)));
        }
        if has(Part::Messages) && !self.facts.messages.is_empty() {
            section("Messages", fenced(&clean(&self.facts.messages)));
        }
        if let Some((name, text)) = self.facts.score.as_ref().filter(|_| has(Part::Score)) {
            section("Score", format!("`{}`\n\n{}", name.replace('`', "'"), fenced(text.trim_end())));
        }
        self.body = shorten(out);
    }

    fn about_system(&self) -> String {
        let mut lines = vec![format!("- Rastrum editor {}", version())];
        let i = self.system.as_deref();
        let name = i.and_then(|i| i.system_version.clone().or(i.system_name.clone())).unwrap_or_else(|| std::env::consts::OS.into());
        lines.push(format!("- {name}, {}", std::env::consts::ARCH));
        if let Some(i) = i {
            lines.push(format!("- Graphics: {} ({})", i.graphics_adapter, i.graphics_backend));
        }
        if !self.facts.window.is_empty() {
            lines.push(format!("- {}", self.facts.window));
        }
        lines.join("\n")
    }

    /// GitHub's form for a new issue, filled in.
    pub fn link(&self) -> Link {
        // The template gives the issue its label, which a link can only do
        // for those who may label issues.
        let of = |body: &str| format!("{WEBSITE}/issues/new?template=bug_report.md&title={}&body={}", encode(self.title.trim()), encode(body));
        let url = of(&self.body);
        if url.len() <= LINK {
            return Link { url, paste: false };
        }
        Link { url: of("Your report is too long for a link. It is on your clipboard: paste it here, in place of this text."), paste: true }
    }

    /// The issues that may be about the same.
    pub fn similar(&self) -> String {
        format!("{WEBSITE}/issues?q={}", encode(format!("is:issue {}", self.title.trim()).trim()))
    }

    /// Forget the crash that was reported.
    pub fn finish(&self) {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// The version, and the commit if GitHub built it.
fn version() -> String {
    let commit = option_env!("GITHUB_SHA").and_then(|c| c.get(..9));
    let from = match (crate::bundle::dir().is_some(), commit) {
        (true, Some(c)) => format!("installed, commit {c}"),
        (false, Some(c)) => format!("commit {c}"),
        (true, None) => "installed".into(),
        (false, None) => "built from a checkout".into(),
    };
    format!("{} ({from})", env!("CARGO_PKG_VERSION"))
}

/// Without the folders of the score, and without the user's name, which the
/// home folder has.
fn scrub(text: &str, folders: &[PathBuf], home: Option<&Path>) -> String {
    let mut out = text.replace(r"\\?\", "");
    let mut folders: Vec<&PathBuf> = folders.iter().collect();
    // The innermost first.
    folders.sort_by_key(|f| std::cmp::Reverse(f.as_os_str().len()));
    let folders = folders.into_iter().map(|f| (f.as_path(), "")).chain(home.map(|h| (h, "~")));
    for (path, with) in folders {
        let path = path.to_string_lossy();
        let path = path.trim_start_matches(r"\\?\").trim_end_matches(['/', '\\']);
        if path.len() < 3 {
            continue;
        }
        // As it is, as Rust quotes it, and with the slashes of a URL.
        for path in [path.to_string(), path.replace('\\', r"\\"), path.replace('\\', "/")] {
            if with.is_empty() {
                for slash in [r"\\", "\\", "/"] {
                    out = out.replace(&format!("{path}{slash}"), "");
                }
            } else {
                out = out.replace(&path, with);
            }
        }
    }
    out
}

/// A block of code, whatever is in it.
fn fenced(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{text}\n{fence}")
}

/// GitHub refuses what is too long. The score is last, so it loses its end.
fn shorten(mut body: String) -> String {
    if body.len() <= BODY {
        return body;
    }
    let mut at = BODY;
    while !body.is_char_boundary(at) {
        at -= 1;
    }
    body.truncate(at);
    body.push_str("\n… (cut here: too long for an issue)");
    body
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crash() -> Crash {
        Crash { message: "no such staff".into(), place: "crates/rastrum-core/src/x.rs:1:2".into(), trace: vec!["rastrum_core::layout".into()], version: version() }
    }

    fn report() -> Report {
        let mut r = Report::new();
        r.update(Message::Title("Slurs & ties".into()));
        r.update(Message::Edit(text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new("They collide.".into())))));
        r.facts = Facts { window: "Window 10 × 10".into(), messages: "Error in /work/songs/a.ras".into(), score: Some(("a.ras".into(), "#part(flute)[ c4 ]\n".into())), folders: vec!["/work/songs".into()] };
        r.write();
        r
    }

    #[test]
    fn the_score_and_messages_are_only_sent_when_asked_for() {
        let mut r = report();
        assert!(r.body.starts_with("They collide.\n\n### System\n\n- Rastrum editor "), "{}", r.body);
        assert!(!r.body.contains("#part") && !r.body.contains("a.ras"), "{}", r.body);
        r.update(Message::Include(Part::Score, true));
        r.update(Message::Include(Part::Messages, true));
        assert!(r.body.contains("```\nError in a.ras\n```"), "{}", r.body);
        assert!(r.body.ends_with("### Score\n\n`a.ras`\n\n```\n#part(flute)[ c4 ]\n```"), "{}", r.body);
        r.update(Message::Include(Part::System, false));
        assert!(!r.body.contains("System"));
    }

    #[test]
    fn a_link_holds_the_report_or_asks_to_paste_it() {
        let mut r = report();
        let l = r.link();
        assert!(!l.paste && l.url.starts_with("https://github.com/fenneltheloon/rastrum/issues/new?template=bug_report.md&title=Slurs%20%26%20ties&body=They%20collide.%0A%0A%23%23%23%20System"), "{}", l.url);
        r.facts.score = Some(("a.ras".into(), "é".repeat(BODY)));
        r.update(Message::Include(Part::Score, true));
        let l = r.link();
        assert!(l.paste && l.url.len() <= LINK && l.url.contains("clipboard"), "{}", l.url);
        assert!(r.body.len() < 65_536 && r.body.ends_with("too long for an issue)"));
    }

    #[test]
    fn a_report_needs_words() {
        let mut r = Report::new();
        r.update(Message::Title("Slurs".into()));
        assert!(!r.ready());
        assert!(report().ready());
        assert!(Report::of_crash(crash()).ready(), "of a crash, the crash is enough");
    }

    #[test]
    fn folders_and_user_names_are_left_out() {
        let home = Path::new("/home/ada");
        let folders = [PathBuf::from("/home/ada/Music"), PathBuf::from("/home/ada/Music/suite")];
        assert_eq!(scrub("/home/ada/Music/suite/i.ras, /home/ada/Music/b.ras, /home/ada/.config", &folders, Some(home)), "i.ras, b.ras, ~/.config");
        let windows = [PathBuf::from(r"\\?\C:\Users\Ada\Music")];
        assert_eq!(scrub(r#"\\?\C:\Users\Ada\Music\a.ras "C:\\Users\\Ada\\Music\\a.ras" C:/Users/Ada/x"#, &windows, Some(Path::new(r"C:\Users\Ada"))), r#"a.ras "a.ras" ~/x"#);
        assert_eq!(source("/home/ada/.cargo/registry/src/index.crates.io-1/iced-0.14.0/src/lib.rs"), "iced-0.14.0/src/lib.rs");
        assert_eq!(source("/home/ada/rastrum/crates/rastrum-core/src/lib.rs"), "crates/rastrum-core/src/lib.rs");
    }

    #[test]
    fn code_with_backticks_stays_code() {
        assert_eq!(fenced("a ``` b"), "````\na ``` b\n````");
    }

    #[test]
    fn a_crash_is_told_once() {
        let f = std::env::temp_dir().join(format!("rastrum-editor-crash-{}/crash.json", std::process::id()));
        keep(&f, &crash()).unwrap();
        assert_eq!(take(&f), Some(crash()));
        assert_eq!(take(&f), None);
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_backtrace_starts_where_the_panic_did() {
        let trace = "   0: std::backtrace::Backtrace::create\n             at /rustc/x/lib.rs:1:2\n   1: core::panicking::panic_fmt\n   2: rastrum_core::layout::place\n             at ./crates/x.rs:3:4\n   3: <core::option::Option<u8>>::map\n   4: main\n";
        assert_eq!(functions(trace), ["rastrum_core::layout::place", "main"]);
    }
}
