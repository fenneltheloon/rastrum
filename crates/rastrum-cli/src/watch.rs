//! Watch mode and the live preview.
//!
//! Both keep one process alive across compilations, so the caches of the
//! Rastrum engraver and of Typst (see `rastrum_core::incremental`) carry
//! over: after an edit only the work the edit affects is done again. Files
//! are watched with the operating system's change notifications, so a
//! recompilation starts as soon as an editor saves.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex};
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
const MAX_AGE: usize = 10;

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

/// What the preview shows: the pages of the last good compilation and the
/// error of the last one, if it failed.
#[derive(Default)]
struct State {
    /// Bumped on every compilation; clients wait for it to change.
    version: u64,
    /// Each page's id: a hash of its content.
    pages: Vec<String>,
    /// Page SVGs by id. A page whose content did not change keeps its id, so
    /// it is neither rendered again nor downloaded again by the browser.
    svgs: HashMap<String, Arc<String>>,
    error: Option<String>,
    millis: f64,
    title: String,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

/// `rastrum preview`: serve a page that shows the score and updates as soon
/// as a file of the project changes.
pub fn preview(args: &Args) -> ExitCode {
    let port = args.port.unwrap_or(3737);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            crate::print_error(&format!("cannot listen on port {port}: {e} (choose another with --port, or --port 0 for any free one)"));
            return ExitCode::FAILURE;
        }
    };
    let url = format!("http://{}", listener.local_addr().map(|a| a.to_string()).unwrap_or_default());
    let title = args.input.as_ref().and_then(|p| p.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let shared = Arc::new(Shared { state: Mutex::new(State { title, ..Default::default() }), changed: Condvar::new() });
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &shared);
                });
            }
        });
    }
    eprintln!("preview at {url} (Ctrl-C to stop)");
    if args.open {
        open_browser(&url);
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
        REPORTED.lock().unwrap().clear();
        let start = Instant::now();
        let result = crate::document(args);
        let ok = result.is_ok();
        // Render only the pages that changed.
        let update = result.map(|doc| {
            let mut fresh = vec![];
            let ids: Vec<String> = doc
                .pages()
                .iter()
                .map(|page| {
                    let id = format!("{:032x}", typst::utils::hash128(page));
                    fresh.push((id.clone(), page));
                    id
                })
                .collect();
            let known: BTreeSet<String> = shared.state.lock().unwrap().svgs.keys().cloned().collect();
            let rendered: Vec<(String, Arc<String>)> = fresh
                .into_iter()
                .filter(|(id, _)| !known.contains(id))
                .map(|(id, page)| (id, Arc::new(typst_svg::svg(page, &typst_svg::SvgOptions::default()))))
                .collect();
            (ids, rendered)
        });
        let took = start.elapsed();
        {
            let mut st = shared.state.lock().unwrap();
            st.version += 1;
            st.millis = took.as_secs_f64() * 1000.0;
            match update {
                Ok((ids, rendered)) => {
                    st.svgs.extend(rendered);
                    // Keep only the current pages.
                    st.svgs.retain(|id, _| ids.contains(id));
                    st.pages = ids;
                    st.error = None;
                }
                Err(e) => {
                    let e = e.strip_prefix(crate::RENDERED).unwrap_or(&e).to_string();
                    if !e.is_empty() {
                        eprintln!("{}", e.trim_end());
                    }
                    let printed = std::mem::take(&mut *REPORTED.lock().unwrap());
                    st.error = Some(match (e.is_empty(), printed.is_empty()) {
                        (false, _) => strip_ansi(&e),
                        (true, false) => printed,
                        (true, true) => "the score has errors: see the terminal".into(),
                    });
                }
            }
        }
        shared.changed.notify_all();
        status(ok, took);
        rastrum_core::incremental::evict(MAX_AGE);
        let deps = take_deps();
        if deps.is_empty() {
            return ExitCode::FAILURE;
        }
        changes.wait(&deps);
    }
}

fn open_browser(url: &str) {
    let cmd = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    if std::process::Command::new(cmd.0).args(&cmd.1).spawn().is_err() {
        eprintln!("could not open a browser; open {url} yourself");
    }
}

fn strip_ansi(s: &str) -> String {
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

/// Answer one HTTP request.
fn serve(mut stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    // Skip the headers.
    let mut h = String::new();
    while reader.read_line(&mut h)? > 2 {
        h.clear();
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let path = path.split('?').next().unwrap_or("/");
    match path {
        "/" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", "no-cache", PAGE.as_bytes()),
        "/events" => events(stream, shared),
        p if p.starts_with("/page/") => {
            let id = p.trim_start_matches("/page/").trim_end_matches(".svg");
            let svg = shared.state.lock().unwrap().svgs.get(id).cloned();
            match svg {
                // A page's id is its content: it never changes.
                Some(svg) => respond(&mut stream, "200 OK", "image/svg+xml", "max-age=31536000, immutable", svg.as_bytes()),
                None => respond(&mut stream, "404 Not Found", "text/plain", "no-cache", b"no such page"),
            }
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", "no-cache", b"not found"),
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, cache: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

/// Server-sent events: the page list (and error) after every compilation.
fn events(mut stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n")?;
    let mut seen = 0;
    loop {
        let msg = {
            let st = shared.state.lock().unwrap();
            let (st, _) = shared.changed.wait_timeout_while(st, Duration::from_secs(15), |s| s.version == seen).unwrap();
            if st.version == seen {
                None
            } else {
                seen = st.version;
                Some(serde_json::json!({ "pages": st.pages, "error": st.error, "millis": st.millis.round(), "title": st.title }).to_string())
            }
        };
        match msg {
            Some(m) => write!(stream, "data: {m}\n\n")?,
            // Keep the connection alive.
            None => write!(stream, ": ping\n\n")?,
        }
        stream.flush()?;
    }
}

/// The preview page. Pages are images named by their content, so after an
/// edit the browser fetches only the pages that changed, and swaps each in
/// once it has loaded, without flicker.
const PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Rastrum preview</title>
<style>
  :root { color-scheme: light dark; }
  body { margin: 0; background: #e8e8e6; font: 13px/1.4 system-ui, sans-serif; }
  @media (prefers-color-scheme: dark) { body { background: #2a2a2a; color: #ddd; } }
  #bar { position: sticky; top: 0; z-index: 1; display: flex; gap: 12px; align-items: center;
         padding: 6px 14px; background: inherit; border-bottom: 1px solid #0002; }
  #bar b { font-weight: 600; } #status { opacity: .7; margin-left: auto; }
  #bar button { font: inherit; padding: 1px 8px; }
  #error { display: none; margin: 12px auto; max-width: 900px; padding: 10px 14px; border-radius: 6px;
           background: #fde8e8; color: #7a1010; white-space: pre-wrap; font: 12px/1.45 ui-monospace, monospace; }
  #error.show { display: block; }
  #pages { display: flex; flex-direction: column; align-items: center; gap: 18px; padding: 18px; }
  #pages img { background: white; box-shadow: 0 1px 4px #0003; width: calc(var(--zoom, 1) * min(900px, 100% - 8px)); }
</style>
</head>
<body>
<div id="bar"><b id="title">Rastrum preview</b>
  <button id="out" title="Zoom out">−</button><button id="in" title="Zoom in">+</button>
  <span id="status">connecting…</span></div>
<div id="error"></div>
<div id="pages"></div>
<script>
const pages = document.getElementById('pages');
const status = document.getElementById('status');
const error = document.getElementById('error');
let zoom = Number(localStorage.getItem('rastrum-zoom') || 1);
const setZoom = z => { zoom = Math.min(4, Math.max(0.3, z)); localStorage.setItem('rastrum-zoom', zoom); pages.style.setProperty('--zoom', zoom); };
setZoom(zoom);
document.getElementById('in').onclick = () => setZoom(zoom * 1.2);
document.getElementById('out').onclick = () => setZoom(zoom / 1.2);
function show(ids) {
  ids.forEach((id, i) => {
    let img = pages.children[i];
    if (!img) { img = document.createElement('img'); img.alt = 'Page ' + (i + 1); pages.appendChild(img); }
    if (img.dataset.id === id) return;
    img.dataset.id = id;
    const next = new Image();
    next.onload = () => { if (img.dataset.id === id) img.src = next.src; };
    next.src = '/page/' + id + '.svg';
  });
  while (pages.children.length > ids.length) pages.lastChild.remove();
}
function connect() {
  const events = new EventSource('/events');
  events.onmessage = e => {
    const m = JSON.parse(e.data);
    document.title = m.title + ' — Rastrum preview';
    document.getElementById('title').textContent = m.title;
    error.textContent = m.error || '';
    error.classList.toggle('show', !!m.error);
    if (!m.error) show(m.pages);
    status.textContent = (m.error ? 'failed' : 'compiled') + ' in ' + m.millis + ' ms';
  };
  events.onerror = () => { status.textContent = 'disconnected: is rastrum preview still running?'; };
}
connect();
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn get(addr: std::net::SocketAddr, path: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut s, &mut out).unwrap();
        out
    }

    #[test]
    fn serves_pages_by_content_id() {
        let shared = Arc::new(Shared { state: Mutex::new(State::default()), changed: Condvar::new() });
        {
            let mut st = shared.state.lock().unwrap();
            st.pages = vec!["abc".into()];
            st.svgs.insert("abc".into(), Arc::new("<svg/>".into()));
        }
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let sh = shared.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let _ = serve(s, &sh);
            }
        });
        let page = get(addr, "/page/abc.svg");
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("immutable") && page.ends_with("<svg/>"));
        assert!(get(addr, "/page/nope.svg").starts_with("HTTP/1.1 404"));
        assert!(get(addr, "/").contains("EventSource('/events')"));
    }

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
