//! Reads the shorthand. It is forgiving about how the numbers are set apart,
//! since every publisher does that differently, and says what it made of
//! anything that can be read in more than one way.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use super::names::{find, plain, suggest, Found};
use super::{sort, Player, PRESETS};

/// What the shorthand says.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    /// The players, in score order.
    pub players: Vec<Player>,
    /// What was assumed or left out.
    pub notes: Vec<String>,
    /// The first thing that could not be read. The players are those of the rest.
    pub trouble: Option<Trouble>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub message: String,
    /// Where in the text.
    pub at: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(String),
    Word(String),
    Open,
    Close,
    /// `.` `,` or `;`: between instruments.
    Dot,
    /// `-`, `/`, `|` or a new line: between families.
    Dash,
    Slash,
    Line,
    Plus,
    Eq,
    Star,
    Amp,
    Colon,
}

#[derive(Clone, Debug)]
struct Tok {
    t: T,
    at: Range<usize>,
    /// Whether a space is before it.
    spaced: bool,
}

/// No section has more players than this, and most typing errors do.
const MOST: usize = 40;

fn scan(text: &str) -> Result<Vec<Tok>, Trouble> {
    let mut out: Vec<Tok> = vec![];
    let mut spaced = false;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let mut take = |ok: fn(char) -> bool| {
            let mut s = c.to_string();
            while let Some((_, c)) = it.next_if(|(_, c)| ok(*c)) {
                s.push(c);
            }
            s
        };
        let t = match c {
            '\n' => T::Line,
            c if c.is_whitespace() => {
                spaced = true;
                continue;
            }
            '0'..='9' => T::Num(take(|c| c.is_ascii_digit())),
            c if c.is_alphabetic() || c == '♭' => T::Word(take(|c| c.is_alphabetic() || matches!(c, '♭' | '\'' | '’'))),
            '(' | '[' => T::Open,
            ')' | ']' => T::Close,
            '.' | ',' | ';' => T::Dot,
            '-' | '–' | '—' | '−' => T::Dash,
            '|' => T::Line,
            '/' => T::Slash,
            '+' => T::Plus,
            '=' => T::Eq,
            '*' => T::Star,
            '&' => T::Amp,
            ':' => T::Colon,
            c => return Err(Trouble { message: format!("`{c}` has no meaning here"), at: i..i + c.len_utf8() }),
        };
        let end = it.peek().map_or(text.len(), |p| p.0);
        out.push(Tok { t, at: i..end, spaced });
        spaced = false;
    }
    inner_slashes(&mut out);
    Ok(out)
}

/// In `2/2/2/2 - 4/2/3/1` the slashes stand between instruments, not
/// families: there is another sign for those, and none for these.
fn inner_slashes(toks: &mut [Tok]) {
    let mut depth = 0;
    let outer: Vec<usize> = (0..toks.len())
        .filter(|&k| {
            match toks[k].t {
                T::Open => depth += 1,
                T::Close => depth -= 1,
                _ => {}
            }
            depth == 0
        })
        .collect();
    let is = |t: &T| outer.iter().any(|&k| toks[k].t == *t);
    if (is(&T::Dash) || is(&T::Line)) && !is(&T::Dot) {
        outer.into_iter().filter(|&k| toks[k].t == T::Slash).collect::<Vec<_>>().into_iter().for_each(|k| toks[k].t = T::Dot);
    }
}

/// `III` → 3.
fn roman(s: &str) -> Option<usize> {
    (1..=20).find(|n| rastrum_core::work::roman(*n) == s)
}

/// The voices of `SSATBarB`, from high to low.
fn voicing(s: &str) -> Option<Vec<&'static str>> {
    let mut rest = s;
    let mut out: Vec<(usize, &'static str)> = vec![];
    while !rest.is_empty() {
        let voices = [("Bar", 5, "baritone"), ("Br", 5, "baritone"), ("Mez", 1, "mezzo-soprano"), ("Mz", 1, "mezzo-soprano"), ("Ct", 3, "countertenor"), ("S", 0, "soprano"), ("M", 1, "mezzo-soprano"), ("A", 2, "alto"), ("T", 4, "tenor"), ("B", 6, "bass")];
        let (word, place, id) = voices.into_iter().find(|v| rest.starts_with(v.0))?;
        if out.last().is_some_and(|l| l.0 > place) {
            return None;
        }
        out.push((place, id));
        rest = &rest[word.len()..];
    }
    Some(out.into_iter().map(|v| v.1).collect())
}

/// What a name in the text is.
enum Item {
    Inst(&'static str),
    Missing,
    /// A bass or guitar whose kind the rest of the ensemble decides.
    Bass,
    Guitar,
    Strings,
    Rhythm,
    Saxes,
    Reed(&'static str),
    Voices(Vec<&'static str>),
    Choir,
    Divided,
    Solo,
    Preset(&'static str),
    Noise,
}

fn classify(name: &str, raw: &str, plural: bool) -> Option<Item> {
    Some(match name {
        "str" | "strs" | "strings" | "string" | "string section" | "archi" | "cordes" | "streicher" | "strgs" | "strg" => Item::Strings,
        "rhythm" | "rhythm section" | "rhy" | "rh" | "rhtm" => Item::Rhythm,
        "sax" | "saxes" | "saxs" | "saxophone" | "saxophones" | "reeds" | "sx" => Item::Saxes,
        "reed" | "rd" => Item::Reed("Reed"),
        "ww" | "woodwind" => Item::Reed("Woodwind"),
        "choir" | "chorus" | "coro" | "chor" | "mixed choir" | "mixed chorus" => Item::Choir,
        "div" | "divisi" | "divided" => Item::Divided,
        "solo" | "soli" | "solos" | "soloist" | "soloists" => Item::Solo,
        "and" | "with" | "for" | "players" | "player" | "orchestra" | "optional" | "opt" | "min" | "a cappella" => Item::Noise,
        "bass" | "basses" => Item::Bass,
        "gtr" | "gtrs" | "guitar" | "guitars" => Item::Guitar,
        _ => {
            static TITLES: LazyLock<HashMap<String, &str>> = LazyLock::new(|| PRESETS.iter().filter(|p| p.title != "Piano").map(|p| (plain(p.title.split(" (").next().unwrap_or(p.title)), p.shorthand)).collect());
            if let Some(shorthand) = TITLES.get(name) {
                return Some(Item::Preset(shorthand));
            }
            // Capitals only: `tba` is a tuba.
            if raw.chars().filter(|c| c.is_uppercase()).count() > 1 || raw.len() == 1 && raw != name {
                if let Some(v) = voicing(raw) {
                    return Some(Item::Voices(v));
                }
            }
            match find(name, plural)? {
                Found::Id(id) => Item::Inst(id),
                Found::Missing => Item::Missing,
            }
        }
    })
}

/// The longest name that starts at `i`, and where the text goes on.
fn item(toks: &[Tok], i: usize) -> Option<(Item, usize)> {
    let T::Word(first) = &toks.get(i)?.t else { return None };
    let mut ends = vec![(plain(first), first.clone(), i + 1, false)];
    let (mut words, mut raw, mut at, mut dashed) = (first.clone(), first.clone(), i + 1, false);
    while ends.len() < 5 {
        let dash = matches!(toks.get(at), Some(Tok { t: T::Dash, spaced: false, .. }));
        let next = at + dash as usize;
        let Some(Tok { t: T::Word(w), spaced, .. }) = toks.get(next) else { break };
        if dash && *spaced {
            break;
        }
        dashed |= dash;
        words = format!("{words} {w}");
        raw = format!("{raw} {w}");
        at = next + 1;
        ends.push((plain(&words), raw.clone(), at, dashed));
    }
    ends.into_iter().rev().find_map(|(name, raw, end, dashed)| {
        // `bass-drums` are two players of a band; `bass-drum` is one instrument.
        Some((classify(&name, &raw, !dashed)?, end))
    })
}

/// The instrument that players of `id` double on when only `d1` or `+1` says so.
fn usual_double(id: &str) -> Option<&'static str> {
    Some(match id {
        "flute" => "piccolo",
        "oboe" => "english-horn",
        "clarinet" => "bass-clarinet",
        "bassoon" => "contrabassoon",
        "trumpet" => "cornet",
        "tuba" => "euphonium",
        _ => return None,
    })
}

/// The saxophones of a section of this size.
fn saxes(n: usize) -> Vec<&'static str> {
    let (a, t, b) = ("alto-sax", "tenor-sax", "baritone-sax");
    match n {
        0 => vec![],
        1 => vec![a],
        2 => vec![a, t],
        3 => vec![a, t, b],
        4 => vec![a, a, t, b],
        n => [vec![a; 2], vec![t; n - 3], vec![b]].concat(),
    }
}

/// The trombones of a big band: the last of four or more is a bass trombone.
fn trombones(n: usize) -> Vec<&'static str> {
    let mut v = vec!["trombone"; n];
    if n > 3 {
        v[n - 1] = "bass-trombone";
    }
    v
}

fn rhythm(n: usize) -> Vec<&'static str> {
    let all = ["jazz-guitar", "piano", "double-bass", "drums"];
    match n {
        1 => vec!["piano"],
        2 => vec!["piano", "double-bass"],
        3 => all[1..].to_vec(),
        _ => all.to_vec(),
    }
}

const NO_NAME: &str = "It is not clear what this number counts: name the instrument after it, as in `2 hp`";

const STRINGS: [&str; 5] = ["violin", "violin", "viola", "cello", "double-bass"];

/// The numbers of one family.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    Winds,
    Brass,
    After,
}

struct Reader<'a> {
    toks: &'a [Tok],
    i: usize,
    out: Reading,
    section: Section,
    /// How many of the family's numbers were read.
    slot: usize,
    /// Whether numbers were read since the last family began.
    counted: bool,
    /// The code of a wind band: saxophones with the woodwinds, trumpets first.
    band: bool,
    /// The players the last item gave, and what they play.
    last: Range<usize>,
    /// The next item is of soloists; until the family ends, after `soli:`.
    solo: Option<bool>,
    choirs: Vec<Range<usize>>,
    basses: Vec<usize>,
    guitars: Vec<usize>,
}

/// Read an ensemble from the shorthand.
pub fn read(text: &str) -> Reading {
    let toks = match scan(text) {
        Ok(t) => t,
        Err(trouble) => return Reading { trouble: Some(trouble), ..Default::default() },
    };
    let mut r = Reader {
        toks: &toks,
        i: 0,
        out: Reading::default(),
        section: Section::Winds,
        slot: 0,
        counted: false,
        band: false,
        last: 0..0,
        solo: None,
        choirs: vec![],
        basses: vec![],
        guitars: vec![],
    };
    r.band = r.numbers(0).0 == 5 && r.next_family(0).is_some_and(|n| r.numbers(n).0 == 5);
    if !r.big_band() {
        r.all();
    }
    r.finish()
}

impl Reader<'_> {
    fn t(&self, i: usize) -> Option<&T> {
        self.toks.get(i).map(|t| &t.t)
    }

    /// The tokens from `i` to the end of the family, without what is in
    /// parentheses.
    fn family(&self, i: usize) -> Vec<usize> {
        let mut depth = 0;
        let mut out = vec![];
        for k in i..self.toks.len() {
            match self.toks[k].t {
                T::Open => depth += 1,
                T::Close => depth -= 1,
                T::Dash | T::Slash | T::Line if depth <= 0 => break,
                _ if depth <= 0 => out.push(k),
                _ => {}
            }
        }
        out
    }

    fn next_family(&self, i: usize) -> Option<usize> {
        let mut depth = 0;
        (i..self.toks.len()).find(|&k| {
            match self.toks[k].t {
                T::Open => depth += 1,
                T::Close => depth -= 1,
                _ => {}
            }
            depth <= 0 && matches!(self.toks[k].t, T::Dash | T::Slash | T::Line)
        }).map(|k| k + 1)
    }

    /// How many numbers without a name the family at `i` has, and whether
    /// they are set apart by full stops or commas.
    fn numbers(&self, i: usize) -> (usize, bool) {
        let f = self.family(i);
        let bare = |k: usize| matches!(self.t(k), Some(T::Num(_))) && !(k > 0 && (matches!(self.t(k - 1), Some(T::Plus)) || !self.toks[k].spaced && matches!(self.t(k - 1), Some(T::Word(_)))));
        let named = |k: usize| matches!(self.toks.get(k + 1), Some(Tok { t: T::Word(w), spaced: false, .. }) if w != "d");
        let all: Vec<usize> = f.iter().copied().filter(|&k| bare(k) && !named(k)).collect();
        let dotted = all.windows(2).any(|w| f.iter().any(|&k| w[0] < k && k < w[1] && self.toks[k].t == T::Dot));
        (all.len(), dotted)
    }

    fn note(&mut self, s: impl Into<String>) {
        let s = s.into();
        if !self.out.notes.contains(&s) {
            self.out.notes.push(s);
        }
    }

    fn trouble(&mut self, at: Range<usize>, message: impl Into<String>) {
        if self.out.trouble.is_none() {
            self.out.trouble = Some(Trouble { message: message.into(), at });
        }
    }

    fn push(&mut self, ids: &[&'static str]) {
        let from = self.out.players.len();
        let solo = self.solo.is_some();
        self.out.players.extend(ids.iter().map(|id| Player { solo, ..Player::new(id) }));
        self.last = from..self.out.players.len();
        if self.solo == Some(false) {
            self.solo = None;
        }
    }

    /// A number, unless it is too large for a section.
    fn count(&mut self, digits: &str, at: Range<usize>) -> usize {
        match digits.parse() {
            Ok(n) if n <= MOST => n,
            _ => {
                self.trouble(at, format!("{digits} players of one instrument are too many"));
                0
            }
        }
    }

    // ── Big bands ───────────────────────────────────────────────────────

    /// `5.4.4.4`, `5/4/4/4`, `544` or `8&5`: saxophones, trumpets, trombones
    /// and rhythm. Numbers are read so only if nothing else is counted.
    fn big_band(&mut self) -> bool {
        let named = match item(self.toks, 0) {
            Some((Item::Preset(p), end)) if p == "5.4.4.4" => end + matches!(self.t(end), Some(T::Colon)) as usize,
            _ => 0,
        };
        if let [Some(T::Num(brass)), Some(T::Amp), Some(T::Num(reeds))] = [self.t(named), self.t(named + 1), self.t(named + 2)] {
            let (Ok(brass @ 2..=10), Ok(reeds @ 1..=8)) = (brass.parse::<usize>(), reeds.parse()) else { return false };
            let tbns = brass / 2;
            self.note(format!("{brass}&{reeds}: {brass} brass ({} trumpets and {tbns} trombones) and {reeds} saxophones, with a rhythm section", brass - tbns));
            self.sections(reeds, brass - tbns, tbns, 4);
            self.i = named + 3;
            self.all();
            return true;
        }
        let mut n: Vec<usize> = vec![];
        let (mut k, mut slashes) = (named, true);
        while let Some(T::Num(d)) = self.t(k) {
            if d.len() == 1 {
                n.push(d.parse().unwrap_or(0));
            } else if n.is_empty() && matches!(d.len(), 3 | 4) {
                n = d.bytes().map(|b| (b - b'0') as usize).collect();
                slashes = false;
                k += 1;
                break;
            } else {
                return false;
            }
            k += 1;
            if matches!(self.t(k), Some(T::Dot | T::Slash | T::Dash)) && matches!(self.t(k + 1), Some(T::Num(_))) {
                slashes &= self.t(k) == Some(&T::Slash);
                k += 1;
            }
        }
        // `5 sax`, or the woodwinds of an orchestra that has more.
        let counts = matches!(self.toks.get(k), Some(Tok { t: T::Word(_) | T::Open | T::Plus | T::Star, spaced: false, .. }));
        let orchestra = (k..self.toks.len()).any(|j| {
            matches!(self.t(j), Some(T::Num(d)) if d.len() > 2) || matches!(item(self.toks, j), Some((Item::Strings, _))) || matches!(item(self.toks, j), Some((Item::Inst("timpani" | "horn" | "harp"), _)))
        });
        if !matches!(n.len(), 3 | 4) || counts || orchestra || !(named > 0 || slashes || n[0] == 5) {
            return false;
        }
        let four = n.get(3).copied();
        // `5.4.4 + rhythm` names what a fourth number would count.
        let rest = (k..self.toks.len()).any(|j| matches!(item(self.toks, j), Some((Item::Rhythm, _))));
        let players = four.unwrap_or(if rest { 0 } else { 4 });
        if named == 0 {
            self.note("Read as a big band: saxophones, trumpets, trombones and rhythm section");
        }
        self.sections(n[0], n[1], n[2], players);
        self.i = k;
        self.section = Section::After;
        self.all();
        true
    }

    fn sections(&mut self, sax: usize, tpt: usize, tbn: usize, players: usize) {
        self.push(&saxes(sax));
        self.push(&vec!["trumpet"; tpt]);
        self.push(&trombones(tbn));
        if players > 0 {
            self.push(&rhythm(players));
        }
    }

    // ── Everything else ─────────────────────────────────────────────────

    fn all(&mut self) {
        let mut star = false;
        while let Some(tok) = self.toks.get(self.i).cloned() {
            match tok.t {
                T::Dot | T::Amp => self.i += 1,
                T::Dash | T::Slash | T::Line => {
                    self.i += 1;
                    self.solo = None;
                    if std::mem::take(&mut self.counted) {
                        self.next_section();
                    }
                }
                T::Star => {
                    self.i += 1;
                    star = true;
                    continue;
                }
                T::Plus => {
                    self.i += 1;
                    self.plus();
                }
                T::Num(d) => {
                    self.number(&d, tok.at);
                    if star {
                        if let Some(p) = self.out.players[self.last.clone()].last_mut() {
                            if let Some(id) = usual_double(p.instrument) {
                                p.doubles.push(id);
                                let what = plain(p.instrument().name);
                                self.note(format!("* says that a player of the {what}s doubles, but not on what: taken as the {}", plain(rastrum_core::instruments::lookup(id).map_or(id, |i| i.name))));
                            }
                        }
                    }
                }
                T::Word(_) => self.named(None),
                T::Open | T::Close | T::Eq | T::Colon => {
                    self.i += 1;
                    self.trouble(tok.at, "An instrument or a number is missing before this");
                }
            }
            star = false;
        }
    }

    fn next_section(&mut self) {
        self.slot = 0;
        self.section = if self.section == Section::Winds { Section::Brass } else { Section::After };
    }

    /// After `+`: `2+1` adds a player of the section's other instrument, and
    /// `timp+3` percussionists. `+picc` is an instrument like any other.
    fn plus(&mut self) {
        let Some(Tok { t: T::Num(d), at, .. }) = self.toks.get(self.i).cloned() else { return };
        if item(self.toks, self.i + 1).is_some() {
            return;
        }
        self.i += 1;
        let n = self.count(&d, at.clone());
        match self.out.players[self.last.clone()].last().map(|p| p.instrument) {
            Some("timpani") => self.push(&vec!["percussion"; n]),
            Some(id) if usual_double(id).is_some() => self.push(&vec![usual_double(id).unwrap_or(id); n]),
            _ => self.trouble(at, "It is not clear what this number adds: name the instrument, as in `+picc`"),
        }
    }

    /// How many numbers the family being read has, and their instruments.
    fn slots(&self) -> &'static [&'static str] {
        match (self.section, self.band) {
            (Section::Winds, _) => &["flute", "oboe", "clarinet", "bassoon", "alto-sax"],
            (Section::Brass, true) => &["trumpet", "horn", "trombone", "euphonium", "tuba"],
            (Section::Brass, false) => &["horn", "trumpet", "trombone", "tuba"],
            (Section::After, _) => &[],
        }
    }

    fn number(&mut self, digits: &str, at: Range<usize>) {
        let i = self.i;
        // `1st violin`.
        let ordinal = matches!(self.toks.get(i + 1), Some(Tok { t: T::Word(w), spaced: false, .. }) if matches!(w.as_str(), "st" | "nd" | "rd" | "th"));
        if ordinal {
            self.i += 2;
            return self.named(None);
        }
        let d = matches!((self.t(i + 1), self.t(i + 2)), (Some(T::Word(w)), Some(T::Num(_))) if w == "d");
        let spaced = self.toks.get(i + 1).is_some_and(|t| t.spaced);
        let expected = self.counted && self.slot < self.slots().len().min(4);
        if !d && digits.len() < 3 && !(spaced && expected) && item(self.toks, i + 1).is_some() {
            self.i += 1;
            let n = self.count(digits, at);
            return self.named(Some(n));
        }
        // Not `4.2.3.1` as one family after another without a mark between.
        if self.counted && self.slot >= self.slots().len().min(if self.band { 5 } else { 4 }) && (self.numbers(i).0 > 1 || digits.len() > 2) {
            self.next_section();
        }
        self.i += 1;
        if self.section == Section::After {
            return self.string_sizes(i, at);
        }
        if !self.counted && self.section == Section::Winds && !self.out.players.is_empty() && digits.len() < 3 && self.numbers(self.start(i)).0 == 1 {
            return self.trouble(at, NO_NAME);
        }
        self.counted = true;
        let (_, dotted) = self.numbers(self.start(i));
        // The clarinets and saxophones of a band, one figure for each size.
        if self.band && dotted && digits.len() > 1 && self.section == Section::Winds && matches!(self.slot, 2 | 4) {
            self.sizes(digits, at);
            self.slot += 1;
        } else {
            let each: Vec<String> = if dotted { vec![digits.into()] } else { digits.chars().map(String::from).collect() };
            for n in each {
                let Some(id) = self.slots().get(self.slot).copied() else {
                    let family = if self.section == Section::Winds { "woodwinds" } else { "brass" };
                    return self.trouble(at, format!("One number too many for the {family}"));
                };
                self.slot += 1;
                let n = self.count(&n, at.clone());
                if id == "alto-sax" { self.push(&saxes(n)) } else { self.push(&vec![id; n]) }
            }
        }
        self.suffixes();
    }

    /// Where the family that has the token `i` starts.
    fn start(&self, i: usize) -> usize {
        let mut depth = 0;
        (0..i).rev().find(|&k| {
            match self.toks[k].t {
                T::Close => depth += 1,
                T::Open => depth -= 1,
                _ => {}
            }
            depth == 0 && matches!(self.toks[k].t, T::Dash | T::Slash | T::Line)
        }).map_or(0, |k| k + 1)
    }

    /// `131111`: E♭, B♭, alto, bass, contra-alto and contrabass clarinets.
    /// `211`: alto, tenor and baritone saxophones.
    fn sizes(&mut self, digits: &str, at: Range<usize>) {
        let ids: &[&'static str] = match (self.slot, digits.len()) {
            (2, 2) => &["clarinet", "bass-clarinet"],
            (2, 3) => &["clarinet-eb", "clarinet", "bass-clarinet"],
            (2, 4) => &["clarinet-eb", "clarinet", "alto-clarinet", "bass-clarinet"],
            (2, 5) => &["clarinet-eb", "clarinet", "alto-clarinet", "bass-clarinet", "contrabass-clarinet"],
            (2, 6) => &["clarinet-eb", "clarinet", "alto-clarinet", "bass-clarinet", "contra-alto-clarinet", "contrabass-clarinet"],
            (4, 2) => &["alto-sax", "tenor-sax"],
            (4, 3) => &["alto-sax", "tenor-sax", "baritone-sax"],
            (4, 4) => &["soprano-sax", "alto-sax", "tenor-sax", "baritone-sax"],
            _ => return self.trouble(at, "Too many figures for one section"),
        };
        let all: Vec<&'static str> = digits.bytes().zip(ids).flat_map(|(n, id)| vec![*id; (n - b'0') as usize]).collect();
        self.push(&all);
    }

    /// Numbers after the brass are the strings, if there are five.
    fn string_sizes(&mut self, i: usize, at: Range<usize>) {
        let f = self.family(i);
        let nums: Vec<&str> = f.iter().filter_map(|&k| if let T::Num(d) = &self.toks[k].t { Some(d.as_str()) } else { None }).collect();
        let sizes: Vec<u16> = match &nums[..] {
            [one] if one.len() == 5 => one.bytes().map(|b| (b - b'0') as u16).collect(),
            five if five.len() == 5 => five.iter().filter_map(|d| d.parse().ok()).collect(),
            _ => vec![],
        };
        if sizes.len() != 5 || self.out.players.iter().any(|p| p.instrument == "viola") {
            return self.trouble(at, NO_NAME);
        }
        self.i = f.last().map_or(i + 1, |k| k + 1);
        self.strings(&sizes);
    }

    fn strings(&mut self, sizes: &[u16]) {
        let from = self.out.players.len();
        for (k, id) in STRINGS.into_iter().enumerate() {
            let size = sizes.get(k).copied();
            if size != Some(0) {
                self.out.players.push(Player { count: size, ..Player::new(id) });
            }
        }
        self.last = from..self.out.players.len();
        self.solo = None;
    }

    /// What stands after a number or a name: `(III=picc)`, `[1.2/pic]`, `d2`.
    fn suffixes(&mut self) {
        loop {
            match self.toks.get(self.i).cloned() {
                Some(Tok { t: T::Open, at, .. }) => {
                    let inside = self.inside();
                    self.doubles(inside, at);
                }
                Some(Tok { t: T::Word(w), spaced: false, at }) if w == "d" && matches!(self.t(self.i + 1), Some(T::Num(_))) => {
                    let Some(T::Num(d)) = self.t(self.i + 1).cloned() else { return };
                    self.i += 2;
                    let n = self.count(&d, at.clone());
                    let players = &mut self.out.players[self.last.clone()];
                    let from = players.len().saturating_sub(n);
                    match players.first().map(|p| usual_double(p.instrument)) {
                        Some(Some(id)) => players[from..].iter_mut().for_each(|p| p.doubles.push(id)),
                        Some(None) => self.note(format!("What d{d} doubles on was left out: it has no usual instrument that Rastrum knows")),
                        None => {}
                    }
                }
                _ => return,
            }
        }
    }

    /// Step over parentheses, and give the place of what is in them.
    fn inside(&mut self) -> Range<usize> {
        let from = self.i + 1;
        let mut depth = 0;
        while let Some(t) = self.t(self.i) {
            match t {
                T::Open => depth += 1,
                T::Close => depth -= 1,
                _ => {}
            }
            self.i += 1;
            if depth == 0 {
                return from..self.i - 1;
            }
        }
        let at = self.toks[from - 1].at.clone();
        self.trouble(at, "This parenthesis is not closed");
        from..self.i
    }

    /// An instrument inside parentheses. `Eb` and `A` are clarinets there.
    fn other(&mut self, i: usize, principal: &str) -> (Option<&'static str>, usize) {
        let word = match self.t(i) {
            Some(T::Word(w)) => plain(w),
            _ => String::new(),
        };
        let short = match (principal, word.as_str()) {
            (p, "eb" | "es") if p.starts_with("clarinet") => Some("clarinet-eb"),
            (p, "a") if p.starts_with("clarinet") => Some("clarinet-a"),
            (p, "bb" | "b") if p.starts_with("clarinet") => Some("clarinet"),
            (p, "bass") if p.starts_with("clarinet") => Some("bass-clarinet"),
            (p, "c") if p.starts_with("trumpet") => Some("trumpet-c"),
            _ => None,
        };
        match item(self.toks, i) {
            // `Eb clarinet` in full is a longer name.
            Some((Item::Inst(id), end)) if short.is_none() || end > i + 1 => (Some(id), end),
            _ if short.is_some() => (short, i + 1),
            Some((Item::Bass, end)) => (Some("double-bass"), end),
            Some((Item::Guitar, end)) => (Some("guitar"), end),
            Some((Item::Missing, end)) => {
                self.missing(i, end);
                (None, end)
            }
            Some((Item::Noise | Item::Solo, end)) => (None, end),
            _ => {
                self.unknown(i);
                (None, i + 1)
            }
        }
    }

    fn missing(&mut self, i: usize, end: usize) {
        let words: Vec<&str> = self.toks[i..end].iter().filter_map(|t| if let T::Word(w) = &t.t { Some(w.as_str()) } else { None }).collect();
        self.note(format!("Rastrum does not have this instrument yet, so it is left out: {}", words.join(" ")));
    }

    fn unknown(&mut self, i: usize) {
        let tok = self.toks[i].clone();
        if let T::Word(w) = tok.t {
            let help = suggest(&plain(&w)).map(|s| format!(". Did you mean {s}?")).unwrap_or_default();
            self.trouble(tok.at, format!("No instrument is called “{w}”{help}"));
        } else {
            self.trouble(tok.at, "An instrument is missing here");
        }
    }

    /// Say which of the last players double, and on what.
    fn doubles(&mut self, inside: Range<usize>, at: Range<usize>) {
        let players = self.last.clone();
        let of = |r: &Reader, i: usize| if i < inside.end { r.toks.get(i).map(|t| t.t.clone()) } else { None };
        let Some(principal) = self.out.players[players.clone()].first().map(|p| p.instrument) else {
            // Nobody plays, as in `0(…)`.
            return;
        };
        let number = |t: Option<T>| match t {
            Some(T::Num(d)) => d.parse().ok(),
            Some(T::Word(w)) => roman(&w),
            _ => None,
        };
        // `2(8)`: two parts for eight players.
        if inside.len() == 1 {
            if let Some(T::Num(d)) = of(self, inside.start) {
                return self.note(format!("({d}) is taken as the number of players who share the parts, which stay {}", players.len()));
            }
        }
        // `[1.2.3/pic]`, Daniels's: every player, and after a slash what else
        // they play. A name without a number is a player of that alone.
        let next = of(self, inside.start + 1);
        let daniels = matches!(of(self, inside.start), Some(T::Num(d)) if d == "1") && matches!(next, Some(T::Dot | T::Slash));
        if daniels {
            let (mut i, mut p) = (inside.start, players.start);
            while i < inside.end {
                match of(self, i) {
                    Some(T::Slash) => {
                        let (id, end) = self.other(i + 1, principal);
                        if let (Some(id), Some(player)) = (id, self.out.players[..players.end].get_mut(p)) {
                            player.doubles.push(id);
                        }
                        i = end;
                    }
                    Some(T::Dot) => {
                        p += 1;
                        i += 1;
                    }
                    Some(T::Word(_)) => {
                        let (id, end) = self.other(i, principal);
                        if let (Some(id), Some(player)) = (id, self.out.players[..players.end].get_mut(p)) {
                            player.instrument = id;
                        }
                        i = end;
                    }
                    // The player's number, or the second piccolo of `pic2`.
                    _ => i += 1,
                }
            }
            return;
        }
        // From the last player up: Gould, p. 530.
        let mut free = players.end;
        // The players that `III=` or `II,III=` names.
        let mut named: Vec<usize> = vec![];
        let mut i = inside.start;
        while i < inside.end {
            // `II,III=`: numbers up to an equals sign.
            let mut k = i;
            let mut numbers = vec![];
            while let Some(n) = number(of(self, k)) {
                numbers.push(n);
                k += 1;
                if matches!(of(self, k), Some(T::Dot | T::Plus | T::Amp | T::Slash)) && number(of(self, k + 1)).is_some() {
                    k += 1;
                }
            }
            if !numbers.is_empty() && matches!(of(self, k), Some(T::Eq)) {
                named = numbers;
                if let Some(n) = named.iter().find(|n| **n > players.len() || **n == 0) {
                    let message = format!("There is no player {n} here: the number before counts {}", players.len());
                    self.trouble(self.toks[i].at.clone(), message);
                }
                i = k + 1;
                continue;
            }
            match of(self, i) {
                Some(T::Dot | T::Slash | T::Plus | T::Amp | T::Eq | T::Dash) => i += 1,
                t => {
                    // `(2pic)`: two of them.
                    let count = if let Some(T::Num(d)) = t {
                        i += 1;
                        d.parse::<usize>().unwrap_or(1)
                    } else {
                        1
                    };
                    if i >= inside.end {
                        self.trouble(at.clone(), "An instrument is missing after the number");
                        return;
                    }
                    let (id, end) = self.other(i, principal);
                    // `pic1`, `pic2`: which piccolo it is.
                    i = end + matches!(self.toks.get(end), Some(Tok { t: T::Num(_), spaced: false, .. })) as usize;
                    let Some(id) = id else { continue };
                    if !named.is_empty() {
                        for n in &named {
                            if let Some(p) = self.out.players[players.clone()].get_mut(n - 1) {
                                p.doubles.push(id);
                            }
                        }
                        continue;
                    }
                    for _ in 0..count.min(players.len()) {
                        if free == players.start {
                            free = players.end;
                        }
                        free -= 1;
                        self.out.players[free].doubles.push(id);
                    }
                }
            }
        }
    }

    // ── Names ───────────────────────────────────────────────────────────

    fn named(&mut self, count: Option<usize>) {
        let start = self.i;
        let Some((what, end)) = item(self.toks, start) else {
            self.unknown(start.min(self.toks.len().saturating_sub(1)));
            self.i += 1;
            return;
        };
        self.i = end;
        let n = count.unwrap_or(1);
        match what {
            Item::Noise => {}
            Item::Missing => {
                self.missing(start, end);
                if self.t(self.i) == Some(&T::Open) {
                    self.inside();
                }
            }
            Item::Inst("percussion") => self.percussion(n),
            // `T+2`: Thompson's timpani.
            Item::Voices(_) if matches!(self.t(start), Some(T::Word(w)) if w == "T") && matches!((self.t(end), self.t(end + 1)), (Some(T::Plus), Some(T::Num(_)))) => self.push(&["timpani"]),
            Item::Inst(id) => self.instrument(id, n),
            Item::Bass => {
                self.instrument("bass", n);
                self.basses.extend(self.last.clone());
            }
            Item::Guitar => {
                self.instrument("guitar", n);
                self.guitars.extend(self.last.clone());
            }
            Item::Strings => {
                let mut inside = self.i..self.i;
                if self.t(self.i) == Some(&T::Open) {
                    inside = self.inside();
                } else if matches!(self.t(self.i), Some(T::Num(_))) {
                    // `strings 8.6.4.4.2`.
                    let end = (self.i..=self.toks.len()).find(|k| !matches!(self.t(*k), Some(T::Num(_) | T::Dot | T::Dash))).unwrap_or(self.toks.len());
                    inside = self.i..end;
                    self.i = end;
                }
                let nums: Vec<String> = self.toks[inside.clone()].iter().filter_map(|t| if let T::Num(d) = &t.t { Some(d.clone()) } else { None }).collect();
                let sizes: Vec<u16> = match &nums[..] {
                    [one] if one.len() > 2 => one.bytes().map(|b| (b - b'0') as u16).collect(),
                    all => all.iter().filter_map(|d| d.parse().ok()).collect(),
                };
                if sizes.len() > 5 || sizes.len() == 1 {
                    self.trouble(self.toks[inside.start].at.clone(), "Say how many play in each section: first and second violins, violas, cellos and basses, as in `str(8.6.4.4.2)`");
                }
                self.strings(&sizes[..sizes.len().min(5)]);
            }
            Item::Rhythm => self.push(&rhythm(count.unwrap_or(4))),
            Item::Saxes => {
                // `sax(AATTB)` names them.
                let named = match (self.t(self.i), self.t(self.i + 1), self.t(self.i + 2)) {
                    (Some(T::Open), Some(T::Word(w)), Some(T::Close)) => voicing(w),
                    _ => None,
                };
                if let Some(v) = named {
                    self.i += 3;
                    self.sax_voices(&v);
                } else {
                    self.push(&saxes(n));
                }
            }
            Item::Reed(label) => self.reed(label, start),
            Item::Voices(v) => {
                if let Some((Item::Saxes, end)) = item(self.toks, self.i) {
                    self.i = end;
                    return self.sax_voices(&v);
                }
                for _ in 0..n.clamp(1, 8) {
                    let solo = self.solo;
                    self.push(&v);
                    if v.len() > 1 && solo.is_none() {
                        self.choirs.push(self.last.clone());
                    } else {
                        self.solo = solo;
                    }
                }
                if self.solo == Some(false) {
                    self.solo = None;
                }
            }
            Item::Choir => {
                let voices = (0..self.toks.len()).any(|k| matches!(item(self.toks, k), Some((Item::Voices(v), _)) if v.len() > 1));
                if !voices {
                    self.note("A choir without its voices is taken as SATB");
                    self.push(&["soprano", "alto", "tenor", "bass"]);
                }
            }
            Item::Divided => {
                if self.choirs.last() == Some(&self.last) {
                    // `SATB divisi` is SSAATTBB.
                    let two: Vec<Player> = self.out.players[self.last.clone()].iter().flat_map(|p| [p.clone(), p.clone()]).collect();
                    self.out.players.truncate(self.last.start);
                    self.out.players.extend(two);
                    self.last.end = self.out.players.len();
                    if let Some(c) = self.choirs.last_mut() {
                        *c = self.last.clone();
                    }
                    self.note("Divisi: every voice of the choir is written in two parts");
                }
            }
            Item::Solo => {
                match self.toks.get(self.i) {
                    Some(Tok { t: T::Colon, .. }) => {
                        self.i += 1;
                        self.solo = Some(true);
                    }
                    Some(Tok { t: T::Word(_) | T::Num(_), .. }) => self.solo = Some(false),
                    // After the name: `SATB soli`.
                    _ => {
                        let last = self.last.clone();
                        self.out.players[last.clone()].iter_mut().for_each(|p| p.solo = true);
                        self.choirs.retain(|c| *c != last);
                    }
                }
            }
            Item::Preset(shorthand) => {
                let r = read(shorthand);
                let from = self.out.players.len();
                self.out.players.extend(r.players);
                self.last = from..self.out.players.len();
            }
        }
    }

    fn sax_voices(&mut self, voices: &[&'static str]) {
        let all: Vec<&'static str> = voices
            .iter()
            .map(|v| match *v {
                "soprano" => "soprano-sax",
                "tenor" => "tenor-sax",
                "baritone" | "bass" => "baritone-sax",
                _ => "alto-sax",
            })
            .collect();
        self.push(&all);
    }

    fn instrument(&mut self, id: &'static str, n: usize) {
        // `hp(2)` and `timp(2)` count players too.
        let mut n = n;
        if let (Some(T::Open), Some(T::Num(d)), Some(T::Close)) = (self.t(self.i), self.t(self.i + 1).cloned(), self.t(self.i + 2)) {
            n = self.count(&d, self.toks[self.i + 1].at.clone());
            self.i += 3;
        }
        self.push(&vec![id; n]);
        // `vn1` and `Violin I` are one player each.
        let at = |r: &Reader, i: usize| match r.toks.get(i) {
            Some(Tok { t: T::Num(d), .. }) if d.len() == 1 => true,
            Some(Tok { t: T::Word(w), .. }) => roman(w).is_some(),
            _ => false,
        };
        if n == 1 && at(self, self.i) && !matches!(self.t(self.i + 1), Some(T::Word(_))) {
            let word = matches!(self.t(self.i), Some(T::Word(_)));
            self.i += 1;
            // `Violins I, II`.
            while word && matches!(self.t(self.i), Some(T::Dot | T::Amp | T::Plus | T::Slash)) && matches!(self.t(self.i + 1), Some(T::Word(w)) if roman(w).is_some()) {
                self.i += 2;
                let last = self.last.clone();
                self.push(&[id]);
                self.last.start = last.start;
            }
        }
        self.suffixes();
    }

    /// `perc`, `4perc`, `perc(4)`, `2perc(3)`, `perc(4):crot/tam-t`.
    fn percussion(&mut self, n: usize) {
        let mut n = n;
        let (mut list, mut others) = (false, None);
        while self.t(self.i) == Some(&T::Open) {
            let at = self.toks[self.i].at.clone();
            let inside = self.inside();
            // `perc(4)(II=pf)`: one who also plays the piano.
            if inside.clone().any(|k| self.t(k) == Some(&T::Eq)) {
                others = Some((inside, at));
                continue;
            }
            match self.t(inside.start).cloned() {
                Some(T::Num(d)) if inside.len() == 1 => n = self.count(&d, at),
                _ => list = true,
            }
        }
        if self.t(self.i) == Some(&T::Colon) {
            list = true;
            while !matches!(self.t(self.i), None | Some(T::Dash | T::Line)) {
                self.i += 1;
            }
        }
        if list {
            self.note("What the percussionists play is not read: each gets a percussion staff");
        }
        self.push(&vec!["percussion"; n]);
        if let Some((inside, at)) = others {
            self.doubles(inside, at);
        }
    }

    /// `Reed 1 (fl, picc, cl)` or `Reed 1: fl/picc/cl`: a player with a book
    /// of instruments.
    fn reed(&mut self, label: &str, start: usize) {
        let number = match self.t(self.i) {
            Some(T::Num(d)) => d.parse().ok(),
            Some(T::Word(w)) => roman(w),
            _ => None,
        };
        let at = self.toks[start].at.clone();
        let Some(number) = number else {
            return self.trouble(at, "Number the reed books, as in `Reed 1 (fl, picc)`");
        };
        self.i += 1;
        let inside = match self.t(self.i) {
            Some(T::Open) => self.inside(),
            Some(T::Colon) => {
                let from = self.i + 1;
                let next = |k: usize| matches!(item(self.toks, k), Some((Item::Reed(_), _)));
                self.i = (from..self.toks.len()).find(|&k| matches!(self.toks[k].t, T::Dash | T::Line) || next(k)).unwrap_or(self.toks.len());
                from..self.i
            }
            _ => return self.trouble(at, format!("Say what {label} {number} plays, as in `{label} {number} (fl, picc)`")),
        };
        let mut all = vec![];
        let mut i = inside.start;
        while i < inside.end {
            if matches!(self.toks[i].t, T::Word(_)) {
                let (id, end) = self.other(i, all.first().copied().unwrap_or(""));
                all.extend(id);
                i = end;
            } else {
                i += 1;
            }
        }
        let Some((first, rest)) = all.split_first() else { return };
        self.push(&[first]);
        if let Some(p) = self.out.players.last_mut() {
            p.doubles = rest.to_vec();
            p.name = Some(format!("{label} {number}"));
        }
    }

    fn finish(mut self) -> Reading {
        let has = |ids: &[&str], but: &[usize]| self.out.players.iter().enumerate().any(|(i, p)| !but.contains(&i) && ids.contains(&p.instrument));
        // Which bass and which guitar: those of the company they are in.
        let band = has(&["drums"], &[]);
        let jazz = band && has(&["alto-sax", "tenor-sax", "trumpet", "trombone", "vibraphone", "double-bass"], &[]);
        let singers = has(&["soprano", "mezzo-soprano", "alto", "tenor", "baritone", "countertenor", "bass"], &self.basses);
        let bass = if jazz { "double-bass" } else if band || !self.guitars.is_empty() && !singers { "bass-guitar" } else if singers { "bass" } else { "double-bass" };
        let guitar = if jazz { "jazz-guitar" } else if band { "electric-guitar" } else { "guitar" };
        for i in std::mem::take(&mut self.basses) {
            self.out.players[i].instrument = bass;
        }
        for i in std::mem::take(&mut self.guitars) {
            self.out.players[i].instrument = guitar;
        }
        if self.choirs.len() > 1 {
            for (c, r) in self.choirs.iter().enumerate() {
                self.out.players[r.clone()].iter_mut().for_each(|p| p.choir = c as u8 + 1);
            }
        }
        for p in &mut self.out.players {
            let own = p.instrument;
            let mut seen = vec![own];
            p.doubles.retain(|d| !seen.contains(d) && { seen.push(d); true });
        }
        sort(&mut self.out.players);
        self.out
    }
}
