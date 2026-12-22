//! `rastrum lsp`: the language server, over stdio.
//!
//! One process serves every editor feature, as tinymist does for Typst:
//!
//! - diagnostics as you type, with the compiler's suggested fixes as quick
//!   fixes;
//! - completion with snippets and score templates, hovers, inlay hints (bar
//!   numbers, pitches, durations), the outline, folding, go to definition,
//!   references and links to included files (from `rastrum_ide`);
//! - the live preview, compiled from the editor's unsaved buffers, with
//!   click-to-source (`window/showDocument`), the preview following the
//!   cursor and, optionally, the editor following the preview's scrolling;
//! - commands for the editors' buttons: export (PDF, SVG, PNG, every part
//!   score), profile, preview.
//!
//! Commands (`workspace/executeCommand`), each taking the document's URI
//! first:
//!
//! | Command | Arguments | Result |
//! |---|---|---|
//! | `rastrum.preview` | uri | `{ url }`: starts (or retargets) the preview |
//! | `rastrum.stopPreview` | | |
//! | `rastrum.reveal` | uri, position | highlights the note at the position in the preview |
//! | `rastrum.export` | uri, format (`pdf`, `svg`, `png`) | `{ path }` |
//! | `rastrum.exportParts` | uri | `{ path }`: the full score and every part score |
//! | `rastrum.profile` | uri | `{ markdown }` |
//! | `rastrum.templates` | | the score templates |

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{select, Receiver, Sender};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types as lsp;
use lsp_types::Url;
use rastrum_core::analysis::{Analysis, EventInfo};
use rastrum_ide::HintConfig;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::preview::Preview;
use crate::Args;

/// Settings, from `initializationOptions` and `workspace/didChangeConfiguration`
/// (the `rastrum` section).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    inlay_hints: HintConfig,
    preview: PreviewSettings,
    /// Extra command-line options for every compilation (`--paper a5`).
    compile_args: Vec<String>,
    /// How long to wait after a keystroke before checking, in ms.
    debounce: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PreviewSettings {
    /// The preview highlights the note at the cursor.
    follow_cursor: bool,
    /// The editor follows the preview's scrolling.
    sync_scroll: bool,
    /// Open the preview in the browser (editors without a web view).
    open_browser: bool,
    /// The port (0: any free one).
    port: u16,
}

impl Default for PreviewSettings {
    fn default() -> Self {
        PreviewSettings { follow_cursor: true, sync_scroll: false, open_browser: false, port: 0 }
    }
}

struct Doc {
    text: String,
    version: i32,
}

/// The analysis of one project (a main file and what it includes).
struct Project {
    analysis: Arc<Analysis>,
    /// The main file's folder: event and diagnostic files are relative to it.
    dir: PathBuf,
    main: PathBuf,
    /// Files that got diagnostics, to clear them when they have none.
    published: Vec<Url>,
}

struct PreviewHandle {
    preview: Preview,
    main: PathBuf,
    compile: Sender<Args>,
    args: Args,
}

struct Server {
    out: Sender<Message>,
    docs: HashMap<Url, Doc>,
    settings: Settings,
    projects: HashMap<PathBuf, Project>,
    /// Documents changed since they were last checked, and when to check.
    dirty: Vec<Url>,
    deadline: Option<Instant>,
    preview: Option<PreviewHandle>,
    hint_refresh: bool,
}

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

fn request(out: &Sender<Message>, method: &str, params: Value) {
    let id = RequestId::from(format!("rastrum-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed)));
    let _ = out.send(Message::Request(Request { id, method: method.into(), params }));
}

fn notify(out: &Sender<Message>, method: &str, params: Value) {
    let _ = out.send(Message::Notification(Notification { method: method.into(), params }));
}

/// Run the language server on stdin and stdout until the client exits.
pub fn run() -> ExitCode {
    let (conn, io) = Connection::stdio();
    let ok = serve(conn);
    // The preview's threads hold the connection's sender, so the writer
    // thread may never end: do not wait for it (the shutdown reply was sent).
    drop(io);
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Serve one client on `conn` until it exits: true after a clean shutdown.
fn serve(conn: Connection) -> bool {
    let caps = json!({
        "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
        "completionProvider": { "triggerCharacters": ["#", "@", "-", "(", ",", " "], "resolveProvider": false },
        "hoverProvider": true,
        "inlayHintProvider": true,
        "documentSymbolProvider": true,
        "foldingRangeProvider": true,
        "definitionProvider": true,
        "referencesProvider": true,
        "documentLinkProvider": { "resolveProvider": false },
        "codeActionProvider": { "codeActionKinds": ["quickfix"] },
        "executeCommandProvider": { "commands": ["rastrum.preview", "rastrum.stopPreview", "rastrum.reveal", "rastrum.export", "rastrum.exportParts", "rastrum.profile", "rastrum.templates"] },
    });
    // `Connection::initialize` would wrap its argument in `capabilities`
    // again, so answer the initialize request by hand.
    let started = conn.initialize_start().and_then(|(id, init)| {
        conn.initialize_finish(id, initialize_result(caps))?;
        Ok(init)
    });
    let init = match started {
        Ok(p) => p,
        Err(e) => {
            eprintln!("rastrum lsp: {e}");
            return false;
        }
    };
    let mut settings = Settings::default();
    if let Some(o) = init.get("initializationOptions").filter(|o| !o.is_null()) {
        settings = serde_json::from_value(o.clone()).unwrap_or_default();
    }
    let hint_refresh = init.pointer("/capabilities/workspace/inlayHint/refreshSupport").and_then(Value::as_bool).unwrap_or(false);
    let mut server = Server { out: conn.sender.clone(), docs: HashMap::new(), settings, projects: HashMap::new(), dirty: vec![], deadline: None, preview: None, hint_refresh };
    eprintln!("rastrum lsp {} ready", env!("CARGO_PKG_VERSION"));
    let ok = server.main_loop(&conn.receiver, &conn);
    drop(server);
    ok
}

/// The answer to `initialize`: the server's capabilities and name.
fn initialize_result(caps: Value) -> Value {
    json!({ "capabilities": caps, "serverInfo": { "name": "rastrum", "version": env!("CARGO_PKG_VERSION") } })
}

impl Server {
    fn main_loop(&mut self, rx: &Receiver<Message>, conn: &Connection) -> bool {
        loop {
            let timeout = self.deadline.map(|d| d.saturating_duration_since(Instant::now())).unwrap_or(Duration::from_secs(3600));
            select! {
                recv(rx) -> msg => {
                    let Ok(msg) = msg else { return false };
                    match msg {
                        Message::Request(req) => {
                            if conn.handle_shutdown(&req).unwrap_or(true) {
                                return true;
                            }
                            let id = req.id.clone();
                            let resp = match self.handle(&req) {
                                Ok(v) => Response::new_ok(id, v),
                                Err(e) => Response::new_err(id, lsp_server::ErrorCode::RequestFailed as i32, e),
                            };
                            let _ = self.out.send(Message::Response(resp));
                        }
                        Message::Notification(n) => self.notification(n),
                        Message::Response(_) => {}
                    }
                }
                default(timeout) => {}
            }
            if self.deadline.is_some_and(|d| Instant::now() >= d) {
                self.deadline = None;
                self.check_dirty();
            }
        }
    }

    fn notification(&mut self, n: Notification) {
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let Ok(p) = serde_json::from_value::<lsp::DidOpenTextDocumentParams>(n.params) else { return };
                if let Ok(path) = p.text_document.uri.to_file_path() {
                    crate::overlay::set(&path, Some(p.text_document.text.clone()));
                }
                self.docs.insert(p.text_document.uri.clone(), Doc { text: p.text_document.text, version: p.text_document.version });
                self.mark(p.text_document.uri, Duration::ZERO);
            }
            "textDocument/didChange" => {
                let Ok(p) = serde_json::from_value::<lsp::DidChangeTextDocumentParams>(n.params) else { return };
                let uri = p.text_document.uri;
                let Some(doc) = self.docs.get_mut(&uri) else { return };
                for c in p.content_changes {
                    match c.range {
                        Some(r) => {
                            let (s, e) = (offset(&doc.text, r.start), offset(&doc.text, r.end));
                            doc.text.replace_range(s..e.max(s), &c.text);
                        }
                        None => doc.text = c.text,
                    }
                }
                doc.version = p.text_document.version;
                if let Ok(path) = uri.to_file_path() {
                    crate::overlay::set(&path, Some(doc.text.clone()));
                }
                let wait = Duration::from_millis(self.settings.debounce.unwrap_or(200));
                self.mark(uri, wait);
            }
            "textDocument/didSave" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidSaveTextDocumentParams>(n.params) {
                    self.mark(p.text_document.uri, Duration::ZERO);
                }
            }
            "textDocument/didClose" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidCloseTextDocumentParams>(n.params) {
                    if let Ok(path) = p.text_document.uri.to_file_path() {
                        crate::overlay::set(&path, None);
                    }
                    self.docs.remove(&p.text_document.uri);
                }
            }
            "workspace/didChangeConfiguration" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidChangeConfigurationParams>(n.params) {
                    let s = p.settings.get("rastrum").cloned().unwrap_or(p.settings);
                    if let Ok(s) = serde_json::from_value::<Settings>(s) {
                        self.settings = s;
                        if let Some(p) = &self.preview {
                            p.preview.set_sync_scroll(self.settings.preview.sync_scroll);
                        }
                        if self.hint_refresh {
                            request(&self.out, "workspace/inlayHint/refresh", Value::Null);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Check `uri` once `wait` has passed without another change.
    fn mark(&mut self, uri: Url, wait: Duration) {
        if !self.dirty.contains(&uri) {
            self.dirty.push(uri);
        }
        let at = Instant::now() + wait;
        self.deadline = Some(self.deadline.map_or(at, |d| d.max(at)).min(at.max(Instant::now())));
        if wait.is_zero() {
            self.deadline = Some(Instant::now());
        }
    }

    fn check_dirty(&mut self) {
        let dirty = std::mem::take(&mut self.dirty);
        let mut mains = vec![];
        for uri in dirty {
            let Ok(path) = uri.to_file_path() else { continue };
            if path.extension().is_some_and(|e| e == "typ") {
                continue;
            }
            let args = project_args(&path, &self.settings.compile_args);
            if let Some(main) = args.input.clone() {
                if !mains.iter().any(|(m, _): &(PathBuf, Args)| *m == main) {
                    mains.push((main, args));
                }
            }
        }
        for (main, args) in mains {
            self.analyze(&main, &args);
        }
        if self.hint_refresh {
            request(&self.out, "workspace/inlayHint/refresh", Value::Null);
        }
        // The preview compiles in its own thread.
        if let Some(p) = &self.preview {
            let _ = p.compile.send(p.args.clone());
        }
    }

    /// Check a project and publish its diagnostics.
    fn analyze(&mut self, main: &Path, args: &Args) {
        let Ok(project) = crate::Project::open(args) else { return };
        let mut opts = project.with_music_font(&crate::engrave_opts(args));
        // Every part and movement: the whole project's diagnostics and notes.
        (opts.part, opts.parts, opts.movements) = (None, None, None);
        let analysis = rastrum_core::analysis::analyze(&project.src, &|p: &str| project.load(p), &opts);
        let dir = project.dir();
        let mut by_file: HashMap<Url, Vec<Value>> = HashMap::new();
        for d in &analysis.diagnostics {
            let path = if d.file.is_empty() { main.to_path_buf() } else { dir.join(&d.file) };
            let Ok(uri) = Url::from_file_path(std::fs::canonicalize(&path).unwrap_or(path.clone())) else { continue };
            let text = self.text_of(&path);
            by_file.entry(uri.clone()).or_default().push(to_lsp_diagnostic(d, &text, &dir, main));
        }
        let old = self.projects.get(main).map(|p| p.published.clone()).unwrap_or_default();
        for uri in &old {
            by_file.entry(uri.clone()).or_default();
        }
        let published: Vec<Url> = by_file.iter().filter(|(_, v)| !v.is_empty()).map(|(u, _)| u.clone()).collect();
        for (uri, diagnostics) in by_file {
            let version = self.docs.get(&uri).map(|d| d.version);
            notify(&self.out, "textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": diagnostics, "version": version }));
        }
        self.projects.insert(main.to_path_buf(), Project { analysis: Arc::new(analysis), dir, main: main.to_path_buf(), published });
    }

    /// The text of a file: the open buffer, else the disk.
    fn text_of(&self, path: &Path) -> String {
        crate::overlay::read(path).unwrap_or_default()
    }

    /// The analysis events written in `path`, analyzing its project first if needed.
    fn events_of(&mut self, path: &Path) -> Vec<EventInfo> {
        let args = project_args(path, &self.settings.compile_args);
        let Some(main) = args.input.clone() else { return vec![] };
        if !self.projects.contains_key(&main) || self.dirty.iter().any(|u| u.to_file_path().ok().as_deref() == Some(path)) {
            self.dirty.retain(|u| u.to_file_path().ok().as_deref() != Some(path));
            self.analyze(&main, &args);
        }
        let Some(p) = self.projects.get(&main) else { return vec![] };
        let rel = relative(path, &p.main, &p.dir);
        p.analysis.events.iter().filter(|e| Some(&e.file) == rel.as_ref()).cloned().collect()
    }

    fn doc_text(&self, uri: &Url) -> Result<String, String> {
        match self.docs.get(uri) {
            Some(d) => Ok(d.text.clone()),
            None => uri.to_file_path().ok().and_then(|p| std::fs::read_to_string(p).ok()).ok_or_else(|| format!("unknown document {uri}")),
        }
    }

    fn handle(&mut self, req: &Request) -> Result<Value, String> {
        let p = req.params.clone();
        let uri_of = |p: &Value| -> Result<Url, String> {
            let u = p.pointer("/textDocument/uri").and_then(Value::as_str).ok_or("missing textDocument.uri")?;
            Url::parse(u).map_err(|e| e.to_string())
        };
        let pos_of = |p: &Value| -> Option<lsp::Position> { serde_json::from_value(p.get("position")?.clone()).ok() };
        match req.method.as_str() {
            "textDocument/completion" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                let at = offset(&text, pos_of(&p).unwrap_or_default());
                let mut items = rastrum_ide::complete(&text, at);
                // Part labels of the whole project, not only this file.
                if at > 0 && text[..at].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_').ends_with('@') {
                    let path = uri.to_file_path().map_err(|_| "not a file")?;
                    let _ = self.events_of(&path);
                    let args = project_args(&path, &self.settings.compile_args);
                    if let Some(pr) = args.input.and_then(|m| self.projects.get(&m)) {
                        let start = at - text[..at].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').count();
                        for e in pr.analysis.events.iter() {
                            if !items.iter().any(|i| i.label == e.part) {
                                items.push(rastrum_ide::Completion { label: e.part.clone(), kind: rastrum_ide::CompletionKind::Label, detail: "part".into(), doc: String::new(), insert: e.part.clone(), snippet: false, replace: start..at, filter: None });
                            }
                        }
                    }
                }
                Ok(json!({ "isIncomplete": false, "items": items.iter().map(|c| completion_item(c, &text)).collect::<Vec<_>>() }))
            }
            "textDocument/hover" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                let at = offset(&text, pos_of(&p).unwrap_or_default());
                let events = uri.to_file_path().map(|path| self.events_of(&path)).unwrap_or_default();
                Ok(match rastrum_ide::hover(&text, at, &events) {
                    Some((md, r)) => json!({ "contents": { "kind": "markdown", "value": md }, "range": range(&text, r.start, r.end) }),
                    None => Value::Null,
                })
            }
            "textDocument/inlayHint" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                let r: lsp::Range = serde_json::from_value(p.get("range").cloned().unwrap_or_default()).unwrap_or_default();
                let events = uri.to_file_path().map(|path| self.events_of(&path)).unwrap_or_default();
                let hints = rastrum_ide::inlay_hints(&text, &events, &self.settings.inlay_hints, offset(&text, r.start)..offset(&text, r.end));
                Ok(Value::Array(
                    hints
                        .iter()
                        .map(|h| {
                            json!({
                                "position": position(&text, h.offset),
                                "label": h.label,
                                "kind": if h.kind == rastrum_ide::HintKind::BarNumber { 2 } else { 1 },
                                "tooltip": h.tooltip,
                                "paddingLeft": h.pad_left,
                                "paddingRight": h.pad_right,
                            })
                        })
                        .collect(),
                ))
            }
            "textDocument/documentSymbol" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                Ok(Value::Array(symbols(&text, &rastrum_ide::outline(&text))))
            }
            "textDocument/foldingRange" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                let mut out = vec![];
                folds(&text, &rastrum_ide::outline(&text), &mut out);
                Ok(Value::Array(out))
            }
            "textDocument/definition" | "textDocument/references" => {
                let uri = uri_of(&p)?;
                let path = uri.to_file_path().map_err(|_| "not a file")?;
                let (paths, texts) = self.project_files(&path);
                let current = paths.iter().position(|q| same_file(q, &path)).unwrap_or(0);
                let at = offset(&texts[current], pos_of(&p).unwrap_or_default());
                let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
                let locs = if req.method == "textDocument/definition" {
                    rastrum_ide::nav::definition(&refs, current, at).into_iter().collect()
                } else {
                    rastrum_ide::nav::references(&refs, current, at)
                };
                Ok(Value::Array(
                    locs.into_iter()
                        .filter_map(|l| {
                            let u = Url::from_file_path(&paths[l.file]).ok()?;
                            Some(json!({ "uri": u, "range": range(&texts[l.file], l.range.start, l.range.end) }))
                        })
                        .collect(),
                ))
            }
            "textDocument/documentLink" => {
                let uri = uri_of(&p)?;
                let text = self.doc_text(&uri)?;
                let dir = uri.to_file_path().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
                Ok(Value::Array(
                    rastrum_ide::nav::includes(&text)
                        .into_iter()
                        .filter_map(|(r, file)| {
                            let target = Url::from_file_path(dir.join(&file)).ok()?;
                            Some(json!({ "range": range(&text, r.start, r.end), "target": target }))
                        })
                        .collect(),
                ))
            }
            "textDocument/codeAction" => {
                let uri = uri_of(&p)?;
                let diags: Vec<lsp::Diagnostic> = serde_json::from_value(p.pointer("/context/diagnostics").cloned().unwrap_or_default()).unwrap_or_default();
                let mut actions = vec![];
                for d in diags {
                    let Some(fixes) = d.data.as_ref().and_then(|v| v.as_array()) else { continue };
                    for (i, f) in fixes.iter().enumerate() {
                        let (Some(title), Some(r), Some(new_text)) = (f.get("title").and_then(Value::as_str), f.get("range"), f.get("newText").and_then(Value::as_str)) else { continue };
                        actions.push(json!({
                            "title": title,
                            "kind": "quickfix",
                            "diagnostics": [d],
                            "isPreferred": i == 0,
                            "edit": { "changes": { uri.as_str(): [{ "range": r, "newText": new_text }] } },
                        }));
                    }
                }
                Ok(Value::Array(actions))
            }
            "workspace/executeCommand" => {
                let cmd = p.get("command").and_then(Value::as_str).unwrap_or_default().to_string();
                let a = p.get("arguments").and_then(Value::as_array).cloned().unwrap_or_default();
                self.command(&cmd, &a)
            }
            _ => Err(format!("unsupported request {}", req.method)),
        }
    }

    /// The main file and every file it includes, with their text.
    fn project_files(&self, path: &Path) -> (Vec<PathBuf>, Vec<String>) {
        let args = project_args(path, &self.settings.compile_args);
        let main = args.input.unwrap_or_else(|| path.to_path_buf());
        let mut paths = vec![path.to_path_buf()];
        let mut queue = vec![main.clone()];
        while let Some(f) = queue.pop() {
            if !paths.iter().any(|p| same_file(p, &f)) {
                paths.push(f.clone());
            }
            let text = self.text_of(&f);
            let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
            for (_, inc) in rastrum_ide::nav::includes(&text) {
                let p = dir.join(inc);
                if !paths.iter().any(|q| same_file(q, &p)) && paths.len() < 500 {
                    paths.push(p.clone());
                    queue.push(p);
                }
            }
        }
        let texts = paths.iter().map(|p| self.text_of(p)).collect();
        (paths, texts)
    }

    fn command(&mut self, cmd: &str, a: &[Value]) -> Result<Value, String> {
        let uri = a.first().and_then(Value::as_str).and_then(|u| Url::parse(u).ok());
        let path = || uri.as_ref().and_then(|u| u.to_file_path().ok()).ok_or_else(|| "the command needs the document's URI".to_string());
        match cmd {
            "rastrum.preview" => {
                let path = path()?;
                let mut args = project_args(&path, &self.settings.compile_args);
                args.cmd = "preview".into();
                let main = args.input.clone().ok_or("no input")?;
                let title = main.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                if let Some(p) = &mut self.preview {
                    if p.main != main || p.args.parts != args.parts {
                        p.main = main.clone();
                        p.args = args.clone();
                        p.preview.set_title(&title);
                    }
                    let _ = p.compile.send(args);
                    return Ok(json!({ "url": p.preview.url, "port": p.preview.port }));
                }
                let out = self.out.clone();
                let on_jump: crate::preview::JumpHandler = Arc::new(move |j, click| {
                    let Ok(uri) = Url::from_file_path(&j.path) else { return };
                    let text = crate::overlay::read(&j.path).unwrap_or_default();
                    let sel = range(&text, j.start, if click { j.end } else { j.start });
                    request(&out, "window/showDocument", json!({ "uri": uri, "takeFocus": click, "selection": sel }));
                });
                let preview = Preview::start(self.settings.preview.port, &title, Some(on_jump))?;
                preview.set_sync_scroll(self.settings.preview.sync_scroll);
                let (tx, rx) = crossbeam_channel::unbounded::<Args>();
                let pv = preview.clone();
                std::thread::spawn(move || {
                    while let Ok(mut args) = rx.recv() {
                        // Only the latest request matters.
                        while let Ok(a) = rx.try_recv() {
                            args = a;
                        }
                        let start = Instant::now();
                        let (result, map) = crate::watch::compile_for_preview(&args);
                        pv.update(result, map, start.elapsed().as_secs_f64() * 1000.0);
                        rastrum_core::incremental::evict(crate::watch::MAX_AGE);
                    }
                });
                let _ = tx.send(args.clone());
                if self.settings.preview.open_browser {
                    crate::preview::open_browser(&preview.url);
                }
                let url = preview.url.clone();
                let port = preview.port;
                self.preview = Some(PreviewHandle { preview, main, compile: tx, args });
                Ok(json!({ "url": url, "port": port }))
            }
            "rastrum.stopPreview" => {
                // The server thread stays (its port is the client's); it stops showing updates.
                self.preview = None;
                Ok(Value::Null)
            }
            "rastrum.reveal" => {
                let path = path()?;
                let pos: lsp::Position = serde_json::from_value(a.get(1).cloned().unwrap_or_default()).unwrap_or_default();
                let text = self.text_of(&path);
                let Some(p) = &self.preview else { return Ok(json!(false)) };
                Ok(json!(p.preview.reveal(&path, offset(&text, pos))))
            }
            "rastrum.export" => {
                let path = path()?;
                let fmt = a.get(1).and_then(Value::as_str).unwrap_or("pdf").to_string();
                let mut args = project_args(&path, &self.settings.compile_args);
                let input = args.input.clone().ok_or("no input")?;
                let out = args.output.clone().map(|o| o.with_extension(&fmt)).unwrap_or_else(|| input.with_extension(&fmt));
                args.format = Some(fmt.clone());
                args.output = Some(out.clone());
                let doc = crate::document(&args).map_err(|e| crate::watch::strip_ansi(e.strip_prefix(crate::RENDERED).unwrap_or(&e)))?;
                doc.export(&out, &fmt, args.ppi)?;
                Ok(json!({ "path": out }))
            }
            "rastrum.exportParts" => {
                let path = path()?;
                let mut args = project_args(&path, &self.settings.compile_args);
                args.cmd = "build".into();
                args.parts.clear();
                crate::build(&args).map_err(|e| crate::watch::strip_ansi(e.strip_prefix(crate::RENDERED).unwrap_or(&e)))?;
                let input = args.input.ok_or("no input")?;
                Ok(json!({ "path": input.with_extension("parts") }))
            }
            "rastrum.profile" => {
                let path = path()?;
                let args = project_args(&path, &self.settings.compile_args);
                Ok(json!({ "markdown": crate::profile::report(&args)? }))
            }
            "rastrum.templates" => Ok(serde_json::to_value(rastrum_ide::templates::TEMPLATES).unwrap_or_default()),
            other => Err(format!("unknown command {other}")),
        }
    }
}

/// The compile arguments for a file: its project's main file (from
/// rastrum.toml, or a file nearby that includes it), and for an included
/// file the part and movement it holds.
fn project_args(path: &Path, extra: &[String]) -> Args {
    let argv = ["compile".to_string(), path.display().to_string()].into_iter().chain(extra.iter().cloned());
    let a = crate::parse_args(argv).unwrap_or_default();
    let mut a = crate::in_project(a.clone()).unwrap_or(a);
    if a.input.as_deref().is_some_and(|i| same_file(i, path)) {
        if let Some((main, owner)) = includer(path) {
            a.input = Some(main);
            if let (Some(p), true) = (owner.part, a.parts.is_empty()) {
                a.parts.push(p);
            }
            if let Some(m) = owner.movement {
                a.movements = vec![(m + 1).to_string()];
            }
        }
    }
    a
}

/// A `.ras` file near `path` (same folder or up to two above) that includes
/// it, and where in it the file is.
fn includer(path: &Path) -> Option<(PathBuf, rastrum_core::ast::FileOwner)> {
    let path = std::fs::canonicalize(path).ok()?;
    for dir in path.ancestors().skip(1).take(3) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten().take(200) {
            let cand = e.path();
            if cand.extension().map_or(true, |x| x != "ras") || cand == path {
                continue;
            }
            let Ok(src) = crate::overlay::read(&cand) else { continue };
            if !src.contains("#include") {
                continue;
            }
            let Ok(rel) = path.strip_prefix(dir) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let load = |p: &str| crate::overlay::read(&dir.join(p)).map_err(|e| e.to_string());
            if rastrum_core::project_files(&src, &load).iter().any(|f| *f == rel) {
                let owner = rastrum_core::file_owner(&src, &load, &rel).unwrap_or(rastrum_core::ast::FileOwner { file: rel, movement: None, part: None });
                return Some((cand, owner));
            }
        }
    }
    None
}

fn same_file(a: &Path, b: &Path) -> bool {
    let c = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    c(a) == c(b)
}

/// `path` as the analysis names files: "" for the main file.
fn relative(path: &Path, main: &Path, dir: &Path) -> Option<String> {
    if same_file(path, main) {
        return Some(String::new());
    }
    let c = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    Some(c(path).strip_prefix(c(dir)).ok()?.to_string_lossy().replace('\\', "/"))
}

fn to_lsp_diagnostic(d: &rastrum_core::Diagnostic, text: &str, dir: &Path, main: &Path) -> Value {
    let mut message = d.message.clone();
    if !d.label.is_empty() {
        message.push_str(&format!(": {}", d.label));
    }
    for n in &d.notes {
        message.push_str(&format!("\nnote: {n}"));
    }
    for h in &d.help {
        message.push_str(&format!("\nhelp: {h}"));
    }
    let (start, end) = if d.line == 0 { (0, 0) } else { (d.start, d.end.max(d.start)) };
    let related: Vec<Value> = d
        .labels
        .iter()
        .filter_map(|l| {
            let p = if l.file.is_empty() { main.to_path_buf() } else { dir.join(&l.file) };
            let t = crate::overlay::read(&p).ok()?;
            Some(json!({ "location": { "uri": Url::from_file_path(&p).ok()?, "range": range(&t, l.start, l.end) }, "message": l.message }))
        })
        .collect();
    let fixes: Vec<Value> = d.suggestions.iter().filter(|s| s.file == d.file).map(|s| json!({ "title": format!("{} (`{}`)", s.message, s.replacement.trim()), "range": range(text, s.start, s.end), "newText": s.replacement })).collect();
    let mut v = json!({
        "range": range(text, start, end),
        "severity": if d.is_error() { 1 } else { 2 },
        "source": "rastrum",
        "message": message,
    });
    if !d.code.is_empty() {
        v["code"] = json!(d.code);
    }
    if !related.is_empty() {
        v["relatedInformation"] = json!(related);
    }
    if !fixes.is_empty() {
        v["data"] = json!(fixes);
    }
    v
}

fn completion_item(c: &rastrum_ide::Completion, text: &str) -> Value {
    use rastrum_ide::CompletionKind as K;
    // LSP CompletionItemKind numbers.
    let kind = match c.kind {
        K::Command => 3,      // Function
        K::Structure => 22,   // Struct
        K::Argument => 5,     // Field
        K::Value => 12,       // Value
        K::Setting => 10,     // Property
        K::Element => 7,      // Class
        K::Instrument => 20,  // EnumMember
        K::Variable => 6,     // Variable
        K::Label => 18,       // Reference
        K::Dynamic => 21,     // Constant
        K::Template => 15,    // Snippet
    };
    let mut v = json!({
        "label": c.label,
        "kind": kind,
        "detail": c.detail,
        "textEdit": { "range": range(text, c.replace.start, c.replace.end), "newText": c.insert },
        "insertTextFormat": if c.snippet { 2 } else { 1 },
    });
    if !c.doc.is_empty() {
        v["documentation"] = json!({ "kind": "markdown", "value": c.doc });
    }
    if let Some(f) = &c.filter {
        v["filterText"] = json!(f);
    }
    v
}

fn symbols(text: &str, nodes: &[rastrum_ide::Node]) -> Vec<Value> {
    let mut out = vec![];
    for n in nodes {
        let children = symbols(text, &n.children);
        if !rastrum_ide::syntax::STRUCTURE.contains(&n.name.as_str()) {
            out.extend(children);
            continue;
        }
        // LSP SymbolKind numbers.
        let kind = match n.name.as_str() {
            "movement" => 2, // Module
            "part" => 5,     // Class
            "staff" | "voices" | "divisi" => 8, // Field
            "let" => 13,     // Variable
            "include" => 1,  // File
            _ => 3,          // Namespace
        };
        let name = if n.detail.is_empty() { format!("#{}", n.name) } else { format!("#{} {}", n.name, n.detail) };
        let sel = if n.detail_range.is_empty() { n.name_range.clone() } else { n.detail_range.clone() };
        out.push(json!({
            "name": name,
            "kind": kind,
            "range": range(text, n.range.start, n.range.end),
            "selectionRange": range(text, sel.start, sel.end),
            "children": children,
        }));
    }
    out
}

fn folds(text: &str, nodes: &[rastrum_ide::Node], out: &mut Vec<Value>) {
    for n in nodes {
        for b in &n.bodies {
            let (s, e) = (position(text, b.start), position(text, b.end));
            if e.line > s.line {
                out.push(json!({ "startLine": s.line, "endLine": e.line.saturating_sub(1).max(s.line) }));
            }
        }
        folds(text, &n.children, out);
    }
}

/// The LSP position (UTF-16) of a byte offset.
pub fn position(text: &str, offset: usize) -> lsp::Position {
    let offset = offset.min(text.len());
    let mut off = offset;
    while !text.is_char_boundary(off) {
        off -= 1;
    }
    let line_start = text[..off].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..line_start].matches('\n').count() as u32;
    let character = text[line_start..off].encode_utf16().count() as u32;
    lsp::Position { line, character }
}

/// The byte offset of an LSP position (UTF-16).
pub fn offset(text: &str, pos: lsp::Position) -> usize {
    let mut line_start = 0;
    for _ in 0..pos.line {
        match text[line_start..].find('\n') {
            Some(i) => line_start += i + 1,
            None => return text.len(),
        }
    }
    let line_end = text[line_start..].find('\n').map_or(text.len(), |i| line_start + i);
    let mut units = 0u32;
    for (i, ch) in text[line_start..line_end].char_indices() {
        if units >= pos.character {
            return line_start + i;
        }
        units += ch.len_utf16() as u32;
    }
    line_end
}

fn range(text: &str, start: usize, end: usize) -> Value {
    json!({ "start": position(text, start), "end": position(text, end) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_sees_the_capabilities_and_gets_completions_and_diagnostics() {
        let dir = std::env::temp_dir().join(format!("rastrum-lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("song.ras");
        std::fs::write(&file, "").unwrap();
        let uri = Url::from_file_path(&file).unwrap();
        let (server, client) = Connection::memory();
        let t = std::thread::spawn(move || serve(server));
        let send = |m: Message| client.sender.send(m).unwrap();
        let recv = || client.receiver.recv_timeout(Duration::from_secs(30)).expect("an answer");
        send(Message::Request(Request { id: 1.into(), method: "initialize".into(), params: json!({ "capabilities": {} }) }));
        let Message::Response(r) = recv() else { panic!("not a response") };
        let caps = &r.result.unwrap()["capabilities"];
        // Not wrapped twice: the client must find these at the top.
        assert_eq!(caps["textDocumentSync"]["openClose"], true);
        assert!(caps["completionProvider"].is_object());
        send(Message::Notification(Notification { method: "initialized".into(), params: json!({}) }));
        let text = "#part(flute)[ c4 d e #nosuch f ]";
        send(Message::Notification(Notification {
            method: "textDocument/didOpen".into(),
            params: json!({ "textDocument": { "uri": uri, "languageId": "rastrum", "version": 1, "text": text } }),
        }));
        let diagnostics = loop {
            if let Message::Notification(n) = recv() {
                if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == json!(uri) {
                    break n.params["diagnostics"].as_array().unwrap().len();
                }
            }
        };
        assert!(diagnostics > 0, "the unknown command is reported");
        send(Message::Request(Request {
            id: 2.into(),
            method: "textDocument/completion".into(),
            params: json!({ "textDocument": { "uri": uri }, "position": { "line": 0, "character": 3 } }),
        }));
        let items = loop {
            if let Message::Response(r) = recv() {
                break r.result.unwrap();
            }
        };
        assert!(items.to_string().contains("#part"), "{items}");
        send(Message::Request(Request { id: 3.into(), method: "shutdown".into(), params: Value::Null }));
        send(Message::Notification(Notification { method: "exit".into(), params: Value::Null }));
        assert!(t.join().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn positions_count_utf16() {
        let t = "a♯𝄞b\nxy";
        let p = position(t, t.find('b').unwrap());
        assert_eq!((p.line, p.character), (0, 4));
        assert_eq!(offset(t, p), t.find('b').unwrap());
        assert_eq!(offset(t, lsp::Position { line: 1, character: 1 }), t.find('y').unwrap());
        assert_eq!(offset(t, lsp::Position { line: 5, character: 0 }), t.len());
    }
}
