//! Reporting a bug: the report the user writes, what the editor can add to
//! it, and the GitHub issue it becomes.
//!
//! A relay (`relay`) files it, so the user needs no account. One who has an
//! account can file it on GitHub instead, in a form the editor fills in: then
//! GitHub tells them of answers. The issue is public, so the window shows
//! every word and picture of it first.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::advanced::image::Handle;
use iced::system::Information;
use iced::widget::text_editor::{self, Content};
use serde::{Deserialize, Serialize};

use crate::docs::WEBSITE;
use crate::relay;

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
    /// What the last export was, and why it failed if it did.
    pub export: Option<(String, Option<String>)>,
    /// The name and the text of the score.
    pub score: Option<(String, String)>,
    /// Folders to leave out of what the messages say.
    pub folders: Vec<PathBuf>,
}

/// What the user can leave out or add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The pages in sight in the previews.
    Preview,
    /// What the last export wrote, or why it could not.
    Export,
    System,
    Crash,
    Messages,
    Score,
}

/// The most bytes of files in a report.
pub const FILES: usize = 6 << 20;

/// A file for the report.
#[derive(Clone)]
pub struct Attachment {
    pub part: Part,
    /// `preview-1.png`: what the relay takes, and never the user's own name
    /// for it.
    pub name: String,
    /// What the report calls it.
    pub caption: String,
    pub data: Arc<Vec<u8>>,
    /// The picture, to show in the window.
    pub picture: Option<Handle>,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Attachment({}, {} bytes)", self.name, self.data.len())
    }
}

/// A page as a PNG file.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut w| w.write_image_data(rgba)).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Read what an export wrote: a file, or the first of several.
pub fn exported(written: &[PathBuf]) -> Vec<Attachment> {
    let mut files: Vec<PathBuf> = vec![];
    for p in written {
        if p.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
            inside.sort();
            files.extend(inside);
        } else {
            files.push(p.clone());
        }
    }
    let mut out: Vec<Attachment> = vec![];
    // Half of the room: the pictures of the previews need some too.
    let mut room = (FILES / 2) as u64;
    for f in files {
        let kind = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let size = std::fs::metadata(&f).map_or(u64::MAX, |m| m.len());
        if out.len() == 3 || size > room || !["pdf", "svg", "png", "musicxml", "mxl"].contains(&kind.as_str()) {
            continue;
        }
        let Ok(data) = std::fs::read(&f) else { continue };
        room -= size;
        out.push(Attachment { part: Part::Export, name: format!("export-{}.{kind}", out.len() + 1), caption: f.file_name().unwrap_or_default().to_string_lossy().to_string(), data: Arc::new(data), picture: None });
    }
    out
}

#[derive(Clone, Debug)]
pub enum Message {
    Title(String),
    Edit(text_editor::Action),
    Include(Part, bool),
    System(Box<Information>),
    /// The pictures and files are ready.
    Captured(Vec<Attachment>),
    /// Look for issues like this one.
    Similar,
    /// File it through the relay.
    Send,
    /// The relay's answer: the address of the issue.
    Sent(Result<String, String>),
    /// Look at the issue that was filed.
    Look,
    /// Open GitHub's form with the report in it.
    Form,
    Copy,
    /// Back from the form to the report.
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
    /// The relay, if there is one.
    pub relay: Option<String>,
    /// The same as long as it is the same report.
    id: String,
    pub files: Vec<Attachment>,
    /// The files are still being made.
    pub waiting: bool,
    pub sending: bool,
    system: Option<Box<Information>>,
    include: Vec<Part>,
    /// The text of the issue, as it will be filed.
    pub body: String,
    pub stage: Stage,
    pub copied: bool,
    pub problem: Option<String>,
}

/// How far the report is.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Writing,
    /// The browser has the form.
    Form(Link),
    /// It is filed, as this issue.
    Filed(String),
}

/// GitHub's form, filled in.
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
            relay: relay::address(),
            id: new_id(),
            files: vec![],
            waiting: false,
            sending: false,
            system: None,
            // The score is the user's work: only they add it.
            include: vec![Part::Preview, Part::Export, Part::Messages, Part::System, Part::Crash],
            body: String::new(),
            stage: Stage::Writing,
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
        self.stage = Stage::Writing;
        self.files.clear();
        self.waiting = true;
        self.copied = false;
        self.problem = None;
        self.write();
    }

    /// The parts there are, and whether each goes into the report.
    pub fn parts(&self) -> Vec<(Part, bool)> {
        let there = |p: &Part| match p {
            Part::Preview => self.files.iter().any(|f| f.part == Part::Preview),
            Part::Export => self.facts.export.is_some(),
            Part::System => true,
            Part::Crash => self.crash.is_some(),
            Part::Messages => !self.facts.messages.is_empty(),
            Part::Score => self.facts.score.is_some(),
        };
        [Part::Preview, Part::Export, Part::Messages, Part::Crash, Part::System, Part::Score].into_iter().filter(there).map(|p| (p, self.include.contains(&p))).collect()
    }

    /// Whether there is enough to send.
    pub fn ready(&self) -> bool {
        !self.waiting && !self.sending && !self.title.trim().is_empty() && (self.crashed || !self.what.text().trim().is_empty())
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
            Message::Captured(files) => {
                self.files = files;
                self.waiting = false;
            }
            Message::Back => self.stage = Stage::Writing,
            Message::Sent(answer) => {
                self.sending = false;
                match answer {
                    Ok(url) => self.stage = Stage::Filed(url),
                    Err(e) => self.problem = Some(e),
                }
                return;
            }
            Message::Similar | Message::Send | Message::Look | Message::Form | Message::Copy | Message::Finish => return,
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
        let linked = |part: Part| self.files.iter().filter(move |f| f.part == part).map(|f| format!("{}[{}]({})", if f.name.ends_with(".png") { "!" } else { "" }, f.caption.replace(['[', ']', '\n'], " "), f.name)).collect::<Vec<_>>().join("\n\n");
        if has(Part::Preview) && self.files.iter().any(|f| f.part == Part::Preview) {
            section("Preview", linked(Part::Preview));
        }
        if let Some((what, failed)) = self.facts.export.as_ref().filter(|_| has(Part::Export)) {
            let files = linked(Part::Export);
            section("Export", match failed {
                Some(why) => format!("{what} failed:\n\n{}", fenced(&clean(why))),
                None if files.is_empty() => format!("{what}, too large to add"),
                None => format!("{what}:\n\n{files}"),
            });
        }
        if has(Part::Messages) && !self.facts.messages.is_empty() {
            section("Messages", fenced(&clean(&self.facts.messages)));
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
        if has(Part::System) {
            section("System", self.about_system());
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

    /// The files that go into the report.
    pub fn chosen(&self) -> Vec<&Attachment> {
        self.files.iter().filter(|f| self.include.contains(&f.part)).collect()
    }

    /// What the relay is sent.
    pub fn parcel(&self) -> relay::Parcel {
        let files = self.chosen().into_iter().map(|f| relay::File { name: f.name.clone(), data: f.data.clone() }).collect();
        relay::Parcel { id: self.id.clone(), title: self.title.trim().chars().take(200).collect(), body: self.body.clone(), files }
    }

    /// The report without its files, which a form or the clipboard cannot
    /// hold.
    pub fn plain(&self) -> String {
        self.chosen().iter().fold(self.body.clone(), |b, f| b.replace(&format!("]({})", f.name), &format!("] (add {} here)", f.name)).replace(&format!("![{}]", f.caption), &format!("[{}]", f.caption)))
    }

    /// Put the files in a folder, for the user to add to the form.
    pub fn put_down(&self) -> std::io::Result<Option<PathBuf>> {
        let files = self.chosen();
        if files.is_empty() {
            return Ok(None);
        }
        let folder = std::env::temp_dir().join(format!("rastrum-report-{}", self.id));
        std::fs::create_dir_all(&folder)?;
        for f in files {
            std::fs::write(folder.join(&f.name), &f.data[..])?;
        }
        Ok(Some(folder))
    }

    /// GitHub's form for a new issue, filled in.
    pub fn link(&self) -> Link {
        // The template gives the issue its label, which a link can only do
        // for those who may label issues.
        let of = |body: &str| format!("{WEBSITE}/issues/new?template=bug_report.md&title={}&body={}", encode(self.title.trim()), encode(body));
        let url = of(&self.plain());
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

/// A number no other report has.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Seeded at random by the system.
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{:016x}{:016x}", random(), random() ^ time)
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
        r.facts = Facts { window: "Window 10 × 10".into(), messages: "Error in /work/songs/a.ras".into(), score: Some(("a.ras".into(), "#part(flute)[ c4 ]\n".into())), folders: vec!["/work/songs".into()], export: None };
        r.write();
        r
    }

    fn picture() -> Attachment {
        Attachment { part: Part::Preview, name: "preview-1.png".into(), caption: "Full score, page 1".into(), data: Arc::new(png(1, 1, &[0, 0, 0, 255]).unwrap()), picture: None }
    }

    #[test]
    fn the_score_is_only_sent_when_asked_for() {
        let mut r = report();
        assert!(r.body.starts_with("They collide.\n\n### Messages\n\n```\nError in a.ras\n```\n\n### System\n\n- Rastrum editor "), "{}", r.body);
        assert!(!r.body.contains("#part"), "{}", r.body);
        r.update(Message::Include(Part::Score, true));
        assert!(r.body.ends_with("### Score\n\n`a.ras`\n\n```\n#part(flute)[ c4 ]\n```"), "{}", r.body);
        r.update(Message::Include(Part::System, false));
        r.update(Message::Include(Part::Messages, false));
        assert!(!r.body.contains("System") && !r.body.contains("Messages"));
    }

    #[test]
    fn pictures_go_with_the_text_that_shows_them() {
        let mut r = report();
        r.update(Message::Captured(vec![picture()]));
        assert!(r.body.contains("### Preview\n\n![Full score, page 1](preview-1.png)"), "{}", r.body);
        assert_eq!(r.parcel().files.len(), 1);
        assert!(r.plain().contains("[Full score, page 1] (add preview-1.png here)") && !r.plain().contains("]("), "{}", r.plain());
        r.update(Message::Include(Part::Preview, false));
        assert!(!r.body.contains("Preview") && r.parcel().files.is_empty());
    }

    #[test]
    fn an_export_is_added_or_why_it_failed() {
        let folder = std::env::temp_dir().join(format!("rastrum-editor-export-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, size) in [("b.pdf", 10), ("a.pdf", 10), ("huge.pdf", FILES), ("notes.txt", 10)] {
            std::fs::write(folder.join(name), vec![b'x'; size]).unwrap();
        }
        let files = exported(std::slice::from_ref(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(files.iter().map(|f| (f.name.as_str(), f.caption.as_str())).collect::<Vec<_>>(), [("export-1.pdf", "a.pdf"), ("export-2.pdf", "b.pdf")]);
        let mut r = report();
        r.facts.export = Some(("PDF export".into(), None));
        r.update(Message::Captured(files));
        assert!(r.body.contains("### Export\n\nPDF export:\n\n[a.pdf](export-1.pdf)\n\n[b.pdf](export-2.pdf)"), "{}", r.body);
        r.facts.export = Some(("PDF export".into(), Some("no room in /work/songs/a.pdf".into())));
        r.update(Message::Captured(vec![]));
        assert!(r.body.contains("PDF export failed:\n\n```\nno room in a.pdf\n```"), "{}", r.body);
    }

    #[test]
    fn a_report_that_was_not_sent_can_be_sent_again() {
        let mut r = report();
        let id = r.parcel().id;
        r.sending = true;
        assert!(!r.ready());
        r.update(Message::Sent(Err("Tomorrow.".into())));
        assert!(r.ready() && r.problem.is_some() && r.parcel().id == id);
        r.update(Message::Sent(Ok("https://x".into())));
        assert_eq!(r.stage, Stage::Filed("https://x".into()));
        assert_ne!(Report::new().id, id);
    }

    #[test]
    fn a_link_holds_the_report_or_asks_to_paste_it() {
        let mut r = report();
        let l = r.link();
        assert!(!l.paste && l.url.starts_with("https://github.com/fenneltheloon/rastrum/issues/new?template=bug_report.md&title=Slurs%20%26%20ties&body=They%20collide.%0A%0A%23%23%23%20Messages"), "{}", l.url);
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
