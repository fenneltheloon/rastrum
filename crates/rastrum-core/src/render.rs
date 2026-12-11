//! Drawing primitives and SVG serialization.
//!
//! Each engraved system becomes an SVG containing only paths (SMuFL glyphs are
//! embedded as `<path>` definitions), plus a list of [`TextItem`]s. Text is kept
//! out of the SVG so that the host (Typst) can typeset it in the document's own
//! fonts; set `embed_text` to also write `<text>` elements for standalone use.

use std::collections::BTreeSet;
use std::fmt::Write;

use serde::Serialize;

use crate::glyphs::{glyph, GlyphData};
use crate::Diagnostic;

#[derive(Clone, Debug, Serialize)]
pub struct TextItem {
    pub x: f64,
    /// Baseline position.
    pub y: f64,
    pub text: String,
    /// Font size in staff spaces.
    pub size: f64,
    /// "start", "middle" or "end".
    pub anchor: &'static str,
    /// "normal", "italic", "bold" or "bold-italic".
    pub style: &'static str,
    /// Semantic role, so hosts can style categories: "lyric", "chord", "name",
    /// "tempo", "expression", "measure-number", "rehearsal", "tuplet", "ottava", "volta".
    pub role: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct SystemOut {
    pub width: f64,
    pub height: f64,
    pub svg: String,
    pub texts: Vec<TextItem>,
    /// Vertical position of each staff's middle line within the system.
    pub staves: Vec<f64>,
    /// First and last measure numbers in this system.
    pub measures: (i32, i32),
}

#[derive(Clone, Debug, Serialize)]
pub struct Output {
    /// Requested system width, in staff spaces.
    pub width: f64,
    pub systems: Vec<SystemOut>,
    pub header: serde_json::Map<String, serde_json::Value>,
    pub parts: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug)]
pub enum El {
    Glyph { g: &'static GlyphData, x: f64, y: f64, sx: f64, sy: f64 },
    Line { x1: f64, y1: f64, x2: f64, y2: f64, w: f64, dash: Option<(f64, f64)> },
    Rect { x: f64, y: f64, w: f64, h: f64, stroke: Option<f64> },
    Path { d: String },
    Poly { pts: Vec<(f64, f64)> },
}

#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub els: Vec<El>,
    pub texts: Vec<TextItem>,
    pub min_y: f64,
    pub max_y: f64,
    pub min_x: f64,
    pub max_x: f64,
}

/// Estimated advance width of text, in staff spaces.
pub fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    let mut w = 0.0;
    for c in s.chars() {
        w += match c {
            'i' | 'l' | 'j' | '\'' | '.' | ',' | ':' | ';' | '!' | '|' | 'I' => 0.28,
            'f' | 't' | 'r' | ' ' | '-' | '(' | ')' => 0.36,
            'm' | 'w' | 'M' | 'W' => 0.8,
            c if c.is_uppercase() => 0.66,
            '♭' | '♯' | '♮' => 0.45,
            _ => 0.5,
        };
    }
    w * size * if bold { 1.08 } else { 1.0 }
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { min_y: f64::INFINITY, max_y: f64::NEG_INFINITY, min_x: f64::INFINITY, max_x: f64::NEG_INFINITY, ..Default::default() }
    }

    fn grow(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.min_y = self.min_y.min(y0.min(y1));
        self.max_y = self.max_y.max(y0.max(y1));
        self.min_x = self.min_x.min(x0.min(x1));
        self.max_x = self.max_x.max(x0.max(x1));
    }

    pub fn glyph(&mut self, name: &str, x: f64, y: f64) {
        self.glyph_scaled(name, x, y, 1.0, 1.0);
    }

    pub fn glyph_scaled(&mut self, name: &str, x: f64, y: f64, sx: f64, sy: f64) {
        let g = glyph(name);
        self.grow(x + g.bbox[0] * sx, y - g.bbox[3] * sy, x + g.bbox[2] * sx, y - g.bbox[1] * sy);
        self.els.push(El::Glyph { g, x, y, sx, sy });
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64) {
        self.grow(x1, y1 - w / 2.0, x2, y2 + w / 2.0);
        self.els.push(El::Line { x1, y1, x2, y2, w, dash: None });
    }

    pub fn dashed(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64, on: f64, off: f64) {
        self.grow(x1, y1, x2, y2);
        self.els.push(El::Line { x1, y1, x2, y2, w, dash: Some((on, off)) });
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.grow(x, y, x + w, y + h);
        self.els.push(El::Rect { x, y, w, h, stroke: None });
    }

    pub fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, t: f64) {
        self.grow(x, y, x + w, y + h);
        self.els.push(El::Rect { x, y, w, h, stroke: Some(t) });
    }

    pub fn poly(&mut self, pts: Vec<(f64, f64)>) {
        for p in &pts {
            self.grow(p.0, p.1, p.0, p.1);
        }
        self.els.push(El::Poly { pts });
    }

    /// A filled curved band (ties, slurs) from (x1,y1) to (x2,y2) bulging by `h`
    /// (negative = upwards), with the given mid and end thickness.
    pub fn curve(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, h: f64, mid: f64, end: f64) {
        let dx = x2 - x1;
        let (c1x, c2x) = (x1 + dx * 0.25, x2 - dx * 0.25);
        // Two Béziers: the band is `end` thick at the tips and about `mid` in the middle
        // (a cubic's midpoint moves 3/4 of its control-point offset).
        let (c1y, c2y) = (y1 + (y2 - y1) * 0.25 + h, y2 - (y2 - y1) * 0.25 + h);
        let e = end / 2.0;
        let k = mid * 2.0 / 3.0;
        let mut d = String::new();
        write!(
            d,
            "M{} {} C{} {} {} {} {} {} L{} {} C{} {} {} {} {} {} Z",
            f(x1), f(y1 - e), f(c1x), f(c1y - k), f(c2x), f(c2y - k), f(x2), f(y2 - e),
            f(x2), f(y2 + e), f(c2x), f(c2y + k), f(c1x), f(c1y + k), f(x1), f(y1 + e)
        )
        .unwrap();
        // Approximate the bounding box by the control polygon.
        self.grow(x1, y1, x2, y2);
        let peak = (y1 + y2) / 2.0 + h * 0.75;
        self.grow(x1, peak, x2, peak);
        self.els.push(El::Path { d });
    }

    pub fn text(&mut self, x: f64, y: f64, text: impl Into<String>, size: f64, anchor: &'static str, style: &'static str, role: &'static str) {
        let text = text.into();
        let w = text_width(&text, size, style.starts_with("bold"));
        let x0 = match anchor {
            "middle" => x - w / 2.0,
            "end" => x - w,
            _ => x,
        };
        self.grow(x0, y - size * 0.75, x0 + w, y + size * 0.25);
        self.texts.push(TextItem { x, y, text, size, anchor, style, role });
    }

    /// Append another canvas translated by (dx, dy).
    pub fn append(&mut self, other: Canvas, dx: f64, dy: f64) {
        if other.min_y.is_finite() {
            self.grow(other.min_x + dx, other.min_y + dy, other.max_x + dx, other.max_y + dy);
        }
        for el in other.els {
            self.els.push(match el {
                El::Glyph { g, x, y, sx, sy } => El::Glyph { g, x: x + dx, y: y + dy, sx, sy },
                El::Line { x1, y1, x2, y2, w, dash } => El::Line { x1: x1 + dx, y1: y1 + dy, x2: x2 + dx, y2: y2 + dy, w, dash },
                El::Rect { x, y, w, h, stroke } => El::Rect { x: x + dx, y: y + dy, w, h, stroke },
                El::Path { d } => El::Path { d: translate_path(&d, dx, dy) },
                El::Poly { pts } => El::Poly { pts: pts.into_iter().map(|(x, y)| (x + dx, y + dy)).collect() },
            });
        }
        for mut t in other.texts {
            t.x += dx;
            t.y += dy;
            self.texts.push(t);
        }
    }

    /// Serialize to SVG. `top`/`height` define the vertical viewport.
    pub fn to_svg(&self, width: f64, top: f64, height: f64, embed_text: bool) -> String {
        let mut used = BTreeSet::new();
        for el in &self.els {
            if let El::Glyph { g, .. } = el {
                used.insert(g.name);
            }
        }
        let mut s = String::with_capacity(16 * 1024);
        write!(
            s,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 {} {} {}" width="{}" height="{}">"#,
            f(top), f(width), f(height), f(width), f(height)
        )
        .unwrap();
        s.push_str("<defs>");
        for name in &used {
            let g = glyph(name);
            write!(s, r#"<path id="{}" d="{}"/>"#, glyph_id(name), g.path).unwrap();
        }
        s.push_str("</defs><g fill=\"#000\" stroke=\"none\">");
        for el in &self.els {
            match el {
                El::Glyph { g, x, y, sx, sy } => {
                    if *sx == 1.0 && *sy == 1.0 {
                        write!(s, r##"<use xlink:href="#{}" x="{}" y="{}"/>"##, glyph_id(g.name), f(*x), f(*y)).unwrap();
                    } else {
                        write!(
                            s,
                            r##"<use xlink:href="#{}" transform="translate({} {}) scale({} {})"/>"##,
                            glyph_id(g.name), f(*x), f(*y), f(*sx), f(*sy)
                        )
                        .unwrap();
                    }
                }
                El::Line { x1, y1, x2, y2, w, dash } => {
                    write!(s, r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#000" stroke-width="{}""##, f(*x1), f(*y1), f(*x2), f(*y2), f(*w)).unwrap();
                    if let Some((on, off)) = dash {
                        write!(s, r#" stroke-dasharray="{} {}""#, f(*on), f(*off)).unwrap();
                    }
                    s.push_str("/>");
                }
                El::Rect { x, y, w, h, stroke } => match stroke {
                    None => write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}"/>"#, f(*x), f(*y), f(*w), f(*h)).unwrap(),
                    Some(t) => write!(
                        s,
                        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#000" stroke-width="{}"/>"##,
                        f(*x), f(*y), f(*w), f(*h), f(*t)
                    )
                    .unwrap(),
                },
                El::Path { d } => write!(s, r#"<path d="{d}"/>"#).unwrap(),
                El::Poly { pts } => {
                    s.push_str("<polygon points=\"");
                    for (i, (x, y)) in pts.iter().enumerate() {
                        if i > 0 {
                            s.push(' ');
                        }
                        write!(s, "{},{}", f(*x), f(*y)).unwrap();
                    }
                    s.push_str("\"/>");
                }
            }
        }
        s.push_str("</g>");
        if embed_text {
            s.push_str(r##"<g font-family="serif" fill="#000">"##);
            for t in &self.texts {
                let style = match t.style {
                    "italic" => r#" font-style="italic""#,
                    "bold" => r#" font-weight="bold""#,
                    "bold-italic" => r#" font-weight="bold" font-style="italic""#,
                    _ => "",
                };
                write!(
                    s,
                    r#"<text x="{}" y="{}" font-size="{}" text-anchor="{}"{style}>{}</text>"#,
                    f(t.x), f(t.y), f(t.size), t.anchor, escape(&t.text)
                )
                .unwrap();
            }
            s.push_str("</g>");
        }
        s.push_str("</svg>");
        s
    }
}

fn glyph_id(name: &str) -> String {
    format!("g-{name}")
}

pub fn f(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Translate absolute path commands (M, L, C, Z only – as produced by `Canvas::curve`).
fn translate_path(d: &str, dx: f64, dy: f64) -> String {
    let mut out = String::with_capacity(d.len());
    let mut is_x = true;
    for tok in d.split_whitespace() {
        let (prefix, num) = match tok.chars().next() {
            Some(c) if c.is_ascii_alphabetic() => (&tok[..1], &tok[1..]),
            _ => ("", tok),
        };
        out.push_str(prefix);
        if prefix == "Z" {
            out.push(' ');
            continue;
        }
        if !prefix.is_empty() {
            is_x = true;
        }
        if let Ok(v) = num.parse::<f64>() {
            out.push_str(&f(v + if is_x { dx } else { dy }));
            is_x = !is_x;
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}
