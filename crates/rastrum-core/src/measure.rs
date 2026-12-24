//! Real widths of text for layout.
//!
//! The engraver has no text fonts: it estimates a text's width from the
//! advance widths of Noto Serif ([`text_width`]). That is right for plain
//! text in the default font, and a guess for everything else: another font,
//! italics, Typst markup (`#smallcaps[…]`, `#h(1em)`, nested functions), show
//! rules. Only the host, Typst, can tell how wide those are. So a host that
//! wants texts to clear each other engraves twice:
//!
//! 1. Engrave, and ask [`text_requests`] which texts to measure: those whose
//!    estimate cannot be relied on.
//! 2. Measure them as they will be typeset, and engrave again with the widths
//!    in [`Options::text_widths`](crate::Options::text_widths).
//!
//! The first engraving is memoized (see [`crate::incremental`]), and a
//! movement is laid out again only when a width differs from its estimate,
//! so the second costs little when the estimates were right.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use serde::Serialize;

use crate::ast::RuleKind;
use crate::incremental::hash128;
use crate::render::{markup_plain, text_width, InlineGlyphs, Output, PageOut, TextItem};
use crate::rules::RuleOut;
use crate::style::Style;
use crate::Options;

/// Roles whose layout does not use measured widths: the spacing of the music
/// is worked out from estimates (lyrics, chord symbols, names), or the text
/// is a few digits or letters.
const ESTIMATED: &[&str] = &[
    "lyric", "chord", "name", "measure-number", "tuplet", "count", "tab", "tuning", "volta", "ottava", "fingering", "pluck", "string-number", "bend", "slide", "slur-letter", "tacet",
];

/// Widths closer to the estimate than this (in staff spaces) change nothing
/// worth laying out again.
const TOLERANCE: f64 = 0.05;

/// A text as it is typeset: everything its width depends on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Text<'a> {
    pub role: &'a str,
    /// "normal", "italic", "bold" or "bold-italic".
    pub style: &'a str,
    pub scope: u32,
    pub text: &'a str,
    pub markup: bool,
    /// More arguments for Typst's `text()`, as in [`TextItem::args`].
    pub args: &'a str,
    pub size: f64,
}

impl<'a> Text<'a> {
    /// Plain text in the upright, regular style.
    pub fn plain(role: &'a str, scope: u32, text: &'a str, size: f64) -> Self {
        Text { role, style: "normal", scope, text, markup: false, args: "", size }
    }

    /// The same text in `style`.
    pub fn styled(self, style: &'a str) -> Self {
        Text { style, ..self }
    }

    /// A text of a line (`#line`, `#cresc`).
    pub fn line(role: &'a str, scope: u32, t: &'a crate::ast::LineText, size: f64) -> Self {
        Text { markup: t.markup, ..Text::plain(role, scope, &t.text, size) }
    }

    pub(crate) fn key(&self) -> Option<u128> {
        (!ESTIMATED.contains(&self.role)).then(|| hash128(&(self.role, self.style, self.scope, self.text, self.markup, self.args, self.size.to_bits())))
    }

    pub fn estimate(&self) -> f64 {
        let bold = self.style.starts_with("bold");
        if self.markup { text_width(&markup_plain(self.text), self.size, bold) } else { text_width(self.text, self.size, bold) }
    }

    /// The width the host measured, if it did.
    pub fn measured(&self) -> Option<f64> {
        WIDTHS.with(|w| {
            let w = w.borrow();
            if w.is_empty() { None } else { w.get(&self.key()?).copied() }
        })
    }

    /// The measured width, else the estimate, in staff spaces.
    pub fn width(&self) -> f64 {
        self.measured().unwrap_or_else(|| self.estimate())
    }
}

thread_local! {
    /// The measured widths of the layout running on this thread.
    static WIDTHS: RefCell<Rc<HashMap<u128, f64>>> = RefCell::default();
}

fn name(key: u128) -> String {
    format!("{key:032x}")
}

/// Run a layout with the measured widths of its options.
pub(crate) fn with_widths<R>(widths: &BTreeMap<String, f64>, f: impl FnOnce() -> R) -> R {
    struct Restore(Rc<HashMap<u128, f64>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            WIDTHS.with(|w| std::mem::swap(&mut *w.borrow_mut(), &mut self.0));
        }
    }
    let map = widths.iter().filter_map(|(k, w)| Some((u128::from_str_radix(k, 16).ok()?, *w))).collect();
    let _restore = Restore(WIDTHS.with(|w| w.replace(Rc::new(map))));
    f()
}

/// A drawn text's key among the host's measurements. `scope` is added to its
/// own: the scopes of a movement follow those of the movements before it.
fn request_key(t: &TextItem, scope: u32) -> Option<u128> {
    Text { role: t.role, style: t.style, scope: t.scope + scope, text: &t.text, markup: t.markup, args: &t.args, size: t.size }.key()
}

/// Lay out one score, with the host's measured widths where they differ from
/// the estimates. `scope` is where the score's rule scopes start in the
/// output's.
pub(crate) fn layout(score: &crate::model::Score, style: &Style, page: &PageOut, opts: &Options, scope: u32) -> Output {
    if opts.text_widths.is_empty() {
        return crate::incremental::layout(score, style, page, opts);
    }
    let mut own = Options { text_widths: BTreeMap::new(), ..opts.clone() };
    let out = crate::incremental::layout(score, style, page, &own);
    // Only this score's texts, so that a text changed in another movement
    // leaves this one's cached layout valid.
    let mut differs = false;
    for t in out.systems.iter().flat_map(|s| &s.texts) {
        let (Some((key, size)), Some(asked)) = (t.probe, request_key(t, scope)) else { continue };
        let Some(w) = opts.text_widths.get(&name(asked)).filter(|w| w.is_finite()) else { continue };
        // An ossia staff is laid out at full size and then reduced.
        let w = w * size / t.size;
        let bold = t.style.starts_with("bold");
        let plain = if t.markup { markup_plain(&t.text) } else { t.text.clone() };
        differs |= (w - text_width(&plain, size, bold)).abs() > TOLERANCE;
        own.text_widths.insert(name(key), w);
    }
    if differs { crate::incremental::layout(score, style, page, &own) } else { out }
}

/// The texts of an engraving for the host to measure, with what it needs to
/// typeset them (the same as in [`Output`]).
#[derive(Clone, Debug, Serialize)]
pub struct TextRequests {
    pub texts: Vec<TextRequest>,
    pub scopes: Vec<Vec<RuleOut>>,
    pub dynamics: BTreeMap<String, InlineGlyphs>,
    pub style: TextOnly,
    pub staff_space_mm: f64,
}

/// The part of the effective style that text is typeset with, where
/// [`Output::style`] has it.
#[derive(Clone, Debug, Serialize)]
pub struct TextOnly {
    pub text: crate::style::TextStyle,
}

/// One text to measure: the fields of a [`TextItem`] that its width depends
/// on. Its width, in staff spaces, goes in
/// [`Options::text_widths`](crate::Options::text_widths) under `key`.
#[derive(Clone, Debug, Serialize)]
pub struct TextRequest {
    pub key: String,
    pub text: String,
    pub size: f64,
    pub style: &'static str,
    pub role: &'static str,
    pub markup: bool,
    pub args: String,
    pub scope: u32,
}

/// The texts of `out` whose width the engraver could only guess, each once.
/// `all`: every text whose layout uses its width, for a host that typesets
/// text in fonts or styles of its own.
pub fn text_requests(out: &Output, all: bool) -> TextRequests {
    let mut seen = std::collections::HashSet::new();
    let defaults = crate::rules::defaults();
    let default_font = out.style.text.font == Style::default().text.font;
    let mut texts = vec![];
    let mut dynamics = BTreeMap::new();
    for sys in &out.systems {
        for t in &sys.texts {
            let Some(key) = request_key(t, 0) else { continue };
            if !all && default_font && estimate_holds(t, out.scopes.get(t.scope as usize).map_or(&[], |v| v), &defaults) {
                continue;
            }
            if seen.insert(key) {
                texts.push(TextRequest { key: name(key), text: t.text.clone(), size: t.size, style: t.style, role: t.role, markup: t.markup, args: t.args.clone(), scope: t.scope });
            }
        }
        dynamics.extend(sys.dynamics.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    TextRequests { texts, scopes: out.scopes.clone(), dynamics, style: TextOnly { text: out.style.text.clone() }, staff_space_mm: out.page.staff_space_mm }
}

/// True if a text in the default font is as wide as its estimate says: plain
/// ASCII, upright, and under no rule but the default ones that make a text
/// bold that the engraver takes to be bold.
fn estimate_holds(t: &TextItem, rules: &[RuleOut], defaults: &[RuleOut]) -> bool {
    let bold = t.style == "bold";
    let applies = |r: &&RuleOut| r.roles.contains(&t.role) || r.roles.contains(&"*") || (r.kind == RuleKind::Show && r.roles.is_empty());
    !t.markup
        && t.args.is_empty()
        && (bold || t.style == "normal")
        && t.text.bytes().all(|b| (b' '..=b'~').contains(&b))
        && rules.iter().filter(applies).all(|r| bold && defaults.contains(r) && r.body.contains("weight: \"bold\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(widths: BTreeMap<String, f64>) -> Options {
        Options { width: Some(100.0), text_widths: widths, ..Default::default() }
    }

    fn engrave(src: &str, widths: BTreeMap<String, f64>) -> Output {
        crate::engrave(src, &opts(widths)).unwrap()
    }

    /// Engrave as a host does, whose font gives a text the width `f`.
    fn measured(src: &str, f: impl Fn(&TextRequest) -> f64) -> Output {
        let req = text_requests(&engrave(src, BTreeMap::new()), false);
        engrave(src, req.texts.iter().map(|t| (t.key.clone(), f(t))).collect())
    }

    fn y(out: &Output, text: &str) -> f64 {
        out.systems.iter().flat_map(|s| s.texts.iter().map(|t| (t, s.staves[0]))).find(|(t, _)| t.text == text).map(|(t, mid)| t.y - mid).unwrap()
    }

    #[test]
    fn only_guesses_are_measured() {
        let asked = |src: &str| text_requests(&engrave(src, BTreeMap::new()), false).texts.into_iter().map(|t| t.text).collect::<Vec<_>>();
        assert_eq!(asked("#tempo(4=60)[Lento] #part(violin)[ c4^\"dolce\" d e f ]"), Vec::<String>::new());
        assert_eq!(asked("#part(violin)[ c4^\"dolce\" d^\"più\" e^#markup[*arco*] f^#markup(style: \"italic\")[sul G] ]").len(), 3);
        assert_eq!(asked("#part(violin)[ #show markup: set text(tracking: 1pt)\n c4^\"dolce\" d e f ]"), ["dolce"]);
        assert_eq!(asked("#set text(font: \"EB Garamond\")\n#tempo[Lento] #part(violin)[ c4^\"dolce\" d e f #lyrics[ a b c d ] ]"), ["dolce", "Lento"]);
        let out = engrave("#part(violin)[ c4^\"dolce\" d e f ]", BTreeMap::new());
        assert_eq!(text_requests(&out, true).texts.len(), 1, "a host with its own fonts measures them all");
    }

    #[test]
    fn staff_texts_stack_by_their_measured_width() {
        let src = "#part(violin)[ b4^#markup[#wide] b^#markup[x] b b ]";
        let level = |o: &Output| (y(o, "#wide") - y(o, "x")).abs() < 0.01;
        assert!(level(&measured(src, |_| 1.0)));
        let wide = measured(src, |t| if t.text == "#wide" { 30.0 } else { 1.0 });
        assert!(y(&wide, "x") < y(&wide, "#wide") - 1.0, "the second text clears the first");
        // The other way: markup estimated too wide leaves no gap.
        let src = "#part(violin)[ b4^#markup[#hide[a long text not shown]] b^#markup[x] b b ]";
        let hidden = "#hide[a long text not shown]";
        let est = engrave(src, BTreeMap::new());
        assert!(y(&est, "x") < y(&est, hidden) - 1.0);
        let real = measured(src, |_| 1.0);
        assert!((y(&real, "x") - y(&real, hidden)).abs() < 0.01);
    }

    #[test]
    fn system_texts_follow_a_measured_tempo() {
        let src = "#set text(font: \"Wide\")\n#global[ #tempo[Lento] #markup[x] s1 ]\n#part(violin)[ c1 ]";
        let x = |o: &Output, s: &str| o.systems[0].texts.iter().find(|t| t.text == s).unwrap().x;
        let out = measured(src, |t| if t.text == "Lento" { 40.0 } else { 1.0 });
        assert!(x(&out, "x") >= x(&out, "Lento") + 40.0, "{} {}", x(&out, "Lento"), x(&out, "x"));
    }

    #[test]
    fn movements_find_their_widths() {
        let m = |t: &str| format!("#movement[ #part(violin)[ #show markup: set text(tracking: {t})\n b4^\"wide\" b^\"x\" b b |. ] ]\n");
        let src = format!("{}{}", m("0pt"), m("9pt"));
        // The same text in two movements, under different rules.
        let out = measured(&src, |t| if t.text == "wide" && t.scope > 2 { 30.0 } else { 1.0 });
        let gap = |s: &crate::SystemOut| {
            let y = |n: &str| s.texts.iter().find(|t| t.text == n).unwrap().y;
            y("wide") - y("x")
        };
        assert!(gap(&out.systems[0]).abs() < 0.01 && gap(&out.systems[1]) > 1.0, "{} {}", gap(&out.systems[0]), gap(&out.systems[1]));
    }

    #[test]
    fn reduced_ossia_texts_keep_their_measured_width() {
        let src = "#part(violin)[ b4 b b b #ossia[ b4^#markup[#wide] b^#markup[x] b b ] | b1 ]";
        let raised = |w: f64| {
            let o = measured(src, |t| if t.text == "#wide" { w } else { 0.5 });
            y(&o, "x") < y(&o, "#wide") - 0.5
        };
        assert!(raised(30.0) && !raised(0.5));
    }

    #[test]
    fn widths_near_the_estimate_change_nothing() {
        let src = "#part(violin)[ c''4^#markup[ab] d e f ]";
        let est = engrave(src, BTreeMap::new());
        let out = measured(src, |t| text_width("ab", t.size, false) + 0.01);
        assert_eq!(est.systems[0].svg, out.systems[0].svg);
    }
}
