//! Roman numerals: what the text of a `#numerals[ … ]` symbol means, and how
//! it is drawn.
//!
//! A numeral is an accidental, the numeral itself (its case is kept: `V`,
//! `vi`), a quality (`°`, `ø`, `+`), figures (`7`, `6/5`, `6/4-5/3`) and what
//! it is applied to (`V7/V`). A key goes before it (`G: V7`) and hangs left of
//! the note, and `|` puts a second reading under the first, for a pivot chord
//! (`vi|G: ii`). It is drawn with the same pieces as chord symbols
//! ([`crate::chord_symbols`]).
//!
//! Text that is not a numeral (`"T"`, `"Sp"`) is shown as it is written, so
//! functional analysis can be written too.

use crate::ast::SymbolKind;
use crate::chord_symbols::{glyphs_used, measure, plain, emit, Drawn, Node, CAP};
use crate::style::NumeralStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Diminished,
    HalfDiminished,
    Augmented,
}

/// Figures over each other, highest first, each with its accidentals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub figures: Vec<(String, String)>,
    /// Written after a `-`: the figures before move to these.
    pub moved: bool,
    pub parens: bool,
}

/// One numeral with its quality and figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numeral {
    pub accidentals: String,
    /// `V`, `ii`, `N`, `Ger`.
    pub base: String,
    pub quality: Option<Quality>,
    pub columns: Vec<Column>,
}

/// A key and a numeral, with what the numeral is applied to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub key: Option<String>,
    /// `V7/V`: V7, then V. Empty for a key on its own.
    pub chain: Vec<Numeral>,
    pub parens: bool,
}

const DEGREES: [&str; 7] = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
/// Chords with names of their own: the Neapolitan, the augmented sixths, the
/// common-tone chords and the cadential six-four.
const NAMED: [&str; 6] = ["Ger", "Cad", "It", "Fr", "Ct", "N"];

fn is_accidental(c: char) -> bool {
    matches!(c, '#' | 'b' | 'n' | '♯' | '♭' | '♮')
}

/// A key before a numeral (`G:`, `f#:`): its name without the colon, and the
/// length of both. Not the `c:` of a repeat barline `c:|`.
pub(crate) fn key_prefix(s: &str) -> Option<(&str, usize)> {
    let first = s.chars().next().filter(|c| matches!(c, 'A'..='G' | 'a'..='g'))?;
    let rest = &s[first.len_utf8()..];
    let end = rest.find(|c: char| !matches!(c, '#' | 'b' | '♯' | '♭'))?;
    let after = rest[end..].strip_prefix(':')?;
    (!after.starts_with(['|', ':'])).then(|| (&s[..first.len_utf8() + end], first.len_utf8() + end + 1))
}

/// Whether a numeral starts here: `V`, `bII`, `#iv`, `N6`, `Ger+6`.
pub(crate) fn starts(s: &str) -> bool {
    let r = s.trim_start_matches(is_accidental);
    r.starts_with(['I', 'V', 'i', 'v']) || NAMED.iter().any(|n| r.starts_with(n))
}

struct Reader<'a>(&'a str);

impl<'a> Reader<'a> {
    fn eat(&mut self, w: &str) -> bool {
        match self.0.strip_prefix(w) {
            Some(r) => {
                self.0 = r;
                true
            }
            None => false,
        }
    }
    fn take(&mut self, f: impl Fn(char) -> bool) -> &'a str {
        let n = self.0.find(|c| !f(c)).unwrap_or(self.0.len());
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }

    /// A figure: `7`, `b9`, `#`, `M7`.
    fn figure(&mut self) -> Option<(String, String)> {
        let before = self.0;
        for w in ["maj7", "M7", "Δ7"] {
            if self.eat(w) {
                return Some((String::new(), "M7".into()));
            }
        }
        let acc = self.take(is_accidental).to_string();
        let two = ["10", "11", "12", "13"].into_iter().find(|n| self.0.starts_with(n));
        let n = match two {
            Some(n) => n.to_string(),
            None => self.0.chars().next().filter(char::is_ascii_digit).map(String::from).unwrap_or_default(),
        };
        if n.is_empty() {
            self.0 = before;
            return None;
        }
        self.0 = &self.0[n.len()..];
        Some((acc, n))
    }

    /// The figures at a chord: `65`, `6/5`, `6/4-5/3`, `7(b9)`.
    fn columns(&mut self) -> Option<Vec<Column>> {
        let mut out: Vec<Column> = vec![];
        let mut moved = false;
        loop {
            if self.eat("(") {
                let figures = self.stack();
                if figures.is_empty() || !self.eat(")") {
                    return None;
                }
                out.push(Column { figures, moved: false, parens: true });
                continue;
            }
            let figures = self.stack();
            if figures.is_empty() {
                return (!moved).then_some(out);
            }
            out.push(Column { figures, moved, parens: false });
            moved = self.eat("-") || self.eat("–");
            if !moved && !self.0.starts_with('(') {
                return Some(out);
            }
        }
    }

    fn stack(&mut self) -> Vec<(String, String)> {
        let mut v = vec![];
        while let Some(f) = self.figure() {
            v.push(f);
            // `6/5`; the slash of `V6/V` is the next numeral's.
            let mut next = Reader(self.0);
            if next.eat("/") && next.figure().is_some() {
                self.eat("/");
            }
        }
        v
    }

    fn numeral(&mut self) -> Option<Numeral> {
        let accidentals = self.take(is_accidental).to_string();
        let base = match NAMED.iter().find(|n| self.0.starts_with(**n)) {
            Some(n) => {
                self.eat(n);
                n.to_string()
            }
            None => {
                let r = self.take(|c| matches!(c, 'I' | 'V' | 'i' | 'v'));
                let same_case = r.chars().all(char::is_uppercase) || r.chars().all(char::is_lowercase);
                if !same_case || !DEGREES.contains(&r.to_lowercase().as_str()) {
                    return None;
                }
                r.to_string()
            }
        };
        let quality = if ["°", "º", "dim", "o"].iter().any(|w| self.eat(w)) {
            Some(Quality::Diminished)
        } else if ["ø", "Ø", "h"].iter().any(|w| self.eat(w)) {
            Some(Quality::HalfDiminished)
        } else if self.eat("+") {
            Some(Quality::Augmented)
        } else {
            None
        };
        Some(Numeral { accidentals, base, quality, columns: self.columns()? })
    }
}

fn reading(text: &str) -> Option<Reading> {
    let text = text.trim();
    let (key, rest) = match key_prefix(text) {
        Some((k, n)) => (Some(k.to_string()), text[n..].trim_start()),
        None => (None, text),
    };
    if rest.is_empty() {
        return key.is_some().then_some(Reading { key, chain: vec![], parens: false });
    }
    let whole = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')'));
    let mut r = Reader(whole.unwrap_or(rest));
    let mut chain = vec![r.numeral()?];
    while r.eat("/") {
        chain.push(r.numeral()?);
    }
    r.0.is_empty().then_some(Reading { key, chain, parens: whole.is_some() })
}

/// Read a numeral, with a second reading after `|` for a pivot chord.
/// `None`: not one Rastrum understands (it is then shown as written).
pub fn parse(text: &str) -> Option<Vec<Reading>> {
    text.split('|').map(reading).collect()
}

fn accidentals(s: &str) -> impl Iterator<Item = Node> + '_ {
    s.chars().map(|c| {
        Node::Glyph(match c {
            '#' | '♯' => "csymAccidentalSharp",
            'n' | '♮' => "csymAccidentalNatural",
            _ => "csymAccidentalFlat",
        })
    })
}

fn figure((acc, n): &(String, String)) -> Vec<Node> {
    accidentals(acc).chain([Node::Text(n.clone())]).collect()
}

struct Ink<'a> {
    st: &'a NumeralStyle,
    /// The size in staff spaces, to turn the style's spaces into em.
    size: f64,
}

impl Ink<'_> {
    fn raised(&self, body: Vec<Node>) -> Node {
        Node::Raise { dy: self.st.superscript_offset / self.size, scale: self.st.script_scale, body }
    }

    /// One figure is a superscript; more are stacked round the middle of the
    /// numeral, as in figured bass.
    fn column(&self, c: &Column, out: &mut Vec<Node>) {
        if c.moved {
            out.push(self.raised(vec![Node::Text("–".into())]));
        }
        if c.parens {
            let mut body = vec![Node::Text("(".into())];
            for (i, f) in c.figures.iter().enumerate() {
                if i > 0 {
                    body.push(Node::Text(",".into()));
                }
                body.extend(figure(f));
            }
            body.push(Node::Text(")".into()));
            out.push(self.raised(body));
            return;
        }
        if let [f] = &c.figures[..] {
            out.push(self.raised(figure(f)));
            return;
        }
        let gap = self.st.figure_gap / self.size;
        let n = c.figures.len() as f64;
        let height = n * CAP * self.st.script_scale + (n - 1.0) * gap;
        out.push(Node::Stack { bottom: CAP / 2.0 - height / 2.0, gap, scale: self.st.script_scale, center: true, lines: c.figures.iter().map(figure).collect() });
    }

    fn numeral(&self, n: &Numeral, out: &mut Vec<Node>) {
        out.extend(accidentals(&n.accidentals));
        let named = NAMED.contains(&n.base.as_str());
        out.push(Node::Text(if self.st.case == "upper" && !named { n.base.to_uppercase() } else { n.base.clone() }));
        out.push(Node::Space(0.03));
        match n.quality {
            Some(Quality::Diminished) => out.push(self.raised(vec![Node::Glyph("csymDiminished")])),
            Some(Quality::HalfDiminished) => out.push(self.raised(vec![Node::Glyph("csymHalfDiminished")])),
            Some(Quality::Augmented) => out.push(self.raised(vec![Node::Text("+".into())])),
            None => {}
        }
        for c in &n.columns {
            self.column(c, out);
        }
    }

    /// The key of a reading (with the gap after it) and its numeral.
    fn reading(&self, r: &Reading) -> (Vec<Node>, Vec<Node>) {
        let (mut key, mut body) = (vec![], vec![]);
        if let Some(k) = &r.key {
            key.push(Node::Text(k[..1].to_string()));
            key.extend(accidentals(&k[1..]));
            key.push(Node::Text(":".into()));
            if !r.chain.is_empty() {
                key.push(Node::Space(self.st.key_gap / self.size));
            }
        }
        if r.parens {
            body.push(Node::Text("(".into()));
        }
        for (i, n) in r.chain.iter().enumerate() {
            if i > 0 {
                body.push(Node::Text("/".into()));
            }
            self.numeral(n, &mut body);
        }
        if r.parens {
            body.push(Node::Text(")".into()));
        }
        (key, body)
    }
}

/// Draw a numeral at `size` staff spaces. The first reading is on the
/// baseline, and the others are under it.
pub fn render(text: &str, st: &NumeralStyle, size: f64) -> Drawn {
    let ink = Ink { st, size };
    let Some(readings) = parse(text) else {
        return Drawn::of(SymbolKind::Numerals, &[Node::Text(text.trim().to_string())]);
    };
    let rows: Vec<_> = readings.iter().map(|r| ink.reading(r)).collect();
    // Keys hang left of the note, so numerals line up under it. A key with no
    // numeral stands at the note itself.
    let lead = rows.iter().zip(&readings).filter(|(_, r)| !r.chain.is_empty()).map(|((k, _), _)| measure(k, 1.0).w).fold(0.0, f64::max);
    let mut nodes = vec![];
    let (mut width, mut core) = (0.0f64, 0.0f64);
    let mut lines: Vec<Vec<Node>> = vec![];
    for ((key, body), r) in rows.into_iter().zip(&readings) {
        let (k, b) = (measure(&key, 1.0).w, measure(&body, 1.0).w);
        let mut line = vec![];
        if !r.chain.is_empty() && lead > k {
            line.push(Node::Space(lead - k));
        }
        line.extend(key);
        line.extend(body);
        core = core.max(if r.chain.is_empty() { k } else { b });
        width = width.max(measure(&line, 1.0).w);
        lines.push(line);
    }
    let pitch = CAP + st.reading_gap / size;
    let mut lines = lines.into_iter();
    let first = lines.next().unwrap_or_default();
    // What is under takes no room on the line, so it goes first.
    for (i, l) in lines.enumerate() {
        nodes.push(Node::Under { dy: pitch * (i + 1) as f64, body: l });
    }
    nodes.extend(first);
    let m = measure(&nodes, 1.0);
    let (mut markup, mut text, mut glyphs) = (String::new(), String::new(), vec![]);
    emit(&nodes, 1.0, &mut markup);
    plain(&nodes, &mut text);
    glyphs_used(&nodes, &mut glyphs);
    Drawn { markup, plain: text, width, top: m.top, bottom: m.bottom, glyphs, root_width: core, kind: SymbolKind::Numerals, lead, rows: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> Reading {
        let mut v = parse(s).unwrap_or_else(|| panic!("`{s}` is not read"));
        assert_eq!(v.len(), 1, "{s}");
        v.remove(0)
    }
    fn figures(s: &str) -> Vec<Vec<String>> {
        one(s).chain[0].columns.iter().map(|c| c.figures.iter().map(|(a, n)| format!("{a}{n}")).collect()).collect()
    }

    #[test]
    fn reads_numerals() {
        assert_eq!(figures("V7"), [["7"]]);
        assert_eq!(figures("V6/5"), [["6", "5"]]);
        assert_eq!(figures("V65"), figures("V6/5"));
        assert_eq!(figures("V6/4-5/3"), [["6", "4"], ["5", "3"]]);
        assert_eq!(figures("V7(b9)"), [["7"], ["b9"]]);
        assert_eq!(figures("IVmaj7"), [["M7"]]);
        for (s, q) in [("viio7", Quality::Diminished), ("vii°7", Quality::Diminished), ("iiø6/5", Quality::HalfDiminished), ("III+", Quality::Augmented)] {
            assert_eq!(one(s).chain[0].quality, Some(q), "{s}");
        }
        let n = &one("bVI").chain[0];
        assert_eq!((n.accidentals.as_str(), n.base.as_str()), ("b", "VI"));
        assert_eq!(one("#ivø7").chain[0].base, "iv");
        assert_eq!(one("Ger+6").chain[0].base, "Ger");
    }

    #[test]
    fn applied_chords_keys_and_pivots() {
        let bases = |s: &str| one(s).chain.iter().map(|n| n.base.clone()).collect::<Vec<_>>();
        assert_eq!(bases("V6/5/V"), ["V", "V"]);
        assert_eq!(bases("viio7/bVI"), ["vii", "VI"]);
        assert_eq!(one("f#: i").key.as_deref(), Some("f#"));
        assert_eq!(one("Bb:").chain, []);
        let v = parse("vi|G: ii").unwrap();
        assert_eq!((v[0].key.as_deref(), v[1].key.as_deref()), (None, Some("G")));
        assert!(one("(V7)").parens);
    }

    #[test]
    fn what_is_not_a_numeral() {
        for s in ["IIII", "iV", "T", "V6-", "V/", "V7x", "c:|", "VX", "V(", ""] {
            assert_eq!(parse(s), None, "{s}");
        }
        assert_eq!(render("Sp", &Default::default(), 2.4).plain, "Sp");
    }

    #[test]
    fn numerals_line_up_under_the_note() {
        let st = NumeralStyle::default();
        assert_eq!(render("V7", &st, 2.4).lead, 0.0);
        assert!(render("G: V7", &st, 2.4).lead > 1.0);
        let pivot = render("vi|G: ii", &st, 2.4);
        assert!(pivot.lead > 1.0 && pivot.bottom < -1.0, "{pivot:?}");
    }
}
