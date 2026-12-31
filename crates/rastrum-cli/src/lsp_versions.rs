//! The language server of a project that is pinned to another version of
//! Rastrum: that version's own, run by this one.
//!
//! The client sees one server. Messages about a file go to the server of the
//! version that the file's project asks for, and what that server sends goes
//! to the client: diagnostics, answers, requests such as `showDocument`.
//! While a version is being fetched, the messages for it wait. When it cannot
//! be had, this version serves the file and says so in `rastrum.toml`.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};

use crossbeam_channel::{Receiver, Sender};
use lsp_server::{ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::Url;
use serde_json::{json, Value};

use crate::versions::{self, Installed};

pub enum Event {
    /// Something for the client to know.
    Note(String),
    Got { pin: String, version: Result<Installed, String> },
    From { pin: String, message: Message },
    Ended { pin: String },
}

enum State {
    /// Being fetched, with the messages that wait for it.
    Waiting(Vec<Message>),
    Running { child: Child, input: ChildStdin },
    Failed(String),
}

struct Server {
    state: State,
    /// The client's requests that it has not answered.
    asked: HashSet<RequestId>,
    /// Files that it has shown diagnostics in.
    published: HashSet<Url>,
}

pub struct Versions {
    out: Sender<Message>,
    tx: Sender<Event>,
    pub events: Receiver<Event>,
    /// This version serves every project (`--any-version`).
    pub any_version: bool,
    /// The client's parameters of `initialize`, for each server.
    init: Value,
    /// The last settings the client sent.
    settings: Option<Notification>,
    /// By what the projects ask for: `0.2.0`, `0.2`.
    servers: HashMap<String, Server>,
    /// The open documents of such projects.
    documents: HashMap<Url, String>,
}

/// The id of the `initialize` that this module sends.
const INIT: &str = "rastrum-versions";

impl Versions {
    pub fn new(out: Sender<Message>, init: &Value) -> Versions {
        let mut init = init.clone();
        // This server watches files for all of them.
        if let Some(watch) = init.pointer_mut("/capabilities/workspace/didChangeWatchedFiles") {
            *watch = json!({ "dynamicRegistration": false });
        }
        // Each ends when this process does; the client's is no concern.
        init["processId"] = json!(std::process::id());
        let (tx, events) = crossbeam_channel::unbounded();
        Versions { out, tx, events, any_version: false, init, settings: None, servers: HashMap::new(), documents: HashMap::new() }
    }

    fn elsewhere(&self, path: &Path) -> Option<String> {
        versions::elsewhere(path).filter(|_| !self.any_version)
    }

    /// Whether another version's server serves a document.
    pub fn serves(&self, uri: &Url) -> bool {
        self.documents.get(uri).and_then(|pin| self.servers.get(pin)).is_some_and(|s| !matches!(s.state, State::Failed(_)))
    }

    /// The open documents of projects that ask for `pin`.
    pub fn documents(&self, pin: &str) -> Vec<Url> {
        self.documents.iter().filter(|(_, p)| *p == pin).map(|(u, _)| u.clone()).collect()
    }

    /// Why the version for `pin` cannot be had, if it was tried.
    pub fn why_not(&self, pin: &str) -> Option<String> {
        match &self.servers.get(pin)?.state {
            State::Failed(why) => Some(why.clone()),
            _ => None,
        }
    }

    /// Forget what could not be fetched.
    pub fn try_again(&mut self) {
        self.servers.retain(|_, s| !matches!(s.state, State::Failed(_)));
        self.documents.retain(|_, pin| self.servers.contains_key(pin));
    }

    /// Have an open document served by the version its project asks for.
    /// True if that is another than before.
    pub fn place(&mut self, uri: &Url, path: &Path, version: i32, text: &str) -> bool {
        let pin = self.elsewhere(path);
        let old = self.documents.get(uri).cloned();
        if pin == old {
            return false;
        }
        if let Some(old) = old {
            self.documents.remove(uri);
            self.send(&old, notification("textDocument/didClose", json!({ "textDocument": { "uri": uri } })));
            let last = !self.documents.values().any(|p| *p == old);
            if let Some(s) = self.servers.get_mut(&old) {
                let stale: Vec<Url> = if last { s.published.drain().collect() } else { s.published.take(uri).into_iter().collect() };
                for uri in stale {
                    let _ = self.out.send(notification("textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": [] })));
                }
            }
        }
        if let Some(pin) = pin {
            self.start(&pin);
            self.documents.insert(uri.clone(), pin.clone());
            self.send(&pin, opened(uri, version, text));
        }
        true
    }

    pub fn closed(&mut self, uri: &Url) {
        self.documents.remove(uri);
    }

    fn start(&mut self, pin: &str) {
        if self.servers.contains_key(pin) {
            return;
        }
        self.servers.insert(pin.into(), Server { state: State::Waiting(vec![]), asked: HashSet::new(), published: HashSet::new() });
        let (tx, pin) = (self.tx.clone(), pin.to_string());
        std::thread::spawn(move || {
            let version = versions::get(&pin, &|what| drop(tx.send(Event::Note(format!("{what}, which this project asks for")))));
            let _ = tx.send(Event::Got { pin, version });
        });
    }

    fn send(&mut self, pin: &str, message: Message) {
        let Some(s) = self.servers.get_mut(pin) else { return };
        match &mut s.state {
            State::Waiting(queue) => queue.push(message),
            // (If it has ended, `Ended` comes.)
            State::Running { input, .. } => drop(message.write(input).and_then(|()| input.flush())),
            State::Failed(_) => {}
        }
    }

    /// Pass a request on, or give it back for this version to answer.
    pub fn request(&mut self, req: Request) -> Option<Request> {
        let p = &req.params;
        if p["command"] == "rastrum.stopPreview" {
            for pin in self.servers.keys().cloned().collect::<Vec<_>>() {
                self.send(&pin, Message::Request(Request { id: RequestId::from(format!("{INIT}-stop")), ..req.clone() }));
            }
            return Some(req);
        }
        let uri = p.pointer("/textDocument/uri").or_else(|| p.pointer("/arguments/0")).and_then(Value::as_str).and_then(|u| Url::parse(u).ok());
        let Some(uri) = uri else { return Some(req) };
        let pin = match self.documents.get(&uri) {
            Some(pin) => pin.clone(),
            // A command about a file that is not open.
            None => match uri.to_file_path().ok().filter(|_| p.get("command").is_some()).and_then(|path| self.elsewhere(&path)) {
                Some(pin) => pin,
                None => return Some(req),
            },
        };
        self.start(&pin);
        let s = self.servers.get_mut(&pin)?;
        if matches!(s.state, State::Failed(_)) {
            return Some(req);
        }
        s.asked.insert(req.id.clone());
        self.send(&pin, Message::Request(req));
        None
    }

    /// Pass on what the server of a document has to know. (Opening one is
    /// [`Versions::place`].)
    pub fn notification(&mut self, n: &Notification) {
        match n.method.as_str() {
            "initialized" | "exit" | "textDocument/didOpen" => {}
            "workspace/didChangeConfiguration" | "workspace/didChangeWatchedFiles" => {
                if n.method.ends_with("Configuration") {
                    self.settings = Some(n.clone());
                }
                for pin in self.servers.keys().cloned().collect::<Vec<_>>() {
                    self.send(&pin, Message::Notification(n.clone()));
                }
            }
            _ => {
                let uri = n.params.pointer("/textDocument/uri").and_then(Value::as_str).and_then(|u| Url::parse(u).ok());
                if let Some(pin) = uri.and_then(|u| self.documents.get(&u).cloned()) {
                    self.send(&pin, Message::Notification(n.clone()));
                }
            }
        }
    }

    /// The client answers a request: of a server here, if its id says so.
    pub fn response(&mut self, r: Response) {
        let id = serde_json::to_value(&r.id).unwrap_or_default();
        let Some((pin, id)) = id.as_str().and_then(|i| i.split_once('|')) else { return };
        let Ok(id) = serde_json::from_str(id) else { return };
        self.send(pin, Message::Response(Response { id, ..r }));
    }

    /// Handle what happened. Returns the pin whose documents this version has
    /// to serve from now on.
    pub fn event(&mut self, event: Event) -> Option<String> {
        match event {
            Event::Note(message) => {
                let _ = self.out.send(notification("window/showMessage", json!({ "type": 3, "message": message })));
                None
            }
            Event::Got { pin, version } => match version.and_then(|v| self.run(&pin, &v)) {
                Ok(()) => None,
                Err(why) => Some(self.fail(pin, why)),
            },
            Event::From { pin, message } => {
                self.receive(&pin, message);
                None
            }
            Event::Ended { pin } => {
                let s = self.servers.get(&pin)?;
                if !matches!(s.state, State::Running { .. }) {
                    return None;
                }
                Some(self.fail(pin, "its language server stopped: save rastrum.toml to start it again".into()))
            }
        }
    }

    fn fail(&mut self, pin: String, why: String) -> String {
        let Some(s) = self.servers.get_mut(&pin) else { return pin };
        for uri in s.published.drain() {
            let _ = self.out.send(notification("textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": [] })));
        }
        for id in s.asked.drain() {
            let _ = self.out.send(Message::Response(Response::new_err(id, ErrorCode::RequestFailed as i32, versions::cannot_get(&pin, &why))));
        }
        let message = versions::cannot_get(&pin, &why);
        s.state = State::Failed(why);
        let _ = self.out.send(notification("window/showMessage", json!({ "type": 2, "message": message })));
        pin
    }

    /// Run the server of a version, and give it what waited for it.
    fn run(&mut self, pin: &str, version: &Installed) -> Result<(), String> {
        let mut child = version.command(pin).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("cannot run {}: {e}", version.program.display()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Err("it has no input".into()) };
        let (tx, name) = (self.tx.clone(), pin.to_string());
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Ok(Some(message)) = Message::read(&mut output) {
                if tx.send(Event::From { pin: name.clone(), message }).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::Ended { pin: name });
        });
        let Some(s) = self.servers.get_mut(pin) else { return Ok(()) };
        let State::Waiting(queue) = std::mem::replace(&mut s.state, State::Running { child, input }) else { return Ok(()) };
        self.send(pin, Message::Request(Request { id: RequestId::from(INIT.to_string()), method: "initialize".into(), params: self.init.clone() }));
        self.send(pin, notification("initialized", json!({})));
        if let Some(n) = self.settings.clone() {
            self.send(pin, Message::Notification(n));
        }
        queue.into_iter().for_each(|m| self.send(pin, m));
        Ok(())
    }

    /// A message from a server, for the client.
    fn receive(&mut self, pin: &str, message: Message) {
        let Some(s) = self.servers.get_mut(pin) else { return };
        let message = match message {
            // Answers to what this module asked are not in `asked`.
            Message::Response(r) if !s.asked.remove(&r.id) => return,
            Message::Response(r) => Message::Response(r),
            // Two servers may give the same id: put whose it is in front.
            Message::Request(r) => {
                let id = serde_json::to_string(&r.id).unwrap_or_default();
                Message::Request(Request { id: RequestId::from(format!("{pin}|{id}")), ..r })
            }
            Message::Notification(n) => {
                if n.method == "textDocument/publishDiagnostics" {
                    let uri = n.params["uri"].as_str().and_then(|u| Url::parse(u).ok());
                    let empty = n.params["diagnostics"].as_array().is_some_and(Vec::is_empty);
                    if let Some(uri) = uri {
                        if empty { s.published.remove(&uri); } else { s.published.insert(uri); }
                    }
                }
                Message::Notification(n)
            }
        };
        let _ = self.out.send(message);
    }
}

impl Drop for Versions {
    fn drop(&mut self) {
        for s in self.servers.values_mut() {
            if let State::Running { child, .. } = &mut s.state {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

fn notification(method: &str, params: Value) -> Message {
    Message::Notification(Notification { method: method.into(), params })
}

fn opened(uri: &Url, version: i32, text: &str) -> Message {
    notification("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "rastrum", "version": version, "text": text } }))
}
