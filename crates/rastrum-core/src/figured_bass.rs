//! Figured bass: what the text of a `#figured-bass[ … ]` symbol means, and
//! how it is drawn.
//!
//! `<6 4>` is a column of figures, the highest first. A figure is a number
//! with an accidental before or after it (`#6`, `6#`), a `+`, or a stroke
//! through it that raises (`6\`) or lowers (`5/`) it; an accidental alone
//! (`#`) is that of the third. `_` leaves its row empty, and `-` holds the
//! figure that the row had before: a line is drawn from it to here. Figures
//! are drawn as they are written, with the music font's figured bass glyphs.
//!
//! Text that is not figures (`"tasto solo"`) is shown as it is written.

use crate::ast::SymbolKind;
use crate::chord_symbols::{Drawn, Node};
use crate::glyphs::glyph;
use crate::style::FiguredBassStyle;

/// What a row of a column holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Figure {
    Blank,
    Hold,
    Sign {
        before: String,
        number: String,
        after: String,
        stroke: Option<Stroke>,
        /// An opening and a closing parenthesis or bracket.
        open: Option<char>,
        close: Option<char>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Raised,
    Lowered,
}

/// A row as it is drawn: its glyphs at their places, in em of the figures'
/// size (four staff spaces of the music font), y up from the symbol's
/// baseline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub y: f64,
    pub glyphs: Vec<(&'static str, f64)>,
    pub right: f64,
    /// It holds the figure before it.
    pub hold: bool,
    /// The next column holds what this row has.
    pub held: bool,
}

/// Height of a figure, in em.
pub const HEIGHT: f64 = 0.25;

fn is_sign(c: char) -> bool {
    matches!(c, '#' | 'b' | 'n' | 'x' | '♯' | '♭' | '♮' | '+')
}

fn figure(word: &str) -> Option<Figure> {
    match word {
        "_" => return Some(Figure::Blank),
        "-" | "–" | "—" => return Some(Figure::Hold),
        _ => {}
    }
    let mut w = word;
    let open = w.chars().next().filter(|c| matches!(c, '(' | '['));
    w = &w[open.map_or(0, char::len_utf8)..];
    let close = w.chars().last().filter(|c| matches!(c, ')' | ']'));
    w = &w[..w.len() - close.map_or(0, char::len_utf8)];
    let split = |w: &'_ str| w.find(|c| !is_sign(c)).unwrap_or(w.len());
    let (before, rest) = w.split_at(split(w));
    let (number, rest) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
    let (after, rest) = rest.split_at(split(rest));
    let stroke = match rest {
        "" => None,
        "\\" => Some(Stroke::Raised),
        "/" => Some(Stroke::Lowered),
        _ => return None,
    };
    let fits = number.len() <= 2 && number != "0" && !(number.is_empty() && (before.is_empty() || stroke.is_some()));
    fits.then(|| Figure::Sign { before: before.into(), number: number.into(), after: after.into(), stroke, open, close })
}

/// Read the figures of a column, the highest first. `None`: not figures.
pub fn parse(text: &str) -> Option<Vec<Figure>> {
    let v: Option<Vec<Figure>> = text.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(figure).collect();
    v.filter(|v| !v.is_empty())
}

/// Whether `<text>` in a variable is figures, not a chord of notes: `<b>` and
/// `<b d>` are notes.
pub(crate) fn unlike_notes(text: &str) -> bool {
    parse(text).is_some() && !text.split_whitespace().all(|w| w.starts_with(|c| matches!(c, 'a'..='g')) && w[1..].chars().all(|c| "#bnx".contains(c)))
}

/// Whether the figures of `next` hold row `row` of the column before.
pub fn holds(next: &str, row: usize) -> bool {
    parse(next).is_some_and(|v| v.get(row) == Some(&Figure::Hold))
}

fn signs(s: &str) -> Vec<&'static str> {
    let mut v = vec![];
    let mut c = s.chars().peekable();
    while let Some(a) = c.next() {
        let double = c.peek() == Some(&a);
        v.push(match a {
            '#' | '♯' if double => "figbassDoubleSharp",
            'b' | '♭' if double => "figbassDoubleFlat",
            '#' | '♯' => "figbassSharp",
            'b' | '♭' => "figbassFlat",
            'n' | '♮' => "figbassNatural",
            'x' => "figbassDoubleSharp",
            _ => "figbassPlus",
        });
        if double && matches!(a, '#' | '♯' | 'b' | '♭') {
            c.next();
        }
    }
    v
}

fn digits(number: &str, stroke: Option<Stroke>) -> Vec<&'static str> {
    const DIGITS: [&str; 10] = ["figbass0", "figbass1", "figbass2", "figbass3", "figbass4", "figbass5", "figbass6", "figbass7", "figbass8", "figbass9"];
    match (number, stroke) {
        ("2", Some(Stroke::Raised)) => return vec!["figbass2Raised"],
        ("4", Some(Stroke::Raised)) => return vec!["figbass4Raised"],
        ("5", Some(Stroke::Raised)) => return vec!["figbass5Raised1"],
        ("6", Some(Stroke::Raised)) => return vec!["figbass6Raised"],
        ("7", Some(Stroke::Raised)) => return vec!["figbass7Raised1"],
        ("9", Some(Stroke::Raised)) => return vec!["figbass9Raised"],
        ("5", Some(Stroke::Lowered)) => return vec!["figbass5Raised3"],
        ("7", Some(Stroke::Lowered)) => return vec!["figbass7Diminished"],
        _ => {}
    }
    number.bytes().map(|d| DIGITS[(d - b'0') as usize]).collect()
}

fn width(names: &[&'static str]) -> f64 {
    names.iter().map(|g| glyph(g).advance / 4.0).sum()
}

fn plain(f: &Figure) -> String {
    match f {
        Figure::Blank => "_".into(),
        Figure::Hold => "–".into(),
        Figure::Sign { before, number, after, stroke, open, close } => {
            let acc = |s: &str| s.replace('#', "♯").replace('b', "♭").replace('n', "♮");
            let stroke = match stroke {
                Some(Stroke::Raised) => "\\",
                Some(Stroke::Lowered) => "/",
                None => "",
            };
            format!("{}{}{number}{}{stroke}{}", open.map(String::from).unwrap_or_default(), acc(before), acc(after), close.map(String::from).unwrap_or_default())
        }
    }
}

/// Draw a column. `held`: for each row, whether the next column holds it.
/// Below a staff (`above` false) the baseline is that of the highest figure,
/// and above it that of the lowest, so columns line up on the side of the
/// staff. `text_size` is the size of text, in staff spaces.
pub fn render(text: &str, st: &FiguredBassStyle, text_size: f64, above: bool, held: &dyn Fn(usize) -> bool) -> Drawn {
    let size = size(st);
    let Some(figures) = parse(text) else {
        return Drawn::of(SymbolKind::Figures, &[Node::Raise { dy: 0.0, scale: text_size / size, body: vec![Node::Text(text.trim().to_string())] }]);
    };
    let digit = glyph("figbass6").advance / 4.0;
    let pitch = HEIGHT + st.row_gap / size;
    let first = if above { (figures.len() - 1) as f64 * pitch } else { 0.0 };
    let (mut left, mut right) = (0.0f64, digit);
    let mut rows = vec![];
    for (i, f) in figures.iter().enumerate() {
        let mut row = Row { y: first - i as f64 * pitch, hold: *f == Figure::Hold, held: held(i), ..Row::default() };
        if let Figure::Sign { before, number, after, stroke, open, close } = f {
            let gap = st.accidental_gap / size;
            let (mut before, after, number) = (signs(before), signs(after), digits(number, *stroke));
            // An accidental alone stands where a figure would.
            let main = if number.is_empty() { std::mem::take(&mut before) } else { number };
            let w = width(&main);
            let mut x = (digit - w) / 2.0;
            let start = x;
            for g in &main {
                row.glyphs.push((g, x));
                x += glyph(g).advance / 4.0;
            }
            if let (Some(s), true) = (stroke, main.iter().all(|g| !g.ends_with("Diminished") && !g.contains("Raised"))) {
                let g = if *s == Stroke::Raised { "figbassCombiningRaising" } else { "figbassCombiningLowering" };
                let b = glyph(g).bbox;
                row.glyphs.push((g, start + w / 2.0 - (b[0] + b[2]) / 8.0));
            }
            if !after.is_empty() {
                x += gap;
            }
            for g in &after {
                row.glyphs.push((g, x));
                x += glyph(g).advance / 4.0;
            }
            if let Some(c) = close {
                let g = if *c == ')' { "figbassParensRight" } else { "figbassBracketRight" };
                row.glyphs.push((g, x + gap));
                x += gap + glyph(g).advance / 4.0;
            }
            row.right = x;
            // Accidentals and brackets hang left, so the figures line up.
            let mut x = start;
            if !before.is_empty() {
                x -= gap + width(&before);
                let mut at = x;
                for g in &before {
                    row.glyphs.push((g, at));
                    at += glyph(g).advance / 4.0;
                }
            }
            if let Some(c) = open {
                let g = if *c == '(' { "figbassParensLeft" } else { "figbassBracketLeft" };
                x -= gap + glyph(g).advance / 4.0;
                row.glyphs.push((g, x));
            }
            left = left.min(x);
            right = right.max(row.right);
        }
        rows.push(row);
    }
    for r in &mut rows {
        r.right -= left;
        r.glyphs.iter_mut().for_each(|g| g.1 -= left);
    }
    let (top, bottom) = rows.iter().fold((0.0f64, 0.0f64), |(t, b), r| (t.max(r.y + HEIGHT), b.min(r.y)));
    Drawn {
        plain: figures.iter().map(plain).collect::<Vec<_>>().join(" "),
        width: right - left,
        top,
        bottom,
        root_width: digit,
        kind: SymbolKind::Figures,
        lead: -left,
        rows,
        ..Drawn::default()
    }
}

/// The size figures are drawn at: the em of the music font, in staff spaces.
pub fn size(st: &FiguredBassStyle) -> f64 {
    4.0 * st.scale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(s: &str, above: bool) -> Drawn {
        render(s, &FiguredBassStyle::default(), 2.0, above, &|_| false)
    }
    fn names(d: &Drawn) -> Vec<Vec<&'static str>> {
        d.rows.iter().map(|r| r.glyphs.iter().map(|g| g.0).collect()).collect()
    }

    #[test]
    fn figures_and_signs() {
        assert_eq!(names(&draw("6 4", false)), [["figbass6"], ["figbass4"]]);
        assert_eq!(names(&draw("#", false)), [["figbassSharp"]]);
        assert_eq!(names(&draw("b6 4+", false)), [["figbass6", "figbassFlat"], ["figbass4", "figbassPlus"]]);
        assert_eq!(names(&draw("6\\ 5/ 3/", false)), [vec!["figbass6Raised"], vec!["figbass5Raised3"], vec!["figbass3", "figbassCombiningLowering"]]);
        assert_eq!(names(&draw("(6)", false)), [["figbass6", "figbassParensRight", "figbassParensLeft"]]);
        assert_eq!(names(&draw("10 _ -", false)), [vec!["figbass1", "figbass0"], vec![], vec![]]);
    }

    #[test]
    fn columns_line_up_at_the_staff() {
        let y = |s: &str, above| draw(s, above).rows.iter().map(|r| r.y).collect::<Vec<_>>();
        assert_eq!(y("6 4", false)[0], 0.0);
        assert_eq!(y("6 4", true)[1], 0.0);
        // The figures line up whatever hangs left of them.
        let d = draw("6 #4", false);
        assert_eq!(d.rows[0].glyphs[0].1, d.rows[1].glyphs[0].1.max(d.lead));
        assert!(d.lead > 0.0);
    }

    #[test]
    fn what_is_not_figures() {
        for s in ["tasto solo", "", "c e g", "0s6 2s5", "123", "6?", "/"] {
            assert_eq!(parse(s), None, "{s}");
        }
        assert!(unlike_notes("6 4") && unlike_notes("#") && unlike_notes("n6 b"));
        assert!(!unlike_notes("b") && !unlike_notes("b d"));
        assert_eq!(draw("tasto solo", false).plain, "tasto solo");
    }
}
