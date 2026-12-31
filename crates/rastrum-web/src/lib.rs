//! The engine of the web playground (`website/sketch`): the same compiler and
//! editor intelligence as the desktop editor's, run in the visitor's browser.
//! Nothing is sent anywhere, and nothing is stored.
//!
//! The page's workers call [`answer`] through a small binary interface (see
//! `abi`), with a [`Request`] as JSON. An answer is JSON too, and a block of
//! bytes that holds what is large: pages and exported files. Places in the text
//! are counted as JavaScript counts them, in UTF-16 units.
//!
//! The page runs two copies: one compiles, which can take a while, and the
//! other colours, completes and checks what is typed meanwhile.

#[cfg(target_family = "wasm")]
mod abi;
mod highlight;
mod units;

use std::cell::RefCell;
use std::ops::Range;
use std::path::Path;

use rastrum_cli::session::{self, Checked, View};
use rastrum_core::Severity;
use rastrum_ide::list;
use serde::Deserialize;
use serde_json::{json, Value};

use units::Units;

/// The score, which exists only as text (see [`session::set_text`]). Exports
/// are named after it.
const FILE: &str = "/score.ras";

/// What the page asks for.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    /// Lay out the pages of `part`, or of the full score. Pages whose ids are
    /// in `known` come without their SVG.
    Compile { text: String, part: Option<String>, known: Vec<String> },
    /// The file to download.
    Export { text: String, part: Option<String>, format: String },
    /// Problems, and the parts.
    Check { text: String },
    /// The colours of the lines that differ from the last time.
    Highlight { text: String },
    /// Completions; `typed` and `open` as [`list::suggest`] takes them,
    /// `asked` for a list that was asked for by its shortcut.
    Complete { text: String, at: usize, typed: Option<String>, open: bool, asked: bool },
    /// The templates offered while the score has no music.
    Templates,
    /// Documentation of what is at a place.
    Hover { text: String, at: usize },
}

/// An answer: JSON, and the bytes it refers to as `[start, end]`.
pub type Answer = (Value, Vec<u8>);

#[derive(Default)]
struct State {
    checked: Option<Checked>,
    parts: Vec<String>,
    colours: highlight::Highlighter,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn view(part: Option<String>) -> View {
    part.map_or(View::Score, View::Part)
}

fn set(text: &str) -> &'static Path {
    let path = Path::new(FILE);
    session::set_text(path, Some(text.to_string()));
    path
}

/// Answer a [`Request`].
pub fn answer(request: Request) -> Answer {
    STATE.with_borrow_mut(|state| state.answer(request))
}

impl State {
    fn answer(&mut self, request: Request) -> Answer {
        let value = match request {
            Request::Compile { text, part, known } => return self.compile(&text, view(part), &known),
            Request::Export { text, part, format } => {
                return match session::export_file(set(&text), &view(part), &format) {
                    Ok((name, bytes)) => (json!({ "name": name }), bytes),
                    Err(e) => (json!({ "error": e }), vec![]),
                }
            }
            Request::Check { text } => self.check(&text),
            Request::Highlight { text } => self.colours.update(&text),
            Request::Complete { text, at, typed, open, asked } => self.complete(&text, at, typed.as_deref(), open, asked),
            Request::Templates => templates(),
            Request::Hover { text, at } => self.hover(&text, at),
        };
        (value, vec![])
    }

    fn compile(&mut self, text: &str, view: View, known: &[String]) -> Answer {
        let compiled = session::compile(set(text), &view);
        session::evict(1);
        let mut bytes = vec![];
        let value = match &compiled.pages {
            Err(e) => json!({ "error": e, "millis": compiled.millis }),
            Ok(pages) => {
                let list: Vec<Value> = (0..pages.len())
                    .map(|i| {
                        let id = format!("{:032x}", pages.id(i));
                        let (width, height) = pages.size(i);
                        let svg = (!known.contains(&id)).then(|| {
                            let start = bytes.len();
                            bytes.extend(pages.svg(i).into_bytes());
                            [start, bytes.len()]
                        });
                        json!({ "id": id, "width": width, "height": height, "svg": svg })
                    })
                    .collect();
                json!({ "pages": list, "empty": compiled.no_music().is_some(), "millis": compiled.millis })
            }
        };
        (value, bytes)
    }

    fn check(&mut self, text: &str) -> Value {
        self.checked = session::check(set(text));
        session::evict(1);
        let Some(checked) = &self.checked else { return json!({ "problems": [], "parts": [] }) };
        let units = Units::new(text);
        let problems: Vec<Value> = checked
            .problems()
            .into_iter()
            // No music: the page offers templates instead.
            .filter(|p| p.code != rastrum_core::codes::W0023)
            .map(|p| {
                let fixes: Vec<Value> = p.fixes.iter().map(|f| json!({ "title": f.title, "range": units.range(f.range.clone()), "text": f.replacement })).collect();
                let severity = match p.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Info => "info",
                };
                json!({ "severity": severity, "code": p.code, "message": p.message, "notes": p.notes, "range": units.range(p.range), "line": p.line, "column": p.column, "fixes": fixes })
            })
            .collect();
        // Those of the last score without errors: parts are missing from one
        // that cannot be read.
        let parts = checked.parts();
        if !parts.is_empty() || problems.is_empty() {
            self.parts = parts;
        }
        json!({ "problems": problems, "parts": self.parts })
    }

    fn complete(&self, text: &str, at: usize, typed: Option<&str>, open: bool, asked: bool) -> Value {
        let units = Units::new(text);
        let at = units.byte(at);
        let found = if asked { list::list(text, at, &self.parts) } else { list::suggest(text, at, typed, open, &self.parts) };
        let items = found.map(|l| l.items).unwrap_or_default().into_iter().map(|c| {
            let (insert, stops) = if c.snippet { snippet(&c.insert) } else { (c.insert, vec![]) };
            json!({ "label": c.label, "kind": c.kind, "detail": c.detail, "doc": c.doc, "insert": insert, "stops": stops, "replace": units.range(c.replace) })
        });
        items.collect()
    }

    fn hover(&self, text: &str, at: usize) -> Value {
        let units = Units::new(text);
        let events = self.checked.as_ref().map(|c| c.events_in(set(text))).unwrap_or_default();
        match rastrum_ide::hover(text, units.byte(at), &events) {
            Some((doc, range)) => json!({ "doc": doc, "range": units.range(range) }),
            None => Value::Null,
        }
    }
}

/// A snippet as plain text, and the places to fill in.
fn snippet(snippet: &str) -> (String, Vec<Value>) {
    let (text, stops) = list::expand(snippet);
    let units = Units::new(&text);
    let stops = stops.into_iter().map(|r| units.range(r)).collect();
    (text, stops)
}

fn templates() -> Value {
    let all = rastrum_ide::templates::TEMPLATES.iter().map(|t| {
        let (insert, stops) = snippet(t.snippet);
        json!({ "title": t.title, "doc": t.doc, "insert": insert, "stops": stops })
    });
    all.collect()
}

/// A range as the page takes it.
type Span = Range<usize>;

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of the score is the same for all threads.
    static SCORE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ask(request: Value) -> Answer {
        answer(serde_json::from_value(request).unwrap())
    }

    #[test]
    fn compiles_checks_and_exports_a_score() {
        let _turn = SCORE.lock().unwrap_or_else(|e| e.into_inner());
        let text = "// Grüße 𝄞\n#part(flute)[ c4 d e f ]\n#part(cello)[ c1 ]\n";
        let at = |s: &str| text[..text.find(s).unwrap()].encode_utf16().count();
        let (v, svg) = ask(json!({ "op": "compile", "text": text, "known": [] }));
        assert_eq!(v["pages"].as_array().unwrap().len(), 1, "{v}");
        assert!(svg.starts_with(b"<svg"));
        let (again, none) = ask(json!({ "op": "compile", "text": text, "known": [v["pages"][0]["id"]] }));
        assert_eq!((&again["pages"][0]["svg"], none.len()), (&Value::Null, 0));

        assert_eq!(ask(json!({ "op": "check", "text": text })).0, json!({ "problems": [], "parts": ["flute", "cello"] }));
        let (h, _) = ask(json!({ "op": "hover", "text": text, "at": at("e f") }));
        assert!(h["doc"].as_str().unwrap().contains("E5"), "{h}");
        let (f, pdf) = ask(json!({ "op": "export", "text": text, "part": "cello", "format": "pdf" }));
        assert_eq!((&f["name"], &pdf[..5]), (&json!("score-cello.pdf"), &b"%PDF-"[..]));

        let wrong = text.replace("d e", "#stacato d e");
        let (v, _) = ask(json!({ "op": "compile", "text": wrong, "known": [] }));
        assert!(v["error"].as_str().unwrap().contains("stacato"), "{v}");
        let (v, _) = ask(json!({ "op": "check", "text": wrong }));
        let p = &v["problems"][0];
        assert_eq!(p["range"], json!([at("d e"), at("d e") + 8]));
        assert_eq!(p["fixes"][0]["text"], "staccato");
        assert_eq!(v["parts"], json!(["flute", "cello"]));
    }

    #[test]
    fn a_score_without_music_gets_templates_and_no_warning() {
        let _turn = SCORE.lock().unwrap_or_else(|e| e.into_inner());
        for text in ["", "#set info(title: [Duo])\n"] {
            assert_eq!(ask(json!({ "op": "compile", "text": text, "known": [] })).0["empty"], true);
            assert_eq!(ask(json!({ "op": "check", "text": text })).0["problems"], json!([]));
        }
        let (all, _) = ask(json!({ "op": "templates" }));
        assert_eq!(all.as_array().unwrap().len(), rastrum_ide::templates::TEMPLATES.len());
        for t in all.as_array().unwrap() {
            let text = t["insert"].as_str().unwrap();
            let (v, _) = ask(json!({ "op": "compile", "text": text, "known": [] }));
            assert_eq!((&v["empty"], &v["error"]), (&json!(false), &Value::Null), "{text}");
            // What Tab comes to first is the title.
            let start = t["stops"][0][0].as_u64().unwrap() as usize;
            assert!(text[..start].ends_with("title: ["), "{text}");
        }
    }

    #[test]
    fn completions_have_places_to_fill_in() {
        let (v, _) = ask(json!({ "op": "complete", "text": "𝄞 #par", "at": 7, "typed": "r", "open": false, "asked": false }));
        assert_eq!(v[0]["replace"], json!([3, 7]), "{v}");
        assert!(!v[0]["stops"].as_array().unwrap().is_empty());
        assert_eq!(ask(json!({ "op": "complete", "text": "", "at": 0, "typed": " ", "open": false, "asked": false })).0, json!([]));
    }
}
