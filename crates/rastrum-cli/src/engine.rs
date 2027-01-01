//! The engraver of a project that is pinned to another version of Rastrum,
//! for the desktop editor: that version's program, run as
//! `rastrum session`, doing what [`crate::session`] does in this process.
//!
//! # The protocol
//!
//! Each message is a line of JSON, on standard input for the program and on
//! standard output for its answers. A request has an `op`, its arguments and
//! an `id`; the answer has the same `id` and either `ok` or `error`. An answer
//! with `bytes` is followed by that many bytes (a drawn page). What needs no
//! answer (`set-text`, `release`, `evict`) has no `id`.
//!
//! What was checked or compiled stays with the program, under a `key`, until
//! it is released. Places in files are byte offsets in the text as it was last
//! set, whatever it was when it was compiled.
//!
//! An old program and a new editor have to understand each other, and the
//! other way round: fields and ops may be added here, but none may change or
//! go away, and what is new must be optional for both.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rastrum_core::analysis::EventInfo;
use rastrum_core::Severity;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::overlay::{self, Revision};
use crate::session::{self, Imported, Jump, PageBox, Problem, Raster, View};
use crate::versions;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ── The editor's side ───────────────────────────────────────────────────

enum Slot {
    Running(Arc<Engine>),
    /// Why it cannot be had, and when that was.
    Failed(String, Instant),
}

/// By what the projects ask for: `0.2.0`, `0.2`.
static ENGINES: Mutex<Option<HashMap<String, Slot>>> = Mutex::new(None);

/// One version is fetched and started at a time.
static STARTING: Mutex<()> = Mutex::new(());

/// How long until a version that could not be fetched is tried again.
const AGAIN: Duration = Duration::from_secs(60);

/// How long the window waits for an answer that takes no work.
const SOON: Duration = Duration::from_secs(2);

fn slot<T>(pin: &str, f: impl FnOnce(&Slot) -> Option<T>) -> Option<T> {
    lock(&ENGINES).as_ref()?.get(pin).and_then(f)
}

fn alive(pin: &str) -> Option<Arc<Engine>> {
    slot(pin, |s| match s {
        Slot::Running(e) if e.runs() => Some(e.clone()),
        _ => None,
    })
}

fn failure(pin: &str) -> Option<String> {
    slot(pin, |s| match s {
        Slot::Failed(why, at) if at.elapsed() < AGAIN => Some(why.clone()),
        _ => None,
    })
}

/// The engine of the project a file is in, if that has one and it runs.
pub fn running(path: &Path) -> Option<Arc<Engine>> {
    alive(&versions::elsewhere(path)?)
}

/// The engine of the project a file is in: fetched and started if need be.
/// `None` if this version does the work, be it because the other cannot be
/// had (see [`problem`]).
pub fn get(path: &Path) -> Option<Arc<Engine>> {
    let pin = versions::elsewhere(path)?;
    if let Some(e) = alive(&pin) {
        return Some(e);
    }
    let _one = lock(&STARTING);
    if let Some(e) = alive(&pin) {
        return Some(e);
    }
    if failure(&pin).is_some() {
        return None;
    }
    let started = versions::get(&pin, &|_| {}).and_then(|v| Engine::start(&v, &pin));
    // Nothing is typed between the texts it gets here and those it gets from
    // `set_text`, which waits for this lock.
    let mut engines = lock(&ENGINES);
    let engines = engines.get_or_insert_with(HashMap::new);
    match started {
        Ok(e) => {
            for (path, text) in overlay::open_files() {
                e.tell(json!({ "op": "set-text", "path": path, "text": text }));
            }
            engines.insert(pin, Slot::Running(e.clone()));
            Some(e)
        }
        Err(why) => {
            engines.insert(pin, Slot::Failed(why, Instant::now()));
            None
        }
    }
}

/// The version that has to be fetched before anything can be done for the
/// project a file is in.
pub fn to_fetch(path: &Path) -> Option<String> {
    versions::elsewhere(path).filter(|pin| alive(pin).is_none() && failure(pin).is_none() && versions::find(pin).is_none())
}

/// For a project that this version engraves in the place of another: why.
pub fn problem(path: &Path) -> Option<Problem> {
    let pin = versions::elsewhere(path)?;
    let why = slot(&pin, |s| match s {
        Slot::Failed(why, _) => Some(why.clone()),
        Slot::Running(_) => None,
    })?;
    let (config, _) = versions::pin_of(path.parent()?)?;
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    let range = crate::config_problem(&text, config.parent()?).map_or(0..0, |(_, at)| at);
    let (line, column) = overlay::line_column(&text, range.start);
    Some(Problem { path: config, severity: Severity::Warning, code: "", message: versions::cannot_get(&pin, &why), notes: vec![], range, line, column, fixes: vec![] })
}

fn all() -> Vec<Arc<Engine>> {
    let engines = lock(&ENGINES);
    engines.iter().flat_map(|e| e.values()).filter_map(|s| match s { Slot::Running(e) => Some(e.clone()), _ => None }).collect()
}

/// Tell every engine the text of an open file.
pub fn set_text(path: &Path, text: Option<String>) {
    for e in all() {
        e.tell(json!({ "op": "set-text", "path": path, "text": text }));
    }
}

pub fn evict(n: usize) {
    for e in all() {
        e.tell(json!({ "op": "evict", "n": n }));
    }
}

type Answer = Result<(Value, Vec<u8>), String>;

/// Who waits for which answer; `None` once the program has ended.
type Waiting = Arc<Mutex<Option<HashMap<u64, mpsc::Sender<Answer>>>>>;

pub struct Engine {
    version: String,
    input: Mutex<ChildStdin>,
    waiting: Waiting,
    next: AtomicU64,
}

impl Engine {
    fn start(version: &versions::Installed, pin: &str) -> Result<Arc<Engine>, String> {
        let mut command = version.command(pin);
        // Without a console window of its own.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command.arg("session").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("cannot run {}: {e}", version.program.display()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err("it has no input".into()) };
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let answers = waiting.clone();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Some((id, answer)) = read_answer(&mut output) {
                if let Some(to) = lock(&answers).as_mut().and_then(|w| w.remove(&id)) {
                    let _ = to.send(answer);
                }
            }
            lock(&answers).take();
            let _ = child.kill();
            let _ = child.wait();
        });
        Ok(Arc::new(Engine { version: version.version.clone(), input: Mutex::new(input), waiting, next: AtomicU64::new(1) }))
    }

    fn runs(&self) -> bool {
        lock(&self.waiting).is_some()
    }

    fn write(&self, message: &Value) -> bool {
        let mut input = lock(&self.input);
        input.write_all(format!("{message}\n").as_bytes()).and_then(|()| input.flush()).is_ok()
    }

    fn tell(&self, message: Value) {
        self.write(&message);
    }

    fn ask(&self, mut message: Value, wait: Option<Duration>) -> Answer {
        let stopped = || format!("Rastrum {}, which this project asks for, stopped working", self.version);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        message["id"] = json!(id);
        let (tx, rx) = mpsc::channel();
        lock(&self.waiting).as_mut().ok_or_else(stopped)?.insert(id, tx);
        if !self.write(&message) {
            return Err(stopped());
        }
        match wait {
            None => rx.recv().map_err(|_| stopped())?,
            Some(t) => rx.recv_timeout(t).map_err(|_| stopped())?,
        }
    }

    fn get<T: DeserializeOwned>(&self, message: Value, wait: Option<Duration>) -> Result<T, String> {
        serde_json::from_value(self.ask(message, wait)?.0).map_err(|e| format!("Rastrum {} gave an unexpected answer: {e}", self.version))
    }

    pub fn check(self: &Arc<Self>, path: &Path) -> Option<Checked> {
        let found: Option<CheckedReply> = self.get(json!({ "op": "check", "path": path }), None).ok()?;
        let found = found?;
        Some(Checked { parts: found.parts, kept: Kept { engine: self.clone(), key: found.key }, events: Mutex::default() })
    }

    pub fn compile(self: &Arc<Self>, path: &Path, view: &View) -> Result<Compiled, String> {
        let r: CompiledReply = self.get(json!({ "op": "compile", "path": path, "view": view }), None)?;
        let pages = match (r.error, r.key) {
            (None, Some(key)) => {
                let pages = r.pages.iter().map(|p| (u128::from_str_radix(&p.id, 16).unwrap_or_default(), (p.width, p.height))).collect();
                Ok(Arc::new(Pages { kept: Kept { engine: self.clone(), key }, pages, has_map: r.map }))
            }
            (e, _) => Err(e.unwrap_or_else(|| "there are no pages".into())),
        };
        Ok(Compiled { main: r.main, pages, millis: r.millis, no_music: r.no_music })
    }

    pub fn layouts(&self, path: &Path) -> Option<Vec<String>> {
        self.get(json!({ "op": "layouts", "path": path }), Some(SOON)).ok()
    }

    pub fn export_path(&self, path: &Path, view: &View, format: &str) -> Option<PathBuf> {
        self.get(json!({ "op": "export-path", "path": path, "view": view, "format": format }), Some(SOON)).ok()
    }

    pub fn export(&self, path: &Path, view: &View, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
        self.get(json!({ "op": "export", "path": path, "view": view, "out": out, "format": format }), None)
    }

    pub fn export_parts(&self, path: &Path) -> Result<PathBuf, String> {
        self.get(json!({ "op": "export-parts", "path": path }), None)
    }

    pub fn import(&self, path: &Path) -> Result<Imported, String> {
        #[derive(Deserialize)]
        struct Reply {
            source: String,
            #[serde(default)]
            notes: Vec<String>,
        }
        let r: Reply = self.get(json!({ "op": "import", "path": path }), None)?;
        Ok(Imported { source: r.source, notes: r.notes })
    }
}

fn read_answer(output: &mut impl BufRead) -> Option<(u64, Answer)> {
    let mut line = String::new();
    if output.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut v: Value = serde_json::from_str(&line).ok()?;
    let mut bytes = vec![0; v["bytes"].as_u64().unwrap_or(0) as usize];
    output.read_exact(&mut bytes).ok()?;
    let answer = match v["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok((v["ok"].take(), bytes)),
    };
    Some((v["id"].as_u64()?, answer))
}

#[derive(Deserialize)]
struct CheckedReply {
    key: u64,
    #[serde(default)]
    parts: Vec<String>,
}

#[derive(Deserialize)]
struct CompiledReply {
    key: Option<u64>,
    main: PathBuf,
    error: Option<String>,
    #[serde(default)]
    pages: Vec<PageReply>,
    /// Whether it knows where things are written.
    #[serde(default)]
    map: bool,
    #[serde(default)]
    millis: f64,
    no_music: Option<String>,
}

#[derive(Deserialize)]
struct PageReply {
    id: String,
    width: f64,
    height: f64,
}

/// Something that the program keeps for as long as this is there.
struct Kept {
    engine: Arc<Engine>,
    key: u64,
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.engine.tell(json!({ "op": "release", "key": self.key }));
    }
}

/// What the program found when it checked a project.
pub struct Checked {
    kept: Kept,
    pub parts: Vec<String>,
    /// The events of each file, in its text at a revision. The window asks
    /// for them each time it is drawn.
    events: Mutex<HashMap<PathBuf, (Revision, Vec<EventInfo>)>>,
}

impl Checked {
    pub fn problems(&self) -> Vec<Problem> {
        self.kept.engine.get(json!({ "op": "problems", "key": self.kept.key }), Some(SOON)).unwrap_or_default()
    }

    pub fn events_in(&self, path: &Path) -> Vec<EventInfo> {
        let now = overlay::revision(path);
        let mut known = lock(&self.events);
        if let Some((_, events)) = known.get(path).filter(|(at, _)| *at == now) {
            return events.clone();
        }
        let list: Vec<Value> = self.kept.engine.get(json!({ "op": "events", "key": self.kept.key, "path": path }), Some(SOON)).unwrap_or_default();
        let events: Vec<EventInfo> = list.iter().map(event).collect();
        known.insert(path.to_path_buf(), (now, events.clone()));
        events
    }
}

pub struct Compiled {
    pub main: PathBuf,
    pub pages: Result<Arc<Pages>, String>,
    pub millis: f64,
    pub no_music: Option<String>,
}

/// Pages that the program laid out.
pub struct Pages {
    kept: Kept,
    /// The hash and the size of each.
    pub pages: Vec<(u128, (f64, f64))>,
    pub has_map: bool,
}

impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pages({} by Rastrum {})", self.pages.len(), self.kept.engine.version)
    }
}

impl Pages {
    pub fn render(&self, page: usize, scale: f64) -> Result<Raster, String> {
        let (size, rgba) = self.kept.engine.ask(json!({ "op": "render", "key": self.kept.key, "page": page, "scale": scale }), None)?;
        let of = |k: &str| size[k].as_u64().unwrap_or(0) as u32;
        let (width, height) = (of("width"), of("height"));
        if rgba.len() != width as usize * height as usize * 4 {
            return Err("the drawn page is not whole".into());
        }
        Ok(Raster { width, height, rgba })
    }

    pub fn svg(&self, page: usize) -> Result<String, String> {
        self.kept.engine.get(json!({ "op": "svg", "key": self.kept.key, "page": page }), None)
    }

    pub fn at(&self, page: usize, x: f64, y: f64) -> Option<Jump> {
        self.kept.engine.get(json!({ "op": "at", "key": self.kept.key, "page": page, "x": x, "y": y }), Some(SOON)).ok()?
    }

    pub fn system_start(&self, page: usize, y: f64) -> Option<Jump> {
        self.kept.engine.get(json!({ "op": "system-start", "key": self.kept.key, "page": page, "y": y }), Some(SOON)).ok()?
    }

    pub fn find(&self, path: &Path, offset: usize) -> Option<PageBox> {
        self.kept.engine.get(json!({ "op": "find", "key": self.kept.key, "path": path, "offset": offset }), Some(SOON)).ok()?
    }
}

/// A word that is one of a few, such as a code: kept for good.
fn word(s: &str) -> &'static str {
    static WORDS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut words = lock(&WORDS);
    if let Some(w) = words.iter().find(|w| **w == s) {
        return w;
    }
    words.push(Box::leak(s.to_string().into_boxed_str()));
    words[words.len() - 1]
}

pub fn name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    String::deserialize(d).map(|s| word(&s))
}

pub fn severity<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Severity, D::Error> {
    Ok(match String::deserialize(d)?.as_str() {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        _ => Severity::Info,
    })
}

fn event(v: &Value) -> EventInfo {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let number = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
    let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(str::to_string).collect();
    EventInfo {
        file: text("file"),
        start: number("start"),
        end: number("end"),
        line: number("line"),
        column: number("column"),
        movement: number("movement"),
        part: text("part"),
        staff: number("staff"),
        voice: number("voice"),
        bar: v["bar"].as_i64().unwrap_or(0) as i32,
        bar_start: v["bar_start"] == true,
        beat: text("beat"),
        kind: word(v["kind"].as_str().unwrap_or_default()),
        pitches: list("pitches"),
        written: list("written"),
        harmonics: list("harmonics"),
        duration: text("duration"),
        duration_name: text("duration_name"),
        split: v["split"] == true,
    }
}

// ── The program's side ──────────────────────────────────────────────────

/// What it keeps until the editor releases it.
#[derive(Default)]
struct Shelf {
    last: u64,
    checked: HashMap<u64, Arc<session::Checked>>,
    compiled: HashMap<u64, Arc<session::Compiled>>,
}

static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);

fn shelf<T>(f: impl FnOnce(&mut Shelf) -> T) -> T {
    f(lock(&SHELF).get_or_insert_with(Shelf::default))
}

/// `rastrum session`: answer an editor until it closes the input.
pub fn serve() -> ExitCode {
    session::init();
    // One at a time and in order, on a thread that keeps its caches.
    let (work, jobs) = mpsc::channel::<Value>();
    let worker = move || jobs.into_iter().for_each(|m| reply(&m));
    if std::thread::Builder::new().stack_size(STACK).spawn(worker).is_err() {
        return ExitCode::FAILURE;
    }
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(m) = serde_json::from_str::<Value>(&line) else { continue };
        match m["op"].as_str().unwrap_or_default() {
            "check" | "compile" | "evict" => drop(work.send(m)),
            // These take their time: the others do not wait for them.
            "render" | "svg" | "export" | "export-parts" | "import" => {
                let _ = std::thread::Builder::new().stack_size(STACK).spawn(move || reply(&m));
            }
            _ => reply(&m),
        }
    }
    ExitCode::SUCCESS
}

/// Deeply nested scores may need more than a thread has by default.
const STACK: usize = 16 << 20;

fn reply(m: &Value) {
    // A bug in the engraver costs an answer, not the program.
    let answer = std::panic::catch_unwind(|| answer(m)).unwrap_or_else(|e| {
        let what = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        Err(format!("Rastrum {} has a bug that this score brings out: {what}", versions::OWN))
    });
    let Some(id) = m.get("id") else { return };
    let (head, bytes) = match answer {
        Ok((v, bytes)) => (json!({ "id": id, "ok": v, "bytes": bytes.len() }), bytes),
        Err(e) => (json!({ "id": id, "error": e }), vec![]),
    };
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(format!("{head}\n").as_bytes()).and_then(|()| out.write_all(&bytes)).and_then(|()| out.flush());
}

fn answer(m: &Value) -> Answer {
    let path = || PathBuf::from(m["path"].as_str().unwrap_or_default());
    let view = || serde_json::from_value::<View>(m["view"].clone()).unwrap_or_default();
    let format = || m["format"].as_str().unwrap_or("pdf");
    let key = m["key"].as_u64().unwrap_or(0);
    let number = |k: &str| m[k].as_f64().unwrap_or(0.0);
    let page = m["page"].as_u64().unwrap_or(0) as usize;
    let checked = || shelf(|s| s.checked.get(&key).cloned()).ok_or("it was released");
    let compiled = || shelf(|s| s.compiled.get(&key).cloned()).ok_or("it was released");
    let map = || Ok::<_, String>(compiled()?.map.clone().ok_or("it has no source map")?);
    let pages = || {
        let pages = compiled()?.pages.clone()?;
        if page < pages.len() { Ok(pages) } else { Err("there is no such page".to_string()) }
    };
    let ok = match m["op"].as_str().unwrap_or_default() {
        "set-text" => {
            session::set_text(&path(), m["text"].as_str().map(str::to_string));
            Value::Null
        }
        "release" => {
            let old = shelf(|s| (s.checked.remove(&key), s.compiled.remove(&key)));
            drop(old);
            Value::Null
        }
        "evict" => {
            session::evict(m["n"].as_u64().unwrap_or(1) as usize);
            Value::Null
        }
        "check" => match session::check(&path()) {
            None => Value::Null,
            Some(c) => {
                let parts = c.parts();
                let key = shelf(|s| {
                    s.last += 1;
                    s.checked.insert(s.last, Arc::new(c));
                    s.last
                });
                json!({ "key": key, "parts": parts })
            }
        },
        "problems" => json!(checked()?.problems()),
        "events" => json!(checked()?.events_in(&path())),
        "compile" => {
            let c = session::compile(&path(), &view());
            let head = json!({ "main": c.main, "millis": c.millis, "no_music": c.no_music(), "map": c.map.is_some() });
            let mut v = head;
            match &c.pages {
                Err(e) => v["error"] = json!(e),
                Ok(p) => {
                    v["pages"] = (0..p.len()).map(|i| { let (w, h) = p.size(i); json!({ "id": format!("{:032x}", p.id(i)), "width": w, "height": h }) }).collect();
                    v["key"] = json!(shelf(|s| {
                        s.last += 1;
                        s.compiled.insert(s.last, Arc::new(c));
                        s.last
                    }));
                }
            }
            v
        }
        "render" => {
            let r = pages()?.render(page, number("scale"));
            return Ok((json!({ "width": r.width, "height": r.height }), r.rgba));
        }
        "svg" => json!(pages()?.svg(page)),
        "find" => json!(map()?.find(&path(), m["offset"].as_u64().unwrap_or(0) as usize)),
        "at" => json!(map()?.at(page, number("x"), number("y"))),
        "system-start" => json!(map()?.system_start(page, number("y"))),
        "layouts" => json!(session::layouts(&path())),
        "export-path" => json!(session::export_path(&path(), &view(), format())),
        "export" => json!(session::export(&path(), &view(), Path::new(m["out"].as_str().unwrap_or_default()), format())?),
        "export-parts" => json!(session::export_parts(&path())?),
        "import" => json!(session::import(&path())?),
        op => return Err(format!("Rastrum {} does not know `{op}`", versions::OWN)),
    };
    Ok((ok, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_and_problems_come_through_whole() {
        let file = Path::new("/nowhere/engine.ras");
        session::set_text(file, Some("#part(clarinet)[ c4 d8 e f4 r | <c e>1 ]".into()));
        let checked = session::check(file).unwrap();
        let events = checked.events_in(file);
        assert!(events.len() >= 3);
        let through: Vec<EventInfo> = json!(events).as_array().unwrap().iter().map(event).collect();
        assert_eq!(through, events);
        session::set_text(file, Some("#part(clarinet)[ c4 d e #stacato f ]".into()));
        let checked = session::check(file).unwrap();
        let problems = checked.problems();
        assert!(!problems.is_empty() && !problems[0].fixes.is_empty());
        assert_eq!(serde_json::from_value::<Vec<Problem>>(json!(problems)).unwrap(), problems);
        session::set_text(file, None);
    }

    #[test]
    fn answers_as_this_process_does() {
        let file = Path::new("/nowhere/engine-pages.ras");
        let src = "#part(flute)[ c4 d e f ]";
        let ask = |m: Value| answer(&m).unwrap();
        ask(json!({ "op": "set-text", "path": file, "text": src }));
        let (c, _) = ask(json!({ "op": "compile", "path": file, "view": View::Part("flute".into()) }));
        let c: CompiledReply = serde_json::from_value(c).unwrap();
        let key = c.key.unwrap();
        assert!(c.error.is_none() && c.map && c.pages.len() == 1);
        let (size, rgba) = ask(json!({ "op": "render", "key": key, "page": 0, "scale": 1.0 }));
        assert_eq!(rgba.len() as u64, size["width"].as_u64().unwrap() * size["height"].as_u64().unwrap() * 4);
        let (found, _) = ask(json!({ "op": "find", "key": key, "path": file, "offset": 19 }));
        let b: PageBox = serde_json::from_value(found).unwrap();
        let (jump, _) = ask(json!({ "op": "at", "key": key, "page": 0, "x": b.x + b.w / 2.0, "y": b.y + b.h / 2.0 }));
        assert_eq!(serde_json::from_value::<Jump>(jump).unwrap().start, 19);
        assert!(answer(&json!({ "op": "render", "key": key, "page": 7, "scale": 1.0 })).is_err());
        ask(json!({ "op": "release", "key": key }));
        assert!(answer(&json!({ "op": "svg", "key": key, "page": 0 })).is_err());
        assert!(answer(&json!({ "op": "nosuch" })).unwrap_err().contains("nosuch"));
        ask(json!({ "op": "set-text", "path": file, "text": null }));
    }

    #[test]
    fn an_answer_is_a_line_and_its_bytes() {
        let mut input = std::io::Cursor::new(b"{\"id\":1,\"ok\":{\"a\":2},\"bytes\":3}\n\n{\n{\"id\":2,\"error\":\"no\"}\n".to_vec());
        assert_eq!(read_answer(&mut input), Some((1, Ok((json!({ "a": 2 }), b"\n{\n".to_vec())))));
        assert_eq!(read_answer(&mut input), Some((2, Err("no".into()))));
        assert_eq!(read_answer(&mut input), None);
    }
}
