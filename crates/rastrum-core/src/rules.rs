//! Set and show rules: the elements they name, and what each one accepts.
//!
//! As in Typst, `#set text(size: 9pt)` changes the defaults of all text,
//! `#show tempo: set text(weight: "regular")` styles the text of one element,
//! and `#show mark: box.with(stroke: 1pt)` transforms it. Text is
//! typeset by Typst, so rules on text are kept as Typst source and Typst
//! evaluates them on every text they select. Settings that the engraver needs
//! (`#set beams(thickness: 0.6)`, `#set mark(enclosure: circle)`,
//! `#set page(paper: "a5")`) become style settings instead.
//!
//! The documentation's element reference is generated from [`ELEMENTS`].

use serde::Serialize;

use crate::ast::{Rule, RuleKind, ScopeNode};

/// Something a set or show rule can name.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Element {
    pub name: &'static str,
    /// The text roles it styles (`TextItem::role`); empty for elements the
    /// engraver draws, which only take style settings.
    pub roles: &'static [&'static str],
    /// The style group whose settings it takes by name (`#set beams(thickness: 0.6)`).
    pub group: Option<&'static str>,
    /// More arguments that are style settings: `(argument, style key)`.
    pub settings: &'static [(&'static str, &'static str)],
    /// The rules Rastrum starts with, as `text()` arguments of a show-set
    /// rule: `weight: "bold"` is `#show tempo: set text(weight: "bold")`.
    pub defaults: &'static str,
    pub doc: &'static str,
}

const fn text(name: &'static str, roles: &'static [&'static str], doc: &'static str) -> Element {
    Element { name, roles, group: None, settings: &[], defaults: "", doc }
}

impl Element {
    const fn group(mut self, g: &'static str) -> Self {
        self.group = Some(g);
        self
    }
    const fn settings(mut self, s: &'static [(&'static str, &'static str)]) -> Self {
        self.settings = s;
        self
    }
    const fn defaults(mut self, d: &'static str) -> Self {
        self.defaults = d;
        self
    }
    /// True for text that Typst typesets (rules may take `text()` arguments).
    pub fn is_text(&self) -> bool {
        !self.roles.is_empty()
    }
    /// The style key an argument sets, if it is a style setting.
    pub fn style_key(&self, arg: &str) -> Option<String> {
        if let Some((_, k)) = self.settings.iter().find(|(a, _)| *a == arg) {
            return Some(k.to_string());
        }
        let g = self.group?;
        let key = format!("{g}.{arg}");
        crate::style::Style::keys().contains(&key).then_some(key)
    }
}

/// The header fields of `#set info(…)`.
pub const INFO_FIELDS: &[&str] = crate::parser::HEADER_KEYS;

/// Every element with a name, text elements first.
pub const ELEMENTS: &[Element] = &[
    text("text", &["*"], "Every text in the score: titles, names, marks, lyrics, staff text. Its style settings (`title-size`, `lyric-font`, …) are the `text` style group.").group("text"),
    text("markup", &["expression"], "Staff text: `c4^\"dolce\"`, `#markup[…]` in a part."),
    text("system-text", &["system-text"], "System text: `#markup[…]` in `#global[ … ]` or with `system: true`."),
    text("tempo", &["tempo"], "Tempo marks, `#tempo(4=72)[Andante]`.").settings(&[("metronome-scale", "marks.metronome-scale")]).defaults("weight: \"bold\""),
    text("metronome", &["metronome"], "The metronome mark of a tempo mark (`= 72`), beside its note."),
    text("mark", &["rehearsal"], "Rehearsal marks, `#mark` (or `#rehearsal`), with their enclosure.")
        .settings(&[("enclosure", "marks.rehearsal-enclosure"), ("sequence", "marks.rehearsal-sequence"), ("skip-i", "marks.rehearsal-skip-i"), ("restart", "marks.rehearsal-restart"), ("align", "marks.rehearsal-align")])
        .defaults("weight: \"bold\""),
    text("lyrics", &["lyric"], "Lyrics. Its style settings are the `lyrics` group.").group("lyrics"),
    text("chords", &["chord"], "Chord symbols, written in `#chords[ … ]` lines. Its style settings are the `chords` group.").group("chords"),
    text("instrument-name", &["name"], "Instrument names before the systems; `names` for short. Hide them with `#show names: none`. Its style settings are the `names` group.").group("names"),
    text("bar-numbers", &["measure-number"], "Bar numbers, with their enclosure. Its style settings are the `bar-numbers` group.").group("bar-numbers"),
    text("count", &["count"], "Bar counts over a stretch of music, `#count[ … ]`: (4) (8). Its style settings are the `count` group.").group("count"),
    text("tuplets", &["tuplet"], "Tuplet numbers and ratios. The brackets are drawn by the engraver; their style settings are the `tuplets` group.").group("tuplets").defaults("style: \"italic\""),
    text("volta", &["volta"], "Volta (ending) labels.").defaults("weight: \"bold\""),
    text("ottava", &["ottava"], "Octave line labels (8va, 15mb), when set as text: `#set ottava(label-font: \"text\")`. By default they are glyphs of the music font, which text rules leave alone.").settings(&[("label-font", "clefs.octave-label-font")]).defaults("style: \"italic\""),
    text("player-label", &["label"], "Player labels on condensed staves (`1.`, `2.`, `a2`)."),
    text("cue-label", &["cue-label"], "The name over a cue."),
    text("instrument-change", &["instrument-change"], "The warning in the rests before a player changes instrument, *To Piccolo*: its `supplement` and the new instrument's name. Hide it with `#show instrument-change: none`.")
        .settings(&[("supplement", "instruments.change-supplement"), ("short", "instruments.change-short"), ("staff", "instruments.staff"), ("hide-unused", "instruments.hide-unused")]),
    text("instrument-label", &["instrument-label"], "The new instrument's name above its first note after a change. Hide it with `#show instrument-label: none`."),
    text("tab", &["tab"], "Fret numbers on tab staves. Its style settings are the `tab` group.").group("tab"),
    text("palm-mute", &["palm-mute"], "Palm muting, `#palm-mute[ … ]`: P.M. with its line. The style settings of playing techniques are the `techniques` group.").group("techniques"),
    text("let-ring", &["let-ring"], "*let ring* with its line, `#let-ring[ … ]`.").group("techniques").defaults("style: \"italic\""),
    text("harmonic", &["harmonic"], "The text of pinch harmonics, P.H.").group("techniques"),
    text("bend", &["bend"], "The amounts of string bends (½, full).").group("techniques"),
    text("slide", &["slide"], "Text over slides, `#slide(text: \"gliss.\")`.").group("techniques").defaults("style: \"italic\""),
    text("slur-letter", &["slur-letter"], "H and P over slurs on tab staves (`tab.slur-letters`)."),
    text("tuning", &["tuning"], "Tuning and capo labels of fretted parts."),
    text("fingering", &["fingering"], "Fingerings: `c4-3`, `<c e g>4-135`, `c4-#fingering[♭4]`. What they mean depends on the instrument. Its style settings are the `fingering` group.").group("fingering"),
    text("pluck", &["pluck"], "Right-hand fingers of fretted instruments, `e4+i`. Its style settings are the `pluck` group.").group("pluck").defaults("style: \"italic\""),
    text("string-number", &["string-number"], "String numbers, `c4s3`: circled on fretted instruments, Roman on bowed strings. Its style settings are the `string-number` group.").group("string-number"),
    text("position", &["position"], "Position marks, `#position(3)`. Its style settings are the `position` group.").group("position"),
    text("barre", &["barre"], "Barré labels, `#barre(5)[ … ]`, with their line. Its style settings are the `barre` group.").group("barre"),
    text("sul", &["sul"], "String indications over a passage, `#sul(g)[ … ]`, with their line. Its style settings are the `sul` group.").group("sul").defaults("style: \"italic\""),
    text("line", &["line"], "The text of lines, `#line(text: \"rit.\")[ … ]`: at their start, middle and end. The lines themselves are drawn by the engraver; their style settings are the `lines` group.").group("lines").defaults("style: \"italic\""),
    text("cresc", &["cresc"], "The text of `#cresc` and `#dim`: *cresc.*, *dim.*, *poco a poco* and the texts along their lines. The lines and hairpins are drawn by the engraver; their style settings are the `cresc` group.").group("cresc").defaults("style: \"italic\""),
    text("hand", &["hand"], "Hand marks, `rh` and `lh`. Its style settings are the `hand` group.").group("hand"),
    text("pedals", &["harp-pedals"], "Harp pedal changes written as note names (C♯ F♮). The diagram is drawn by the engraver; its style settings are the `pedals` group.").group("pedals"),
    text("registration", &["registration"], "Organ registrations, `#registration(…)`: one line per division."),
    text("manual", &["manual"], "Organ manual changes, `#manual(gt)`: *Gt.*, *Sw.*."),
    text("stops", &["stops"], "Organ stop changes, `#stops(add: …)`: + Trumpet 8′."),
    text("drawbars", &["drawbars"], "Drawbar registration numbers (88 8000 000) and manual labels. Its style settings are the `drawbars` group.").group("drawbars"),
    text("tacet", &["tacet"], "The word *tacet* on the staff or heading of a movement a player sits out.").defaults("style: \"italic\""),
    text("movement-heading", &["movement-heading"], "A movement's heading (`II. Adagio`). Its style settings are the `movements` group.").group("movements").defaults("weight: \"bold\""),
    text("title", &["title"], "The title in the title block.").defaults("weight: \"bold\""),
    text("subtitle", &["subtitle"], "The subtitle."),
    text("composer", &["composer"], "The composer, right of the title block."),
    text("arranger", &["arranger"], "The arranger, under the composer."),
    text("opus", &["opus"], "The opus number, under the arranger."),
    text("lyricist", &["lyricist"], "The lyricist, left of the title block.").defaults("style: \"italic\""),
    text("poet", &["poet"], "The poet, left of the title block.").defaults("style: \"italic\""),
    text("dedication", &["dedication"], "The dedication, above the title.").defaults("style: \"italic\""),
    text("copyright", &["copyright"], "The copyright line at the foot of the first page."),
    text("instrument", &["instrument", "part-name"], "The `instrument` header field in the title block: left, under the lyricist and poet, and as the part's name in a part score (`part-name`). An instrument change in the music is `#instrument-change(…)`.").defaults("style: \"italic\""),
    // After `instrument`, whose rules reach it too.
    text("part-name", &["part-name"], "The `instrument` header field where it names a part score: at the top left of its first page, in a frame (`page.part-name-border`), and on its title page. Rules for `instrument` apply to it too.").defaults("style: \"normal\""),
    text("running-header", &["running-header"], "The part's name and the title, centred at the top of the pages after the first (`page.running-header`).").defaults("style: \"italic\""),
    text("page-number", &["page-number"], "Page numbers (`page.number-position`)."),
];

/// Typst's `text()` arguments, which `#set text(…)` and show-set rules take.
pub const TEXT_ARGS: &[&str] = &[
    "font", "fallback", "style", "weight", "stretch", "size", "fill", "stroke", "tracking", "spacing", "cjk-latin-spacing",
    "baseline", "overhang", "top-edge", "bottom-edge", "lang", "region", "script", "dir", "hyphenate", "costs", "kerning",
    "alternates", "stylistic-set", "ligatures", "discretionary-ligatures", "historical-ligatures", "number-type",
    "number-width", "slashed-zero", "fractions", "features", "variations",
];

/// Typst's own elements that a show rule may select inside text.
pub const TYPST_SELECTORS: &[&str] = &[
    "strong", "emph", "raw", "link", "sub", "super", "underline", "overline", "strike", "highlight", "smartquote",
    "linebreak", "box", "regex", "math.equation", "smallcaps",
];

/// Style settings whose value is Typst markup: `[Muta in]`, or a quoted
/// string printed as it is.
pub const MARKUP_SETTINGS: &[&str] = &["instruments.change-supplement"];

/// Settings that became rules, and the rule to write instead.
pub const RETIRED_SETTINGS: &[(&str, &str)] = &[
    ("instruments.change-text", "#set instrument-change(supplement: [Take], short: true)"),
    ("instruments.change-warning", "#show instrument-change: none"),
    ("instruments.change-label", "#show instrument-label: none"),
];

/// Elements hidden by a show rule `#show element: none` among `rules`.
pub fn hidden(rules: &[Rule]) -> Vec<String> {
    rules.iter().filter(|r| r.kind == RuleKind::Show && !r.element.is_empty() && r.body.trim() == "none").map(|r| r.element.clone()).collect()
}

/// Other names of elements, as their commands have: `#rehearsal` is `#mark`.
pub const ALIASES: &[(&str, &str)] = &[("rehearsal", "mark"), ("ending", "volta"), ("tablature", "tab"), ("chord-symbol", "chords"), ("finger", "fingering"), ("names", "instrument-name")];

/// The element a rule names, by its name or an alias.
pub fn element(name: &str) -> Option<&'static Element> {
    let name = ALIASES.iter().find(|(a, _)| *a == name).map_or(name, |(_, n)| n);
    ELEMENTS.iter().find(|e| e.name == name)
}

/// The name of every style group, as a set rule names it.
pub fn style_groups() -> Vec<&'static str> {
    crate::style::Style::docs().into_iter().map(|g| g.key).collect()
}

/// Every name a set rule takes: elements, style groups, `page`, `info`, ….
pub fn all_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ELEMENTS.iter().map(|e| e.name).collect();
    for g in style_groups() {
        if !v.contains(&g) {
            v.push(g);
        }
    }
    v.extend(["page", "info", "notation", "engraving"]);
    v
}

/// Quote a plain word where Typst wants a string: `weight: bold` → `"bold"`.
pub fn typst_value(key: &str, v: &str, quoted: bool) -> String {
    let wants_string = matches!(key, "weight" | "font" | "lang" | "region" | "number-type" | "number-width" | "style" | "top-edge" | "bottom-edge" | "script" | "dir");
    let plain = !v.is_empty() && !v.starts_with(['(', '"', '[']) && !v.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.');
    if quoted || (wants_string && plain && v != "auto" && v != "none" && !(key == "dir" && matches!(v, "ltr" | "rtl"))) {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        v.to_string()
    }
}

/// A rule as the host receives it.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RuleOut {
    pub kind: RuleKind,
    /// The element it names (empty for a show rule with a Typst selector).
    pub element: String,
    /// The text roles it applies to; `["*"]` for every text, empty for a show
    /// rule with a Typst selector.
    pub roles: Vec<&'static str>,
    /// A show rule's Typst selector (empty: every text, `#show: it => …`).
    pub selector: String,
    /// `text()` arguments of a set rule, or the transform of a show rule.
    pub body: String,
}

pub fn out(r: &Rule) -> RuleOut {
    let roles = if r.element.is_empty() { vec![] } else { element(&r.element).map(|e| e.roles.to_vec()).unwrap_or_default() };
    RuleOut { kind: r.kind, element: r.element.clone(), roles, selector: r.selector.clone(), body: r.body.clone() }
}

/// The rules Rastrum starts with, before any of the score's.
pub fn defaults() -> Vec<RuleOut> {
    ELEMENTS
        .iter()
        .filter(|e| !e.defaults.is_empty())
        .map(|e| RuleOut { kind: RuleKind::Show, element: e.name.to_string(), roles: e.roles.to_vec(), selector: String::new(), body: format!("set text({})", e.defaults) })
        .collect()
}

/// For every scope id (0, then each node of `scopes`), the rules in effect:
/// `base` (defaults, the work's, the output's and the movement's rules), then
/// the rules in music from the outermost in.
pub fn flatten(base: &[RuleOut], scopes: &[ScopeNode]) -> Vec<Vec<RuleOut>> {
    let mut all = vec![base.to_vec()];
    for n in scopes {
        let mut v = all[n.parent as usize].clone();
        v.push(out(&n.rule));
        all.push(v);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_consistent() {
        let keys = crate::style::Style::keys();
        let groups = style_groups();
        for e in ELEMENTS {
            if let Some(g) = e.group {
                assert!(groups.contains(&g), "{}: no style group {g}", e.name);
            }
            for (_, k) in e.settings {
                assert!(keys.contains(&k.to_string()), "{}: no style setting {k}", e.name);
            }
        }
    }

    #[test]
    fn texts_carry_their_scope() {
        let src = "#show tempo: set text(weight: \"regular\")\n#part(flute)[ #tempo[Lento] c'1 #show markup: set text(fill: red) d1^\"x\" ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        assert_eq!(out.scopes.len(), 2);
        assert_eq!(out.scopes[0].last().unwrap().body, "set text(weight: \"regular\")");
        assert_eq!(out.scopes[1].last().unwrap().body, "set text(fill: red)");
        let texts: Vec<_> = out.systems.iter().flat_map(|s| &s.texts).map(|t| (t.role, t.scope)).collect();
        assert!(texts.contains(&("tempo", 0)) && texts.contains(&("expression", 1)), "{texts:?}");
        // In a work, each movement's scopes follow the work's.
        let src = "#show title: set text(fill: red)\n#movement[ #part(flute)[ c1 ] ]\n#movement[ #part(flute)[ #show markup: set text(fill: blue) c1^\"y\" ] ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        assert_eq!(out.movements.iter().map(|m| m.scope).collect::<Vec<_>>(), vec![1, 3]);
        let t = out.systems.iter().flat_map(|s| &s.texts).find(|t| t.role == "expression").unwrap();
        assert_eq!(out.scopes[t.scope as usize].last().unwrap().body, "set text(fill: blue)");
    }

    #[test]
    fn enclosures_are_part_of_the_text() {
        let src = "#set bar-numbers(show: all, enclosure: circle)\n#part(flute)[ #mark c'1 | d'1 ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        let texts: Vec<_> = out.systems.iter().flat_map(|s| &s.texts).collect();
        let mark = texts.iter().find(|t| t.role == "rehearsal").unwrap();
        assert_eq!(mark.enclosure.as_ref().map(|e| e.shape), Some("box"));
        let bar = texts.iter().find(|t| t.role == "measure-number").unwrap();
        assert_eq!(bar.enclosure.as_ref().map(|e| e.shape), Some("circle"));
        let src = "#set mark(enclosure: none)\n#part(flute)[ #mark c'1 ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        assert!(out.systems.iter().flat_map(|s| &s.texts).all(|t| t.enclosure.is_none()));
    }

    #[test]
    fn values_are_quoted_for_typst() {
        assert_eq!(typst_value("weight", "bold", false), "\"bold\"");
        assert_eq!(typst_value("weight", "600", false), "600");
        assert_eq!(typst_value("fill", "red", false), "red");
        assert_eq!(typst_value("font", "Libertinus Serif", true), "\"Libertinus Serif\"");
        assert_eq!(typst_value("size", "1.2em", false), "1.2em");
    }
}
