//! The documentation, read offline in the browser. It is served from this
//! program: a browser does not let pages opened as files load what the
//! book's search needs, and on some systems cannot read these folders.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const WEBSITE: &str = "https://github.com/fenneltheloon/rastrum";
/// The book's sources, which GitHub shows; for an editor without a copy.
const ONLINE: &str = "https://github.com/fenneltheloon/rastrum/tree/main/docs";

/// The book: with the editor, or where `install.sh` puts it.
fn folder() -> Option<PathBuf> {
    let installed = dirs::data_local_dir().map(|d| d.join("rastrum/docs"));
    crate::bundle::dir().map(|b| b.join("docs")).into_iter().chain(installed).find(|d| d.join("index.html").is_file())
}

/// Open the documentation in the browser.
pub fn open() -> Result<(), String> {
    static SERVED: OnceLock<Result<String, String>> = OnceLock::new();
    let url = match folder() {
        Some(f) => SERVED.get_or_init(|| serve(f).map_err(|e| format!("Cannot open the documentation: {e}"))).clone()?,
        None => ONLINE.to_string(),
    };
    open::that_detached(&url).map_err(|e| format!("Cannot open {url}: {e}"))
}

/// Serve a folder to this computer only, until the program ends.
fn serve(folder: PathBuf) -> std::io::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let url = format!("http://{}/", listener.local_addr()?);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let folder = folder.clone();
            std::thread::spawn(move || {
                let _ = answer(stream, &folder);
            });
        }
    });
    Ok(url)
}

fn answer(mut stream: TcpStream, folder: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut lines = BufReader::new(&stream).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    // The headers do not matter, but have to be read.
    while lines.next().transpose()?.is_some_and(|l| !l.is_empty()) {}
    let mut words = request.split(' ');
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or("/"));
    let found = file_of(folder, target).and_then(|f| Some((kind(&f), std::fs::read(&f).ok()?)));
    let (status, kind, body) = match found {
        Some((kind, body)) if matches!(method, "GET" | "HEAD") => ("200 OK", kind, body),
        _ => ("404 Not Found", "text/plain; charset=utf-8", b"There is no such page.".to_vec()),
    };
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n", body.len())?;
    if method != "HEAD" {
        stream.write_all(&body)?;
    }
    stream.flush()
}

/// The file a request asks for, never one outside the folder.
fn file_of(folder: &Path, target: &str) -> Option<PathBuf> {
    let path = decode(target.split(['?', '#']).next()?)?;
    let relative = Path::new(path.trim_start_matches('/'));
    if path.contains('\\') || !relative.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let file = folder.join(relative);
    let candidates = [file.join("index.html"), file.clone(), file.with_extension("html")];
    candidates.into_iter().find(|f| f.is_file())
}

fn decode(s: &str) -> Option<String> {
    let mut out = vec![];
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

fn kind(f: &Path) -> &'static str {
    match f.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn serves_the_book_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("rastrum-editor-docs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("book/guide")).unwrap();
        std::fs::write(dir.join("secret"), "no").unwrap();
        std::fs::write(dir.join("book/index.html"), "front").unwrap();
        std::fs::write(dir.join("book/guide/a b.html"), "page").unwrap();
        let url = serve(dir.join("book")).unwrap();
        let get = |target: &str| {
            let mut s = TcpStream::connect(url.trim_start_matches("http://").trim_end_matches('/')).unwrap();
            write!(s, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(get("/").ends_with("\r\n\r\nfront"));
        assert!(get("/guide/a%20b.html?q=1").ends_with("\r\n\r\npage"));
        for outside in ["/../secret", "/%2e%2e/secret", "/guide/../../secret", "/..%5csecret"] {
            assert!(get(outside).starts_with("HTTP/1.1 404"), "{outside}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
