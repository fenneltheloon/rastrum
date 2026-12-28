//! Roman numerals as `<harmony>` with `<numeral>`, and figured bass as
//! `<figured-bass>`.

use super::harmony::words;
use super::part::{side, Item, PartWriter, Rank, What};
use super::xml::Xml;
use crate::ast::SymbolKind;
use crate::figured_bass::{self, Figure, Stroke};
use crate::model::EvKind;
use crate::numerals::{self, Numeral, Quality, Reading};
use crate::pitch::{Frac, Mode};

// ── Roman numerals ───────────────────────────────────────────────────────

/// A key named in the analysis: its signature, and whether it is minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Named {
    fifths: i64,
    minor: bool,
}

/// How far accidentals raise what they are on.
fn alter(s: &str) -> i64 {
    s.chars().map(|c| if matches!(c, '#' | '♯') { 1 } else if matches!(c, 'b' | '♭') { -1 } else { 0 }).sum()
}

/// `G`, `f#`: capitals are major keys.
fn named(key: &str) -> Option<Named> {
    let c = key.chars().next()?;
    let step = "fcgdaeb".find(c.to_ascii_lowercase())? as i64 - 1;
    let minor = c.is_ascii_lowercase();
    Some(Named { fifths: step + 7 * alter(&key[1..]) - if minor { 3 } else { 0 }, minor })
}

/// What a numeral is in MusicXML's terms.
struct Terms {
    root: i64,
    /// An alteration that the numeral does not show.
    hidden: i64,
    kind: &'static str,
    inversion: i64,
    /// Degree, alteration, and whether the chord has it already.
    degrees: Vec<(i64, i64, bool)>,
}

/// Read a numeral in a key that is minor or not.
fn terms(n: &Numeral, minor: bool) -> Terms {
    let shown = n.columns.first().filter(|c| !c.parens);
    let figures: Vec<&str> = shown.map_or(vec![], |c| c.figures.iter().map(|f| f.1.as_str()).collect());
    let has = |s: &str| figures.contains(&s);
    let (seventh, inversion) = match figures[..] {
        ["6"] => (false, 1),
        ["6", "4"] => (false, 2),
        ["6", "5"] => (true, 1),
        ["4", "3"] | ["6", "4", "3"] => (true, 2),
        ["2"] | ["4", "2"] | ["6", "4", "2"] => (true, 3),
        _ => (has("7") || has("M7") || has("9"), 0),
    };
    let ninth = has("9");
    let upper = n.base.starts_with(|c: char| c.is_uppercase());
    let plain = n.accidentals.is_empty();
    let degree = ["i", "ii", "iii", "iv", "v", "vi", "vii"].iter().position(|d| *d == n.base.to_lowercase());
    let mut degrees: Vec<(i64, i64, bool)> = vec![];
    for (acc, d) in n.columns.iter().enumerate().flat_map(|(i, c)| c.figures.iter().filter(move |f| c.parens || i == 0 && !f.0.is_empty())) {
        // Figures of an inversion count from its bass, not from the root.
        if let (Ok(d), true) = (d.parse::<i64>(), inversion == 0 || n.columns.iter().any(|c| c.parens)) {
            degrees.push((d, alter(acc), d <= 5 || d == 7 && seventh));
        }
    }
    let (root, hidden, kind) = match (degree, n.base.as_str()) {
        (_, "N") => (2, -1, "Neapolitan"),
        // Named after the raised fourth that their thirds are stacked on.
        (_, "It") => (4, 1, "Italian"),
        (_, "Fr") => (4, 1, "French"),
        (_, "Ger") => (4, 1, "German"),
        (_, "Cad") => (1, 0, if minor { "minor" } else { "major" }),
        (_, "Ct") => (1, 0, if seventh { "diminished-seventh" } else { "diminished" }),
        (d, _) => {
            let d = d.unwrap_or(0) as i64 + 1;
            // In minor, `vi` and `vii` stand on the raised degrees.
            let hidden = (minor && !upper && plain && d >= 6) as i64;
            // A seventh as the key has it is major on these degrees.
            let major_seventh = has("M7") || plain && if minor { matches!(d, 3 | 6) } else { matches!(d, 1 | 4) };
            let kind = match (n.quality, upper, seventh) {
                (Some(Quality::HalfDiminished), ..) => "half-diminished",
                (Some(Quality::Diminished), _, true) => "diminished-seventh",
                (Some(Quality::Diminished), ..) => "diminished",
                (Some(Quality::Augmented), _, true) => "augmented-seventh",
                (Some(Quality::Augmented), ..) => "augmented",
                (None, true, false) => "major",
                (None, false, false) => "minor",
                (None, true, true) if major_seventh => if ninth { "major-ninth" } else { "major-seventh" },
                (None, true, true) => if ninth { "dominant-ninth" } else { "dominant" },
                (None, false, true) if has("M7") => "major-minor",
                (None, false, true) => if ninth { "minor-ninth" } else { "minor-seventh" },
            };
            (d, hidden, kind)
        }
    };
    let inversion = if matches!(kind, "Italian" | "French" | "German") { 0 } else { inversion };
    Terms { root, hidden, kind, inversion, degrees }
}

/// The quality and figures as they are read: `°6/5`, `7(♭9)`.
fn after(n: &Numeral) -> String {
    let mut s = match n.quality {
        Some(Quality::Diminished) => "°",
        Some(Quality::HalfDiminished) => "ø",
        Some(Quality::Augmented) => "+",
        None => "",
    }
    .to_string();
    for c in &n.columns {
        let figures: Vec<String> = c.figures.iter().map(|(a, d)| format!("{}{d}", signs(a))).collect();
        let figures = figures.join(if c.parens { "," } else { "/" });
        s += &match (c.moved, c.parens) {
            (true, _) => format!("–{figures}"),
            (_, true) => format!("({figures})"),
            _ => figures,
        };
    }
    s
}

fn signs(s: &str) -> String {
    s.replace('#', "♯").replace('b', "♭").replace('n', "♮")
}

/// A reading of a numeral. `key`: the key it is in if the analysis named
/// one; `minor`: whether its key is a minor one.
fn reading(x: &mut Xml, r: &Reading, key: Option<Named>, minor: bool, above: bool, staff: Option<&str>) {
    let mut attrs = vec![("placement", side(above))];
    if r.chain.len() > 1 {
        attrs.push(("arrangement", "horizontal"));
    }
    x.open("harmony", &attrs);
    for (i, n) in r.chain.iter().enumerate() {
        // An applied chord is in the key of the chord it goes to.
        let minor = r.chain.get(i + 1).map_or(minor, |to| to.base.starts_with(char::is_lowercase));
        let t = terms(n, minor);
        let (first, last) = (r.parens && i == 0, r.parens && i + 1 == r.chain.len());
        x.open("numeral", &[]);
        x.leaf("numeral-root", &[("text", &format!("{}{}", if first { "(" } else { "" }, n.base))], &t.root.to_string());
        let shown = alter(&n.accidentals);
        if !n.accidentals.is_empty() {
            x.number("numeral-alter", shown);
        } else if t.hidden != 0 {
            x.leaf("numeral-alter", &[("print-object", "no")], &t.hidden.to_string());
        }
        if let Some(k) = key {
            x.open("numeral-key", if r.key.is_some() && i == 0 { &[] } else { &[("print-object", "no")] });
            x.number("numeral-fifths", k.fifths);
            x.leaf("numeral-mode", &[], if k.minor { "minor" } else { "major" });
            x.close();
        }
        x.close();
        x.leaf("kind", &[("text", &format!("{}{}", after(n), if last { ")" } else { "" }))], t.kind);
        if t.inversion > 0 {
            x.number("inversion", t.inversion);
        }
        for (degree, alter, there) in t.degrees {
            // The text of the kind already shows them.
            x.open("degree", &[("print-object", "no")]);
            x.number("degree-value", degree);
            x.number("degree-alter", alter);
            x.leaf("degree-type", &[], if there { "alter" } else { "add" });
            x.close();
        }
    }
    if let Some(s) = staff {
        x.leaf("staff", &[], s);
    }
    x.close();
}

// ── figured bass ─────────────────────────────────────────────────────────

/// What a figure is part of a held line of.
fn extend(hold: bool, held: bool) -> Option<&'static str> {
    match (hold, held) {
        (false, true) => Some("start"),
        (true, true) => Some("continue"),
        (true, false) => Some("stop"),
        _ => None,
    }
}

/// A column of figures.
#[derive(Clone, Debug, Default)]
pub(super) struct Column {
    /// With the part each has in a line that holds it.
    figures: Vec<(Figure, Option<&'static str>)>,
    above: bool,
}

/// MusicXML's name of accidentals or a plus.
fn sign(s: &str) -> Option<&'static str> {
    Some(match signs(s).as_str() {
        "" => return None,
        "♯" => "sharp",
        "♭" => "flat",
        "♮" => "natural",
        "x" => "double-sharp",
        "♯♯" => "sharp-sharp",
        "♭♭" => "flat-flat",
        _ => "plus",
    })
}

impl Column {
    /// Write the column, with the time it takes if its note has others.
    pub fn write(&self, x: &mut Xml, duration: Option<i64>) {
        if self.figures.is_empty() {
            // Time under the note before its first figures.
            x.open("figured-bass", &[("print-object", "no")]);
            x.empty("figure", &[]);
        } else {
            x.open("figured-bass", &[("placement", side(self.above))]);
        }
        for (f, line) in &self.figures {
            if matches!(f, Figure::Blank) {
                x.empty("figure", &[]);
                continue;
            }
            x.open("figure", &[]);
            if let Figure::Sign { before, number, after, stroke, .. } = f {
                let stroke = stroke.map(|s| if s == Stroke::Raised { "back-slash" } else { "slash" });
                // A stroke is a suffix, so an accidental gives way to it.
                let (mut prefix, mut suffix) = (sign(before), sign(after));
                if stroke.is_some() {
                    prefix = prefix.or(suffix);
                    suffix = stroke;
                }
                if let Some(p) = prefix {
                    x.leaf("prefix", &[], p);
                }
                if !number.is_empty() {
                    x.leaf("figure-number", &[], number);
                }
                if let Some(s) = suffix {
                    x.leaf("suffix", &[], s);
                }
            }
            if let Some(l) = line {
                x.empty("extend", &[("type", l)]);
            }
            if let Figure::Sign { open, close, .. } = f {
                match open.or(*close) {
                    Some('(' | ')') => x.empty("level", &[("parentheses", "yes")]),
                    Some(_) => x.empty("level", &[("bracket", "yes")]),
                    None => {}
                }
            }
            x.close();
        }
        if let Some(d) = duration {
            x.number("duration", d);
        }
        x.close();
    }
}

impl PartWriter<'_> {
    /// The numerals or figures of a line: when each is, as written, and
    /// whether it is shown.
    pub(super) fn analysis(&mut self, at: (usize, usize), kind: SymbolKind, line: &[(Frac, &str, bool)], above: bool) {
        let staff = self.staff_no(at.0);
        let mut key: Option<Named> = None;
        let mut before: Vec<Figure> = vec![];
        for (i, &(t, text, shown)) in line.iter().enumerate() {
            let mut x = Xml::at(3);
            if kind == SymbolKind::Figures {
                let Some(figures) = figured_bass::parse(text) else {
                    before.clear();
                    if shown {
                        words(&mut x, text.trim(), &[("font-style", "italic")], above, staff.as_deref());
                        self.item(at.0, at.1, t, Rank::Direction, What::Xml(x.text));
                    }
                    continue;
                };
                let next = line.get(i + 1).filter(|n| n.2).map_or("", |n| n.1);
                // A line starts at a figure, and goes on from a line.
                let there = |row: usize| matches!(before.get(row), Some(Figure::Sign { .. } | Figure::Hold));
                let figures: Vec<Figure> = figures.into_iter().enumerate().map(|(r, f)| if f == Figure::Hold && !there(r) { Figure::Blank } else { f }).collect();
                let rows = figures.iter().enumerate().map(|(r, f)| (f.clone(), if *f == Figure::Blank { None } else { extend(*f == Figure::Hold, figured_bass::holds(next, r)) }));
                let column = Column { figures: rows.collect(), above };
                before = if shown { figures } else { vec![] };
                if shown {
                    self.item(at.0, at.1, t, Rank::Figures, What::Figures(column));
                }
                continue;
            }
            let Some(readings) = numerals::parse(text) else {
                if shown {
                    words(&mut x, text.trim(), &[], above, staff.as_deref());
                    self.item(at.0, at.1, t, Rank::Harmony, What::Xml(x.text));
                }
                continue;
            };
            for r in &readings {
                if let Some(k) = &r.key {
                    key = named(k);
                    if r.chain.is_empty() {
                        words(&mut x, &format!("{}{}:", &k[..1], signs(&k[1..])), &[], above, staff.as_deref());
                        continue;
                    }
                }
                let minor = key.map_or(self.staff(at.0).key_at(t).mode == Mode::Minor, |k| k.minor);
                reading(&mut x, r, key, minor, above, staff.as_deref());
            }
            if shown {
                self.item(at.0, at.1, t, Rank::Harmony, What::Xml(x.text));
            }
        }
    }

    /// Figures belong to the note after them in the file. Those that change
    /// under a note all go before it, each with the time it takes.
    pub(super) fn settle_figures(&self, mi: usize, sp: usize, vi: usize, items: &mut Vec<Item>) {
        let Some(v) = self.staff(sp).voices.get(vi).filter(|_| items.iter().any(|i| i.rank == Rank::Figures)) else { return };
        let (figures, others): (Vec<Item>, Vec<Item>) = std::mem::take(items).into_iter().partition(|i| i.rank == Rank::Figures);
        *items = others;
        let mut figures: Vec<(Frac, Column)> = figures.into_iter().filter_map(|i| if let What::Figures(c) = i.what { Some((i.at, c)) } else { None }).collect();
        figures.sort_by_key(|f| f.0);
        let notes: Vec<(Frac, Frac)> = v.events.iter().filter(|e| e.measure == mi && e.kind != EvKind::Skip).map(|e| (self.warp_at(e.time), self.length(e))).collect();
        let end = |i: usize| notes.get(i + 1).map_or(notes[i].0 + notes[i].1, |n| n.0);
        let mut done = 0;
        for (i, &(start, _)) in notes.iter().enumerate() {
            let last = i + 1 == notes.len();
            let count = figures[done..].iter().take_while(|f| last || f.0 < end(i)).count();
            let mut under = figures[done..done + count].to_vec();
            done += count;
            if under.first().is_some_and(|f| f.0 > start) {
                under.insert(0, (start, Column::default()));
            }
            let timed = under.len() > 1;
            for (k, (at, c)) in under.iter().enumerate() {
                let to = under.get(k + 1).map_or(end(i), |f| f.0);
                let mut x = Xml::at(3);
                c.write(&mut x, (timed && to > *at).then(|| self.ticks(to - *at)));
                items.push(Item { at: start, rank: Rank::Figures, what: What::Xml(x.text) });
            }
        }
        items.extend(figures.drain(done..).map(|(at, c)| Item { at, rank: Rank::Figures, what: What::Figures(c) }));
    }
}
