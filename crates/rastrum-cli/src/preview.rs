//! The live preview server: a page in the browser (or in an editor's web
//! view) that shows the pages of the last good compilation and updates as
//! soon as a new one is done.
//!
//! The page and the server talk over plain HTTP: the page listens for
//! server-sent events (new pages, errors, the box to highlight when the
//! editor's cursor moves) and asks `/jump` where a click leads. Clicks and,
//! when enabled, scrolling go to a [`JumpHandler`]: the language server sends
//! them to the editor as `window/showDocument`; `rastrum preview --jump`
//! runs a command.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::srcmap::{Jump, PageBox, SourceMap};

/// Where a click in the preview goes. The flag is true for a click (the
/// editor should take the focus) and false for scrolling.
pub type JumpHandler = Arc<dyn Fn(Jump, bool) + Send + Sync>;

/// What the preview shows.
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
    map: Option<SourceMap>,
    /// The box to highlight (the editor's cursor), bumped on every change.
    highlight: Option<PageBox>,
    highlight_seq: u64,
    /// The editor follows the preview's scrolling.
    sync_scroll: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    on_jump: Option<JumpHandler>,
}

/// A running preview server.
#[derive(Clone)]
pub struct Preview {
    shared: Arc<Shared>,
    pub url: String,
    pub port: u16,
}

impl Preview {
    /// Listen on `127.0.0.1:port` (0: any free port) and serve the preview.
    pub fn start(port: u16, title: &str, on_jump: Option<JumpHandler>) -> Result<Preview, String> {
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("cannot listen on port {port}: {e} (choose another with --port, or --port 0 for any free one)"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared { state: Mutex::new(State { title: title.to_string(), ..Default::default() }), changed: Condvar::new(), on_jump });
        let sh = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let sh = sh.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &sh);
                });
            }
        });
        Ok(Preview { shared, url: format!("http://{addr}/"), port: addr.port() })
    }

    /// Show a compilation: the new pages, or the error above the last good
    /// pages. Only pages that changed are rendered.
    pub fn update(&self, result: Result<crate::doc::Doc, String>, map: Option<SourceMap>, millis: f64) {
        let update = result.and_then(|doc| self.render(&doc));
        {
            let mut st = self.shared.state.lock().unwrap();
            st.version += 1;
            st.millis = millis;
            match update {
                Ok((ids, rendered)) => {
                    st.svgs.extend(rendered);
                    st.svgs.retain(|id, _| ids.contains(id));
                    st.pages = ids;
                    st.error = None;
                    st.map = map;
                }
                Err(e) => st.error = Some(e),
            }
        }
        self.shared.changed.notify_all();
    }

    /// The ids of a document's pages, and the SVGs of those the preview
    /// does not have yet.
    fn render(&self, doc: &crate::doc::Doc) -> Result<(Vec<String>, Vec<(String, Arc<String>)>), String> {
        let known: BTreeSet<String> = self.shared.state.lock().unwrap().svgs.keys().cloned().collect();
        match doc {
            #[cfg(feature = "embed-typst")]
            crate::doc::Doc::Paged(doc) => {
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
                let rendered = fresh
                    .into_iter()
                    .filter(|(id, _)| !known.contains(id))
                    .map(|(id, page)| (id, Arc::new(typst_svg::svg(page, &typst_svg::SvgOptions::default()))))
                    .collect();
                Ok((ids, rendered))
            }
            // The installed Typst draws every page; a page that did not
            // change keeps its id, so the browser does not fetch it again.
            doc => {
                use std::hash::{Hash, Hasher};
                let svgs = doc.svgs()?;
                let id = |svg: &String| {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    svg.hash(&mut h);
                    format!("{:016x}", h.finish())
                };
                let ids: Vec<String> = svgs.iter().map(id).collect();
                let rendered = ids.iter().cloned().zip(svgs).filter(|(id, _)| !known.contains(id)).map(|(id, svg)| (id, Arc::new(svg))).collect();
                Ok((ids, rendered))
            }
        }
    }

    /// Highlight what is written at byte `offset` of `path` and scroll to
    /// it. Returns false if nothing there is drawn.
    pub fn reveal(&self, path: &std::path::Path, offset: usize) -> bool {
        let mut st = self.shared.state.lock().unwrap();
        let Some(b) = st.map.as_ref().and_then(|m| m.find(path, offset)) else { return false };
        if st.highlight != Some(b) {
            st.highlight = Some(b);
            st.highlight_seq += 1;
            drop(st);
            self.shared.changed.notify_all();
        }
        true
    }

    /// Let the editor follow the preview's scrolling.
    pub fn set_sync_scroll(&self, on: bool) {
        self.shared.state.lock().unwrap().sync_scroll = on;
        self.shared.state.lock().unwrap().version += 1;
        self.shared.changed.notify_all();
    }

    pub fn set_title(&self, title: &str) {
        self.shared.state.lock().unwrap().title = title.to_string();
    }

}

/// Open `url` in the default browser.
pub fn open_browser(url: &str) {
    let cmd = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    if std::process::Command::new(cmd.0).args(&cmd.1).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().is_err() {
        eprintln!("could not open a browser; open {url} yourself");
    }
}

/// The value of `key` in a query string.
fn query<'a>(q: &'a str, key: &str) -> Option<&'a str> {
    q.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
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
    let target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    match path {
        "/" => respond(&mut stream, "200 OK", "text/html; charset=utf-8", "no-cache", page().as_bytes()),
        "/events" => events(stream, shared),
        "/jump" | "/scrolled" => {
            let num = |k: &str| query(q, k).and_then(|v| v.parse::<f64>().ok());
            let (Some(page), Some(x), Some(y)) = (num("page"), num("x"), num("y")) else {
                return respond(&mut stream, "400 Bad Request", "text/plain", "no-cache", b"page, x and y are needed");
            };
            let click = path == "/jump";
            let jump = {
                let st = shared.state.lock().unwrap();
                st.map.as_ref().and_then(|m| if click { m.at(page as usize, x, y) } else { m.system_start(page as usize, y) })
            };
            let body = match (&jump, &shared.on_jump) {
                (Some(j), Some(f)) => {
                    f(j.clone(), click);
                    serde_json::to_string(j).unwrap_or_default()
                }
                (Some(j), None) => serde_json::to_string(j).unwrap_or_default(),
                (None, _) => "null".into(),
            };
            respond(&mut stream, "200 OK", "application/json", "no-cache", body.as_bytes())
        }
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

/// Server-sent events: the page list (and error) after every compilation,
/// and the box to highlight when the editor's cursor moves.
fn events(mut stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache, no-transform\r\nX-Accel-Buffering: no\r\nConnection: keep-alive\r\n\r\n")?;
    let (mut seen, mut seen_hl) = (0, 0);
    loop {
        let msgs = {
            let st = shared.state.lock().unwrap();
            let (st, _) = shared.changed.wait_timeout_while(st, Duration::from_secs(15), |s| s.version == seen && s.highlight_seq == seen_hl).unwrap();
            let mut m = vec![];
            if st.version != seen {
                seen = st.version;
                m.push(serde_json::json!({ "type": "update", "pages": st.pages, "error": st.error, "millis": st.millis.round(), "title": st.title, "guide": st.map.as_ref().and_then(|m| m.engraving.no_music.as_ref()), "links": st.map.is_some(), "syncScroll": st.sync_scroll }).to_string());
            }
            if st.highlight_seq != seen_hl {
                seen_hl = st.highlight_seq;
                if let Some(b) = st.highlight {
                    m.push(serde_json::json!({ "type": "highlight", "box": b }).to_string());
                }
            }
            m
        };
        if msgs.is_empty() {
            // Keep the connection alive.
            write!(stream, ": ping\n\n")?;
        }
        for m in msgs {
            write!(stream, "data: {m}\n\n")?;
        }
        stream.flush()?;
    }
}

/// The preview page, with the starting points its guide offers.
fn page() -> String {
    let mut starts = vec![serde_json::json!({ "title": "One part", "text": rastrum_core::STARTER_PART })];
    starts.extend(rastrum_ide::templates::TEMPLATES.iter().map(|t| serde_json::json!({ "title": t.title, "text": rastrum_ide::templates::expand(t.snippet) })));
    // `<` escaped, so that no text can close the script element.
    PAGE.replace("/*STARTS*/", &serde_json::Value::Array(starts).to_string().replace('<', "\\u003c"))
}

/// The template of the preview page. Pages are images named by their content, so after an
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
  #bar { position: sticky; top: 0; z-index: 2; display: flex; gap: 12px; align-items: center;
         padding: 6px 14px; background: inherit; border-bottom: 1px solid #0002; }
  #bar b { font-weight: 600; } #status { opacity: .7; margin-left: auto; }
  #bar button { font: inherit; padding: 1px 8px; }
  #error { display: none; margin: 12px auto; max-width: 900px; padding: 10px 14px; border-radius: 6px;
           background: #fde8e8; color: #7a1010; white-space: pre-wrap; font: 12px/1.45 ui-monospace, monospace; }
  #error.show { display: block; }
  #guide { display: none; margin: 18px auto 0; max-width: 640px; padding: 18px 22px; border-radius: 8px;
           background: #fff; color: #222; box-shadow: 0 1px 4px #0003; }
  #guide.show { display: block; }
  #guide h2 { margin: 0 0 6px; font-size: 17px; } #guide p { margin: 0 0 12px; }
  #starts { display: flex; flex-wrap: wrap; gap: 6px; }
  #guide button { font: inherit; padding: 3px 10px; border: 1px solid #0003; border-radius: 12px; background: #f4f4f2; color: inherit; cursor: pointer; }
  #guide button[aria-pressed=true] { background: #2563eb; border-color: #2563eb; color: #fff; }
  #guide pre { margin: 12px 0; padding: 10px 12px; border-radius: 6px; background: #f4f4f2; overflow-x: auto; font: 12px/1.5 ui-monospace, monospace; }
  #pages { display: flex; flex-direction: column; align-items: center; gap: 18px; padding: 18px; }
  .page { position: relative; width: calc(var(--zoom, 1) * min(900px, 100% - 8px)); }
  .page img { display: block; width: 100%; background: white; box-shadow: 0 1px 4px #0003; }
  body.links .page img { cursor: pointer; }
  .hl { position: absolute; pointer-events: none; border-radius: 3px; background: #3b82f633;
        outline: 2px solid #3b82f6aa; transition: all .12s ease-out; }
</style>
</head>
<body>
<div id="bar"><b id="title">Rastrum preview</b>
  <button id="out" title="Zoom out">−</button><button id="in" title="Zoom in">+</button>
  <span id="status">connecting…</span></div>
<div id="error"></div>
<div id="guide">
  <h2>This score has no music yet</h2>
  <p id="what"></p>
  <p>Copy a starting point into <b id="file"></b>, and it appears here:</p>
  <div id="starts"></div>
  <pre id="start"></pre>
  <button id="copy">Copy</button>
</div>
<div id="pages"></div>
<script>
const pages = document.getElementById('pages');
const status = document.getElementById('status');
const error = document.getElementById('error');
const guide = document.getElementById('guide');
const start = document.getElementById('start');
const copy = document.getElementById('copy');
const STARTS = /*STARTS*/;
STARTS.forEach((s, i) => {
  const b = document.createElement('button');
  b.textContent = s.title;
  b.onclick = () => {
    start.textContent = s.text.trimEnd(); copy.textContent = 'Copy';
    [...b.parentNode.children].forEach(c => c.setAttribute('aria-pressed', c === b));
  };
  document.getElementById('starts').appendChild(b);
  if (i === 0) b.click();
});
copy.onclick = async () => {
  const text = start.textContent + '\n';
  try { await navigator.clipboard.writeText(text); copy.textContent = 'Copied'; } catch {
    // An editor's web view may refuse the clipboard: select the text instead.
    getSelection().selectAllChildren(start);
    copy.textContent = document.execCommand('copy') ? 'Copied' : 'Selected: copy it with the keyboard';
  }
};
// The warning's help as a sentence, with its `code` marked up.
function guideText(help) {
  const what = document.getElementById('what');
  what.replaceChildren(...help.split('`').map((t, i) => {
    if (i % 2 === 0) return i === 0 ? t.charAt(0).toUpperCase() + t.slice(1) : t;
    const c = document.createElement('code'); c.textContent = t; return c;
  }));
}
let zoom = Number(localStorage.getItem('rastrum-zoom') || 1);
let syncScroll = false, lastHighlight = null, ignoreScroll = 0;
const setZoom = z => { zoom = Math.min(4, Math.max(0.3, z)); localStorage.setItem('rastrum-zoom', zoom); pages.style.setProperty('--zoom', zoom); };
setZoom(zoom);
document.getElementById('in').onclick = () => setZoom(zoom * 1.2);
document.getElementById('out').onclick = () => setZoom(zoom / 1.2);
function fraction(img, e) {
  const r = img.getBoundingClientRect();
  return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
}
function show(ids) {
  ids.forEach((id, i) => {
    let div = pages.children[i];
    if (!div) {
      div = document.createElement('div'); div.className = 'page';
      const img = document.createElement('img'); img.alt = 'Page ' + (i + 1);
      img.onclick = e => {
        const [x, y] = fraction(img, e);
        fetch(`jump?page=${i}&x=${x}&y=${y}`).then(r => r.json()).then(j => {
          if (j) status.textContent = `→ ${j.path.split(/[\\/]/).pop()}:${j.line}:${j.column}`;
          // Inside an editor's web view, tell the editor too.
          if (j && window.parent !== window) window.parent.postMessage({ type: 'rastrum-jump', jump: j }, '*');
        });
      };
      div.appendChild(img); pages.appendChild(div);
    }
    const img = div.firstChild;
    if (img.dataset.id === id) return;
    img.dataset.id = id;
    const next = new Image();
    next.onload = () => { if (img.dataset.id === id) img.src = next.src; };
    next.src = 'page/' + id + '.svg';
  });
  while (pages.children.length > ids.length) pages.lastChild.remove();
  if (lastHighlight) highlight(lastHighlight, false);
}
function highlight(b, scroll) {
  lastHighlight = b;
  document.querySelectorAll('.hl').forEach(h => h.remove());
  const div = pages.children[b.page];
  if (!div) return;
  const h = document.createElement('div'); h.className = 'hl';
  const pad = 0.004;
  Object.assign(h.style, { left: (b.x - pad) * 100 + '%', top: (b.y - pad) * 100 + '%', width: (b.w + 2 * pad) * 100 + '%', height: (b.h + 2 * pad) * 100 + '%' });
  div.appendChild(h);
  if (scroll) {
    const r = h.getBoundingClientRect();
    if (r.top < 60 || r.bottom > innerHeight - 20) { ignoreScroll = Date.now(); h.scrollIntoView({ block: 'center', behavior: 'smooth' }); }
  }
}
let scrollTimer;
addEventListener('scroll', () => {
  if (!syncScroll || Date.now() - ignoreScroll < 1200) return;
  clearTimeout(scrollTimer);
  scrollTimer = setTimeout(() => {
    // The system a third of the way down the window.
    const y = innerHeight / 3;
    [...pages.children].forEach((div, i) => {
      const r = div.getBoundingClientRect();
      if (r.top <= y && r.bottom >= y) fetch(`scrolled?page=${i}&x=0.5&y=${(y - r.top) / r.height}`);
    });
  }, 250);
});
addEventListener('message', e => { if (e.data && e.data.type === 'rastrum-zoom') setZoom(zoom * e.data.factor); });
function connect() {
  const events = new EventSource('events');
  events.onmessage = e => {
    const m = JSON.parse(e.data);
    if (m.type === 'highlight') return highlight(m.box, true);
    document.title = m.title + ' — Rastrum preview';
    document.getElementById('title').textContent = m.title;
    document.body.classList.toggle('links', !!m.links);
    syncScroll = !!m.syncScroll;
    error.textContent = m.error || '';
    error.classList.toggle('show', !!m.error);
    guide.classList.toggle('show', !m.error && !!m.guide);
    guideText(m.guide || '');
    document.getElementById('file').textContent = m.title || 'the score';
    if (!m.error) show(m.pages);
    status.textContent = (m.error ? 'failed' : 'compiled') + ' in ' + m.millis + ' ms';
  };
  events.onerror = () => { status.textContent = 'disconnected: is rastrum still running?'; };
}
connect();
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn get(addr: &str, path: &str) -> String {
        let mut s = TcpStream::connect(addr.trim_start_matches("http://").trim_end_matches('/')).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut s, &mut out).unwrap();
        out
    }

    /// A score without music compiles, and the preview offers a way to start;
    /// the guide goes once there is music, and never comes with an error.
    #[test]
    fn an_empty_score_gets_a_guide() {
        let dir = std::env::temp_dir().join(format!("rastrum-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("new.ras");
        let args = crate::Args { input: Some(file.clone()), ..Default::default() };
        let p = Preview::start(0, "new.ras", None).unwrap();
        let mut guide = |text: &str| {
            std::fs::write(&file, text).unwrap();
            let (result, map) = crate::watch::compile_for_preview(&args);
            p.update(result, map, 1.0);
            let st = p.shared.state.lock().unwrap();
            assert_eq!(st.error, None, "{text}");
            st.map.as_ref().and_then(|m| m.engraving.no_music.clone())
        };
        for empty in ["", "// only a comment", "#set info(title: [Study])\n#meter(3/4)\n", "#let a = [ c4 ]"] {
            assert!(guide(empty).is_some_and(|g| g.contains("#part(flute)")), "{empty}");
        }
        assert!(guide("#movement(one)[ ]").is_some_and(|g| g.contains("inside a movement")));
        assert_eq!(guide(rastrum_core::STARTER_PART), None);
        assert_eq!(guide("#part(flute)[ ]"), None);
        let html = get(&p.url, "/");
        assert!(html.contains("String quartet") && !html.contains("/*STARTS*/"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serves_pages_by_content_id() {
        let p = Preview::start(0, "t", None).unwrap();
        {
            let mut st = p.shared.state.lock().unwrap();
            st.pages = vec!["abc".into()];
            st.svgs.insert("abc".into(), Arc::new("<svg/>".into()));
        }
        let page = get(&p.url, "/page/abc.svg");
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("immutable") && page.ends_with("<svg/>"));
        assert!(get(&p.url, "/page/nope.svg").starts_with("HTTP/1.1 404"));
        assert!(get(&p.url, "/").contains("EventSource('events')"));
        assert!(get(&p.url, "/jump?page=0&x=0.5&y=0.5").ends_with("null"));
    }
}
