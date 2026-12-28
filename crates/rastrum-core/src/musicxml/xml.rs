//! Writing XML: elements on lines of their own, indented by their depth.

/// XML being written.
#[derive(Clone, Debug, Default)]
pub(super) struct Xml {
    pub text: String,
    open: Vec<&'static str>,
    depth: usize,
}

/// Text as it stands in an element or attribute. Characters XML 1.0 cannot
/// hold are left out.
pub(super) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

/// Attributes of an element: names and values, in the order they are written.
pub(super) type Attrs<'a> = &'a [(&'a str, &'a str)];

impl Xml {
    /// A fragment that will stand at `depth` elements deep.
    pub fn at(depth: usize) -> Xml {
        Xml { depth, ..Xml::default() }
    }

    fn start(&mut self, name: &str, attrs: Attrs) {
        for _ in 0..self.depth + self.open.len() {
            self.text.push_str("  ");
        }
        self.text.push('<');
        self.text.push_str(name);
        for (k, v) in attrs {
            self.text.push(' ');
            self.text.push_str(k);
            self.text.push_str("=\"");
            self.text.push_str(&escape(v));
            self.text.push('"');
        }
    }

    pub fn open(&mut self, name: &'static str, attrs: Attrs) {
        self.start(name, attrs);
        self.text.push_str(">\n");
        self.open.push(name);
    }

    /// End the element opened last.
    pub fn close(&mut self) {
        let Some(name) = self.open.pop() else { return };
        for _ in 0..self.depth + self.open.len() {
            self.text.push_str("  ");
        }
        self.text.push_str("</");
        self.text.push_str(name);
        self.text.push_str(">\n");
    }

    /// An element with nothing in it.
    pub fn empty(&mut self, name: &str, attrs: Attrs) {
        self.start(name, attrs);
        self.text.push_str("/>\n");
    }

    /// An element with text in it.
    pub fn leaf(&mut self, name: &str, attrs: Attrs, text: &str) {
        self.start(name, attrs);
        self.text.push('>');
        self.text.push_str(&escape(text));
        self.text.push_str("</");
        self.text.push_str(name);
        self.text.push_str(">\n");
    }

    pub fn number(&mut self, name: &str, n: i64) {
        self.leaf(name, &[], &n.to_string());
    }

    /// Add a fragment written for this depth.
    pub fn raw(&mut self, fragment: &str) {
        self.text.push_str(fragment);
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}
