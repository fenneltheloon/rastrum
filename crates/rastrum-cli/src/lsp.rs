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
//! A file is compiled as the command line compiles it: with the main file,
//! fonts and output folder of the nearest `rastrum.toml`, which the client is
//! asked to watch. A project pinned to another version is served by that
//! version's own language server, which this one runs (see `lsp_versions`).
//!
//! Commands (`workspace/executeCommand`), each taking the document's URI
//! first:
//!
//! | Command | Arguments | Result |
//! |---|---|---|
//! | `rastrum.preview` | uri | `{ url }`: starts (or retargets) the preview |
//! | `rastrum.stopPreview` | | |
//! | `rastrum.reveal` | uri, position | highlights the note at the position in the preview |
//! | `rastrum.export` | uri, format (`pdf`, `svg`, `png`, `musicxml`, `mxl`, `mid`) | `{ path }`; for MusicXML and MIDI also `paths`, a file for each movement |
//! | `rastrum.import` | uri of a MusicXML or MIDI file | `{ path, notes }`: the new score beside it, and what of the file it does not have |
//! | `rastrum.exportParts` | uri | `{ path }`: the full score and every part score |
//! | `rastrum.profile` | uri | `{ markdown }` |
//! | `rastrum.templates` | | the score templates |
//! | `rastrum.ensemble` | shorthand such as `2.2.2.2 - 4.2.3.1 - timp - str` | `{ source, notes }`: a score for these players |

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{select, Receiver, Sender};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types as lsp;
use lsp_types::Url;
use rastrum_core::analysis::EventInfo;
use rastrum_ide::HintConfig;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::preview::Preview;
use crate::lsp_versions::{Event, Versions};
use crate::project::{canonical, layout_args, preview_args, project_args, project_files, same_file, Checked};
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
    /// When to check, and update the preview.
    update_on: UpdateOn,
    /// How long to wait after a keystroke before checking, in ms.
    debounce: Option<u64>,
}

/// When the diagnostics, the hints and the preview update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum UpdateOn {
    /// At a pause in typing.
    #[default]
    Type,
    /// When the user saves; not when the editor saves by itself.
    Save,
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
    checked: Checked,
    /// Files that got diagnostics, to clear them when they have none.
    published: Vec<Url>,
}

struct PreviewHandle {
    preview: Preview,
    /// The file it was opened on, and the main file of its project.
    path: PathBuf,
    main: PathBuf,
    /// The layout of the project that it shows, if not the file.
    layout: Option<String>,
    compile: Sender<Args>,
}

impl PreviewHandle {
    /// Compile the preview again, on its own thread.
    fn compile(&mut self, args: Args) {
        if let Some(main) = args.input.as_ref().filter(|m| **m != self.main) {
            self.main = main.clone();
            self.preview.set_title(&file_name(main));
        }
        let _ = self.compile.send(args);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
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
    /// The main file each document was last checked in.
    mains: HashMap<Url, PathBuf>,
    /// The `rastrum.toml` files with an error shown in them.
    bad_configs: HashSet<PathBuf>,
    /// Documents the editor is saving by itself.
    auto_saves: HashSet<Url>,
    /// The servers of the versions that projects are pinned to.
    versions: Versions,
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
        "textDocumentSync": { "openClose": true, "change": 1, "willSave": true, "save": { "includeText": false } },
        "completionProvider": { "triggerCharacters": ["#", "@", "-", "(", ",", " ", "`"], "resolveProvider": false },
        "hoverProvider": true,
        "inlayHintProvider": true,
        "documentSymbolProvider": true,
        "foldingRangeProvider": true,
        "definitionProvider": true,
        "referencesProvider": true,
        "documentLinkProvider": { "resolveProvider": false },
        "codeActionProvider": { "codeActionKinds": ["quickfix"] },
        "executeCommandProvider": { "commands": ["rastrum.preview", "rastrum.stopPreview", "rastrum.reveal", "rastrum.export", "rastrum.exportParts", "rastrum.layouts", "rastrum.import", "rastrum.profile", "rastrum.templates", "rastrum.ensemble"] },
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
    let mut server = Server { out: conn.sender.clone(), docs: HashMap::new(), settings, projects: HashMap::new(), dirty: vec![], deadline: None, preview: None, hint_refresh, mains: HashMap::new(), bad_configs: HashSet::new(), auto_saves: HashSet::new(), versions: Versions::new(conn.sender.clone(), &init) };
    server.versions.any_version = server.any_version();
    if init.pointer("/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration").and_then(Value::as_bool).unwrap_or(false) {
        let watchers = json!([{ "globPattern": "**/rastrum.toml" }, { "globPattern": "**/*.ras" }]);
        let registration = json!({ "id": "rastrum-files", "method": "workspace/didChangeWatchedFiles", "registerOptions": { "watchers": watchers } });
        request(&server.out, "client/registerCapability", json!({ "registrations": [registration] }));
    }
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
                            let Some(req) = self.versions.request(req) else { continue };
                            let id = req.id.clone();
                            let resp = match self.handle(&req) {
                                Ok(v) => Response::new_ok(id, v),
                                Err(e) => Response::new_err(id, lsp_server::ErrorCode::RequestFailed as i32, e),
                            };
                            let _ = self.out.send(Message::Response(resp));
                        }
                        Message::Notification(n) => {
                            self.versions.notification(&n);
                            self.notification(n);
                        }
                        Message::Response(r) => self.versions.response(r),
                    }
                }
                recv(self.versions.events) -> event => {
                    if let Ok(event) = event {
                        self.version_event(event);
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
                if let Ok(path) = p.text_document.uri.to_file_path() {
                    self.versions.place(&p.text_document.uri, &path, p.text_document.version, &p.text_document.text);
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
                if self.settings.update_on == UpdateOn::Type {
                    self.mark(uri, self.debounce());
                }
            }
            // Comes before every save, with the reason for it.
            "textDocument/willSave" => {
                if let Ok(p) = serde_json::from_value::<lsp::WillSaveTextDocumentParams>(n.params) {
                    if p.reason == lsp::TextDocumentSaveReason::MANUAL {
                        self.auto_saves.remove(&p.text_document.uri);
                    } else {
                        self.auto_saves.insert(p.text_document.uri);
                    }
                }
            }
            "textDocument/didSave" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidSaveTextDocumentParams>(n.params) {
                    // Auto save never checks: typing already did, or the
                    // user asked to wait until they save.
                    // (For a client that does not say when rastrum.toml changes.)
                    self.sort_documents();
                    if self.auto_saves.remove(&p.text_document.uri) {
                        return;
                    }
                    self.mark(p.text_document.uri, Duration::ZERO);
                }
            }
            "textDocument/didClose" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidCloseTextDocumentParams>(n.params) {
                    if let Ok(path) = p.text_document.uri.to_file_path() {
                        crate::overlay::set(&path, None);
                    }
                    self.docs.remove(&p.text_document.uri);
                    self.versions.closed(&p.text_document.uri);
                    self.mains.remove(&p.text_document.uri);
                    self.auto_saves.remove(&p.text_document.uri);
                }
            }
            "workspace/didChangeWatchedFiles" => {
                let Ok(p) = serde_json::from_value::<lsp::DidChangeWatchedFilesParams>(n.params) else { return };
                for change in p.changes {
                    if let Ok(path) = change.uri.to_file_path() {
                        self.changed_on_disk(&path);
                    }
                }
            }
            "workspace/didChangeConfiguration" => {
                if let Ok(p) = serde_json::from_value::<lsp::DidChangeConfigurationParams>(n.params) {
                    let s = p.settings.get("rastrum").cloned().unwrap_or(p.settings);
                    if let Ok(s) = serde_json::from_value::<Settings>(s) {
                        let recheck = s.compile_args != self.settings.compile_args || s.update_on != self.settings.update_on;
                        self.settings = s;
                        self.versions.any_version = self.any_version();
                        self.sort_documents();
                        if recheck {
                            for uri in self.docs.keys().cloned().collect::<Vec<_>>() {
                                self.mark(uri, Duration::ZERO);
                            }
                        }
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

    /// Something happened to another version's server.
    fn version_event(&mut self, event: Event) {
        let Some(pin) = self.versions.event(event) else { return };
        // It cannot serve its documents: this version does, and says so in
        // their rastrum.toml.
        for uri in self.versions.documents(&pin) {
            self.mark(uri, Duration::ZERO);
        }
    }

    /// Whether the user's options say to serve every project with this version.
    fn any_version(&self) -> bool {
        self.settings.compile_args.iter().any(|a| a == "--any-version")
    }

    /// A `rastrum.toml` may ask for another version than before: have the
    /// open documents served by the right one.
    fn sort_documents(&mut self) {
        for uri in self.docs.keys().cloned().collect::<Vec<_>>() {
            let Ok(path) = uri.to_file_path() else { continue };
            let doc = &self.docs[&uri];
            if !self.versions.place(&uri, &path, doc.version, &doc.text) {
                continue;
            }
            // Its last server's diagnostics are not true any more.
            if let Some(main) = self.mains.remove(&uri) {
                if !self.mains.values().any(|m| *m == main) {
                    self.forget(&main);
                }
            }
            if let Some(config) = path.parent().and_then(crate::config_file) {
                self.bad_configs.remove(&config);
                if let Ok(uri) = Url::from_file_path(config) {
                    notify(&self.out, "textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": [] }));
                }
            }
            self.mark(uri, Duration::ZERO);
        }
    }

    fn debounce(&self) -> Duration {
        Duration::from_millis(self.settings.debounce.unwrap_or(200))
    }

    /// A `rastrum.toml` or a score was written, created or deleted: check the
    /// open documents it may affect.
    fn changed_on_disk(&mut self, path: &Path) {
        let path = canonical(path);
        let is_config = path.file_name().is_some_and(|n| n == "rastrum.toml");
        if is_config {
            self.versions.try_again();
            self.sort_documents();
        }
        let open: Vec<(Url, PathBuf)> = self.docs.keys().filter_map(|u| Some((u.clone(), canonical(&u.to_file_path().ok()?)))).collect();
        // What is open is compiled from the editor, not the disk.
        if !is_config && open.iter().any(|(_, p)| *p == path) {
            return;
        }
        if is_config && !path.is_file() {
            self.check_config(&path);
        }
        let Some(changed_dir) = path.parent() else { return };
        for (uri, doc) in open {
            let affected = if is_config {
                doc.starts_with(changed_dir)
            } else {
                self.mains.get(&uri).and_then(|m| canonical(m).parent().map(|d| changed_dir.starts_with(d))).unwrap_or(false)
            };
            if affected {
                self.mark(uri, self.debounce());
            }
        }
    }

    /// Check `uri` once `wait` has passed without another change.
    fn mark(&mut self, uri: Url, wait: Duration) {
        if self.versions.serves(&uri) {
            return;
        }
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
        let mut configs = HashSet::new();
        for uri in dirty {
            let Ok(path) = uri.to_file_path() else { continue };
            if path.extension().is_some_and(|e| e == "typ") {
                continue;
            }
            if let Some(config) = path.parent().and_then(crate::config_file) {
                if configs.insert(config.clone()) {
                    self.check_config(&config);
                }
            }
            let args = project_args(&path, &self.settings.compile_args);
            if let Some(main) = args.input.clone() {
                if self.docs.contains_key(&uri) {
                    let before = self.mains.insert(uri, main.clone());
                    if let Some(old) = before.filter(|old| *old != main && !self.mains.values().any(|m| m == old)) {
                        self.forget(&old);
                    }
                }
                if !mains.iter().any(|(m, _): &(PathBuf, Args)| *m == main) {
                    mains.push((main, args));
                }
            }
        }
        for (main, args) in &mains {
            self.analyze(main, args);
        }
        if self.hint_refresh {
            request(&self.out, "workspace/inlayHint/refresh", Value::Null);
        }
        // The preview compiles in its own thread.
        let compile_args = &self.settings.compile_args;
        if let Some(p) = &mut self.preview {
            // Asked again each time: rastrum.toml may have changed.
            let args = preview_args(&p.path, p.layout.as_deref(), compile_args);
            let typst = p.path.extension().is_some_and(|e| e == "typ");
            if typst || args.input.as_ref().is_some_and(|m| mains.iter().any(|(main, _)| main == m)) {
                p.compile(args);
            }
        }
    }

    /// Show what is wrong with a `rastrum.toml` in it, or that nothing is
    /// any more.
    fn check_config(&mut self, config: &Path) {
        // Deleted: nothing is wrong with it.
        let text = std::fs::read_to_string(config).unwrap_or_default();
        let mut problem = crate::config_problem(&text, config.parent().unwrap_or(Path::new(".")));
        let failed = crate::versions::pin_in(&text).and_then(|pin| Some((self.versions.why_not(&pin)?, pin)));
        if let (Some((message, _)), Some((why, pin))) = (&mut problem, failed) {
            *message = crate::versions::cannot_get(&pin, &why);
        }
        if problem.is_some() {
            self.bad_configs.insert(config.to_path_buf());
        } else if !self.bad_configs.remove(config) {
            return;
        }
        let Ok(uri) = Url::from_file_path(config) else { return };
        let diagnostics: Vec<Value> = problem.into_iter().map(|(message, at)| json!({ "range": range(&text, at.start, at.end), "severity": 1, "source": "rastrum", "message": message })).collect();
        notify(&self.out, "textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": diagnostics }));
    }

    /// Drop a project no open document belongs to any more, and its
    /// diagnostics.
    fn forget(&mut self, main: &Path) {
        let Some(project) = self.projects.remove(main) else { return };
        for uri in project.published {
            notify(&self.out, "textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": [] }));
        }
    }

    /// Check a project and publish its diagnostics.
    fn analyze(&mut self, main: &Path, args: &Args) {
        let Some(checked) = crate::project::check(args) else { return };
        let dir = checked.dir.clone();
        let mut by_file: HashMap<Url, Vec<Value>> = HashMap::new();
        for d in &checked.analysis.diagnostics {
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
        self.projects.insert(main.to_path_buf(), Project { checked, published });
    }

    /// The text of a file: the open buffer, else the disk.
    fn text_of(&self, path: &Path) -> String {
        crate::overlay::read(path).unwrap_or_default()
    }

    /// The analysis events written in `path`, analyzing its project first if
    /// needed. The last analysis will do when the client can be told to ask
    /// again after the next one, and between saves with `updateOn: save`: its
    /// events move with the text, and those in rewritten text are left out.
    fn events_of(&mut self, path: &Path) -> Vec<EventInfo> {
        let args = project_args(path, &self.settings.compile_args);
        let Some(main) = args.input.clone() else { return vec![] };
        let can_wait = self.hint_refresh || self.settings.update_on == UpdateOn::Save;
        if !self.projects.contains_key(&main) || !can_wait && self.dirty.iter().any(|u| u.to_file_path().ok().as_deref() == Some(path)) {
            self.dirty.retain(|u| u.to_file_path().ok().as_deref() != Some(path));
            self.analyze(&main, &args);
        }
        let Some(p) = self.projects.get(&main) else { return vec![] };
        p.checked.events_in(path)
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
                        for e in pr.checked.analysis.events.iter() {
                            if !items.iter().any(|i| i.label == e.part) {
                                items.push(rastrum_ide::Completion { label: e.part.clone(), kind: rastrum_ide::CompletionKind::Label, detail: "part".into(), doc: String::new(), insert: e.part.clone(), snippet: false, replace: start..at, filter: None });
                            }
                        }
                    }
                }
                Ok(json!({ "isIncomplete": false, "items": items.iter().enumerate().map(|(i, c)| completion_item(c, i, &text)).collect::<Vec<_>>() }))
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
                let (paths, texts) = project_files(&path, &self.settings.compile_args);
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

    fn command(&mut self, cmd: &str, a: &[Value]) -> Result<Value, String> {
        let uri = a.first().and_then(Value::as_str).and_then(|u| Url::parse(u).ok());
        let path = || uri.as_ref().and_then(|u| u.to_file_path().ok()).ok_or_else(|| "the command needs the document's URI".to_string());
        match cmd {
            "rastrum.preview" => {
                let path = path()?;
                let layout = a.get(1).and_then(Value::as_str).map(str::to_string);
                if let Some(l) = &layout {
                    layout_args(&path, l, &self.settings.compile_args)?;
                }
                let args = preview_args(&path, layout.as_deref(), &self.settings.compile_args);
                let main = args.input.clone().ok_or("no input")?;
                let title = file_name(&main);
                if let Some(p) = &mut self.preview {
                    p.path = path;
                    p.layout = layout;
                    p.compile(args);
                    return Ok(json!({ "url": p.preview.url, "port": p.preview.port }));
                }
                let out = self.out.clone();
                let on_jump: crate::preview::JumpHandler = Arc::new(move |j, click| {
                    let Ok(uri) = Url::from_file_path(&j.path) else { return };
                    let text = crate::overlay::read(&j.path).unwrap_or_default();
                    let sel = range(&text, j.start, if click { j.end } else { j.start });
                    request(&out, "window/showDocument", json!({ "uri": uri, "takeFocus": click, "selection": sel }));
                });
                // Another version's server may have the port already.
                let preview = Preview::start(self.settings.preview.port, &title, Some(on_jump.clone())).or_else(|_| Preview::start(0, &title, Some(on_jump)))?;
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
                        crate::fonts::configure_project(args.font_config());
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
                self.preview = Some(PreviewHandle { preview, path, main, layout, compile: tx });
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
                let args = match a.get(2).and_then(Value::as_str) {
                    Some(layout) => {
                        let mut args = layout_args(&path, layout, &self.settings.compile_args)?;
                        let main = args.input.clone().unwrap_or(path);
                        args.output = Some(crate::layouts::beside(&main.with_extension(&fmt), layout));
                        args
                    }
                    None => project_args(&path, &self.settings.compile_args),
                };
                let files = crate::project::export(args, None, &fmt)?;
                // A work with movements gives a MusicXML or MIDI file for each.
                if crate::exchange::is_format(&fmt) {
                    return Ok(json!({ "path": files[0], "paths": files }));
                }
                Ok(json!({ "path": files[0] }))
            }
            "rastrum.import" => {
                let (out, imported) = crate::import::beside(&path()?)?;
                Ok(json!({ "path": out, "notes": imported.notes }))
            }
            "rastrum.layouts" => {
                let layouts = project_args(&path()?, &self.settings.compile_args).layouts;
                Ok(layouts.iter().filter(|(_, l)| !l.per_player).map(|(id, l)| json!({ "id": id, "name": l.name, "template": crate::layouts::template(l), "parts": l.parts })).collect())
            }
            "rastrum.exportParts" => {
                Ok(json!({ "path": crate::project::export_parts(&path()?, &self.settings.compile_args)? }))
            }
            "rastrum.profile" => {
                let path = path()?;
                let args = project_args(&path, &self.settings.compile_args);
                crate::fonts::configure_project(args.font_config());
                Ok(json!({ "markdown": crate::profile::report(&args)? }))
            }
            "rastrum.ensemble" => {
                let r = rastrum_ide::ensemble::read(a.first().and_then(Value::as_str).ok_or("the command needs the players")?);
                let setup = rastrum_ide::project::Setup { players: r.players, ..Default::default() };
                match r.trouble.map(|t| t.message).or_else(|| setup.problem()) {
                    Some(e) => Err(e),
                    None => Ok(json!({ "source": setup.single(), "notes": r.notes })),
                }
            }
            "rastrum.templates" => Ok(serde_json::to_value(rastrum_ide::templates::TEMPLATES).unwrap_or_default()),
            other => Err(format!("unknown command {other}")),
        }
    }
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
        "severity": match d.severity {
            rastrum_core::Severity::Error => 1,
            rastrum_core::Severity::Warning => 2,
            rastrum_core::Severity::Info => 3,
        },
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

/// `place`: its place in the list, which a client would otherwise sort by name.
fn completion_item(c: &rastrum_ide::Completion, place: usize, text: &str) -> Value {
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
        "sortText": format!("{place:04}"),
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
            rastrum_ide::syntax::TYPST => 15, // String
            _ => 3,          // Namespace
        };
        let name = if n.detail.is_empty() { format!("#{}", n.name) } else if n.name == rastrum_ide::syntax::TYPST { format!("Typst: {}", n.detail) } else { format!("#{} {}", n.name, n.detail) };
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
        // A client sorts by `sortText`: the order they were given in.
        let sorted: Vec<&str> = items["items"].as_array().unwrap().iter().map(|i| i["sortText"].as_str().unwrap()).collect();
        assert!(sorted.len() > 1 && sorted.windows(2).all(|w| w[0] < w[1]), "{sorted:?}");
        send(Message::Request(Request { id: 3.into(), method: "shutdown".into(), params: Value::Null }));
        send(Message::Notification(Notification { method: "exit".into(), params: Value::Null }));
        assert!(t.join().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A client of a server of its own, for one test.
    struct Client {
        conn: Connection,
        server: std::thread::JoinHandle<bool>,
        dir: PathBuf,
        requests: i32,
    }

    impl Client {
        /// Start a server on a new folder with these files.
        fn start(name: &str, options: Value, files: &[(&str, &str)]) -> Client {
            let dir = std::env::temp_dir().join(format!("rastrum-lsp-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let dir = std::fs::canonicalize(dir).unwrap();
            let (server, conn) = Connection::memory();
            let mut client = Client { conn, server: std::thread::spawn(move || serve(server)), dir, requests: 0 };
            for (file, text) in files {
                client.write(file, text);
            }
            let init = client.request("initialize", json!({ "capabilities": {}, "initializationOptions": options }));
            assert_eq!(init["capabilities"]["textDocumentSync"]["willSave"], true);
            client.notify("initialized", json!({}));
            client
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn uri(&self, file: &str) -> Url {
            Url::from_file_path(self.dir.join(file)).unwrap()
        }

        fn notify(&self, method: &str, params: Value) {
            self.conn.sender.send(Message::Notification(Notification { method: method.into(), params })).unwrap();
        }

        fn request(&mut self, method: &str, params: Value) -> Value {
            self.requests += 1;
            let id = RequestId::from(self.requests);
            self.conn.sender.send(Message::Request(Request { id: id.clone(), method: method.into(), params })).unwrap();
            loop {
                match self.conn.receiver.recv_timeout(Duration::from_secs(60)).expect("an answer") {
                    Message::Response(r) if r.id == id => return r.result.unwrap_or_else(|| panic!("{method}: {:?}", r.error)),
                    _ => {}
                }
            }
        }

        fn open(&self, file: &str) {
            let text = std::fs::read_to_string(self.dir.join(file)).unwrap();
            self.notify("textDocument/didOpen", json!({ "textDocument": { "uri": self.uri(file), "languageId": "rastrum", "version": 1, "text": text } }));
        }

        fn change(&self, file: &str, text: &str) {
            self.notify("textDocument/didChange", json!({ "textDocument": { "uri": self.uri(file), "version": 2 }, "contentChanges": [{ "text": text }] }));
        }

        /// Save, for a reason: 1 by hand, 2 after a delay, 3 on losing focus.
        fn save(&self, file: &str, reason: i32) {
            self.notify("textDocument/willSave", json!({ "textDocument": { "uri": self.uri(file) }, "reason": reason }));
            self.notify("textDocument/didSave", json!({ "textDocument": { "uri": self.uri(file) } }));
        }

        fn changed_on_disk(&self, file: &str) {
            self.notify("workspace/didChangeWatchedFiles", json!({ "changes": [{ "uri": self.uri(file), "type": 2 }] }));
        }

        /// The next diagnostics published for a file: their messages.
        fn diagnostics(&self, file: &str) -> Vec<String> {
            let uri = json!(self.uri(file));
            loop {
                if let Message::Notification(n) = self.conn.receiver.recv_timeout(Duration::from_secs(60)).expect("diagnostics") {
                    if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri {
                        return n.params["diagnostics"].as_array().unwrap().iter().map(|d| d["message"].as_str().unwrap().to_string()).collect();
                    }
                }
            }
        }

        /// Whether nothing is published for a while.
        fn quiet(&self) -> bool {
            self.conn.receiver.recv_timeout(Duration::from_millis(600)).is_err()
        }

        fn bar_numbers(&mut self, file: &str) -> Vec<(u64, String)> {
            let range = json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 99, "character": 0 } });
            let hints = self.request("textDocument/inlayHint", json!({ "textDocument": { "uri": self.uri(file) }, "range": range }));
            hints.as_array().unwrap().iter().map(|h| (h["position"]["character"].as_u64().unwrap(), h["label"].as_str().unwrap().to_string())).collect()
        }

        fn stop(mut self) {
            self.request("shutdown", Value::Null);
            self.notify("exit", Value::Null);
            assert!(self.server.join().unwrap());
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const BAD: &str = "#part(flute)[ c4 d e #nosuch f | g1 ]";

    /// Mistakes Typst finds in the score's markup show as you type.
    #[test]
    fn typst_markup_is_checked() {
        let c = Client::start("markup", json!({}), &[("song.ras", "#part(flute)[ c4^#markup[_dolce_ #foo] d e f ]")]);
        c.open("song.ras");
        let found = c.diagnostics("song.ras");
        assert!(found.len() == 1 && found[0].starts_with("unknown variable: foo"), "{found:?}");
        c.change("song.ras", "#part(flute)[ c4^#markup[_dolce_ #p] d e f ]");
        assert!(c.diagnostics("song.ras").is_empty());
        c.stop();
    }

    #[test]
    fn with_update_on_save_only_the_users_own_saves_check() {
        let mut c = Client::start("save", json!({ "updateOn": "save" }), &[("song.ras", "#part(flute)[ c4 d #nosuch e f | g1 ]")]);
        c.open("song.ras");
        assert_eq!(c.diagnostics("song.ras").len(), 1);
        c.change("song.ras", "#part(flute)[ c4 d e f | g1 ]");
        assert!(c.quiet(), "typing does not check");
        c.save("song.ras", 2);
        c.save("song.ras", 3);
        assert!(c.quiet(), "auto save does not check");
        c.save("song.ras", 1);
        assert!(c.diagnostics("song.ras").is_empty(), "a save by hand checks");
        assert_eq!(c.bar_numbers("song.ras"), [(14, "m.1".into()), (25, "m.2".into())]);
        // Between saves, the hints of the last check follow the text.
        c.change("song.ras", "#part(flute)[ c4 d8 e f4 f | g1 ]");
        assert_eq!(c.bar_numbers("song.ras"), [(14, "m.1".into()), (29, "m.2".into())]);
        // An editor that does not say why it saves.
        c.change("song.ras", BAD);
        c.notify("textDocument/didSave", json!({ "textDocument": { "uri": c.uri("song.ras") } }));
        assert_eq!(c.diagnostics("song.ras").len(), 1);
        // Back to checking as you type.
        c.notify("workspace/didChangeConfiguration", json!({ "settings": { "rastrum": { "updateOn": "type" } } }));
        assert_eq!(c.diagnostics("song.ras").len(), 1);
        c.change("song.ras", "#part(flute)[ c1 ]");
        assert!(c.diagnostics("song.ras").is_empty());
        c.save("song.ras", 2);
        assert!(c.quiet(), "auto save does not check what typing did");
        c.stop();
    }

    #[test]
    fn a_change_to_the_project_file_applies() {
        let files = [("rastrum.toml", "[project]\nmain = \"a.ras\"\noutput = \"build/\"\n"), ("a.ras", "#part(flute)[ #include \"parts/flute.ras\" ]"), ("b.ras", "#part(flute)[ c1 | #include \"parts/flute.ras\" ]"), ("parts/flute.ras", "c4 #nosuch d e f")];
        let mut c = Client::start("project", json!({ "debounce": 0 }), &files);
        c.open("parts/flute.ras");
        assert_eq!(c.diagnostics("parts/flute.ras").len(), 1);
        // Another main file.
        c.write("rastrum.toml", "[project]\nmain = \"b.ras\"\noutput = \"build/\"\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("parts/flute.ras").is_empty(), "the old project's are cleared");
        assert_eq!(c.diagnostics("parts/flute.ras").len(), 1);
        // Mistakes are shown in the project file, until they are put right.
        c.write("rastrum.toml", "[project]\nmain = \"nosuch.ras\"\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("rastrum.toml")[0].contains("cannot read the main file"));
        c.write("rastrum.toml", "[project]\nmian = \"a.ras\"\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("rastrum.toml")[0].contains("mian"));
        c.write("rastrum.toml", "[project]\nmain = \"b.ras\"\noutput = \"build/\"\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("rastrum.toml").is_empty());
        // The full score and parts go where `rastrum build` puts them.
        c.change("parts/flute.ras", "c4 d e f");
        while !c.diagnostics("parts/flute.ras").is_empty() {}
        assert_eq!(c.bar_numbers("parts/flute.ras")[0].1, "m.2", "in b.ras");
        let out = c.request("workspace/executeCommand", json!({ "command": "rastrum.exportParts", "arguments": [c.uri("parts/flute.ras")] }));
        assert_eq!(out["path"], json!(c.dir.join("build/b.parts")));
        assert!(c.dir.join("build/b.pdf").is_file() && c.dir.join("build/b.parts/flute.pdf").is_file());
        // The layouts of the project, their mistakes and their exports.
        c.write("rastrum.toml", "[project]\nmain = \"b.ras\"\noutput = \"build/\"\n[layouts.solo]\nparts = [\"flut\"]\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("rastrum.toml")[0].contains("did you mean `flute`?"));
        c.write("rastrum.toml", "[project]\nmain = \"b.ras\"\noutput = \"build/\"\n[layouts.solo]\nname = \"Solo\"\nparts = [\"flute\"]\n");
        c.changed_on_disk("rastrum.toml");
        assert!(c.diagnostics("rastrum.toml").is_empty());
        let out = c.request("workspace/executeCommand", json!({ "command": "rastrum.layouts", "arguments": [c.uri("parts/flute.ras")] }));
        assert_eq!(out, json!([{ "id": "solo", "name": "Solo", "template": "score", "parts": ["flute"] }]));
        let out = c.request("workspace/executeCommand", json!({ "command": "rastrum.export", "arguments": [c.uri("parts/flute.ras"), "mid", "solo"] }));
        assert_eq!(out["path"], json!(c.dir.join("b-solo.mid")));
        // MusicXML of one file, next to it.
        let out = c.request("workspace/executeCommand", json!({ "command": "rastrum.export", "arguments": [c.uri("b.ras"), "musicxml"] }));
        assert_eq!(out, json!({ "path": c.dir.join("b.musicxml"), "paths": [c.dir.join("b.musicxml")] }));
        assert!(std::fs::read_to_string(c.dir.join("b.musicxml")).unwrap().contains("<score-partwise version=\"4.0\">"));
        c.stop();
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
