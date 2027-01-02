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

use std::borrow::Cow;
use std::collections::HashMap;

use serde::Serialize;

use crate::ast::{Rule, RuleKind, ScopeNode};
use crate::render::{Output, TextItem};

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
    /// What a show rule can select its texts by, besides `text` (see
    /// [`Element::fields`]): `#show lyrics.where(verse: 2): …`.
    #[serde(rename = "fields")]
    own_fields: &'static [Field],
    pub doc: &'static str,
}

/// A field of the texts of an element, for `.where(…)`.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
    /// A value as an example, as it is written.
    pub example: &'static str,
    pub doc: &'static str,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldKind {
    Int,
    Bool,
    /// Text in quotes; one word may go without them.
    Text,
    /// One of these words.
    Word(&'static [&'static str]),
}

impl FieldKind {
    pub fn describe(&self) -> String {
        match self {
            FieldKind::Int => "a whole number".into(),
            FieldKind::Bool => "`true` or `false`".into(),
            FieldKind::Text => "text in quotes".into(),
            FieldKind::Word(w) => {
                let (last, rest) = w.split_last().expect("a word");
                format!("{} or `{last}`", rest.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", "))
            }
        }
    }
}

/// The value of a field.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldValue {
    Int(i64),
    Bool(bool),
    Text(Cow<'static, str>),
}

impl From<String> for FieldValue {
    fn from(s: String) -> Self {
        FieldValue::Text(Cow::Owned(s))
    }
}

impl Field {
    /// A value as written in `.where(name: value)`, `None` if it is of
    /// another kind.
    pub fn read(&self, v: &str, quoted: bool) -> Option<FieldValue> {
        let text = || FieldValue::from(v.to_string());
        let plain = !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        match self.kind {
            FieldKind::Int => v.parse().ok().filter(|_| !quoted).map(FieldValue::Int),
            FieldKind::Bool => v.parse().ok().filter(|_| !quoted).map(FieldValue::Bool),
            FieldKind::Text => (quoted || plain).then(text),
            FieldKind::Word(w) => w.contains(&v).then(text),
        }
    }
}

const fn field(name: &'static str, kind: FieldKind, example: &'static str, doc: &'static str) -> Field {
    Field { name, kind, example, doc }
}

/// The field every engraved text has.
const TEXT_FIELD: Field = field("text", FieldKind::Text, "\"dolce\"", "What it says, without its formatting.");
const BPM: Field = field("bpm", FieldKind::Text, "72", "The number of its metronome mark.");
const PLACEMENT: Field = field("placement", FieldKind::Word(&["above", "below", "auto"]), "above", "The side it is written on: `^\"…\"` is `above`, `_\"…\"` is `below`, neither is `auto`.");

/// The texts of the page: the title block, headers and footers and movement
/// headings, which the page lays out rather than the engraver. Rules in music
/// do not reach them, and they have no `text` field.
pub const PAGE_TEXTS: &[&str] = &[
    "movement-heading", "title", "subtitle", "composer", "arranger", "opus", "lyricist", "poet", "dedication", "copyright", "instrument", "part-name", "running-header", "page-number",
];

const fn text(name: &'static str, roles: &'static [&'static str], doc: &'static str) -> Element {
    Element { name, roles, group: None, settings: &[], defaults: "", own_fields: &[], doc }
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
    const fn fields_of(mut self, f: &'static [Field]) -> Self {
        self.own_fields = f;
        self
    }
    /// What `.where(…)` can select the element's texts by.
    pub fn fields(&self) -> impl Iterator<Item = &'static Field> {
        // `text` itself is Typst's element, with Typst's fields.
        let engraved = self.is_text() && self.name != "text" && !PAGE_TEXTS.contains(&self.name);
        self.own_fields.iter().chain(engraved.then_some(&TEXT_FIELD))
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
    text("markup", &["expression"], "Staff text: `c4^\"dolce\"`, `#markup[…]` in a part.")
        .fields_of(&[PLACEMENT]),
    text("system-text", &["system-text"], "System text: `#markup[…]` in `#global[ … ]` or with `system: true`.")
        .fields_of(&[PLACEMENT]),
    text("tempo", &["tempo"], "Tempo marks, `#tempo(4=72)[Andante]`.").settings(&[("metronome-scale", "marks.metronome-scale")]).defaults("weight: \"bold\"")
        .fields_of(&[BPM]),
    text("metronome", &["metronome"], "The metronome mark of a tempo mark (`= 72`), beside its note.")
        .fields_of(&[BPM]),
    text("mark", &["rehearsal"], "Rehearsal marks, `#mark` (or `#rehearsal`), with their enclosure.")
        .settings(&[("enclosure", "marks.rehearsal-enclosure"), ("sequence", "marks.rehearsal-sequence"), ("skip-i", "marks.rehearsal-skip-i"), ("restart", "marks.rehearsal-restart"), ("align", "marks.rehearsal-align")])
        .defaults("weight: \"bold\""),
    text("lyrics", &["lyric"], "Lyrics. Its style settings are the `lyrics` group.").group("lyrics")
        .fields_of(&[field("verse", FieldKind::Int, "2", "The verse, counted from 1 in the order of the staff's `#lyrics` blocks.")]),
    text("chords", &["chord"], "Chord symbols, written in `#chords[ … ]` lines. Hide them with `#show chords: none`. Its style settings are the `chords` group.").group("chords"),
    text("numerals", &["numeral"], "Roman numerals, written in `#numerals[ … ]` lines and as `#numeral[…]` on notes. Hide them with `#show numerals: none`. Its style settings are the `numerals` group.").group("numerals"),
    text("figured-bass", &["figured-bass"], "The words of a figured bass, `\"tasto solo\"`. The figures are glyphs of the music font, which text rules leave alone; their style settings are the `figured-bass` group. Hide both with `#show figured-bass: none`.").group("figured-bass").defaults("style: \"italic\""),
    text("instrument-name", &["name"], "Instrument names before the systems; `names` for short. Hide them with `#show names: none`. Its style settings are the `names` group.").group("names")
        .fields_of(&[
            field("part", FieldKind::Text, "\"violin1\"", "The part's label."),
            field("short", FieldKind::Bool, "true", "Whether it is the short name, as on the systems after the first."),
        ]),
    text("bar-numbers", &["measure-number"], "Bar numbers, with their enclosure. Its style settings are the `bar-numbers` group.").group("bar-numbers")
        .fields_of(&[field("number", FieldKind::Int, "1", "The bar's number.")]),
    text("count", &["count"], "Bar counts over a stretch of music, `#count[ … ]`: (4) (8). Its style settings are the `count` group.").group("count")
        .fields_of(&[field("number", FieldKind::Int, "8", "The count.")]),
    text("tuplets", &["tuplet"], "Tuplet numbers and ratios. The brackets are drawn by the engraver; their style settings are the `tuplets` group.").group("tuplets").defaults("style: \"italic\"")
        .fields_of(&[
            field("actual", FieldKind::Int, "3", "The notes in the tuplet: 3 in 3:2."),
            field("normal", FieldKind::Int, "2", "The notes they are played in the time of: 2 in 3:2."),
        ]),
    text("volta", &["volta"], "Volta (ending) labels.").defaults("weight: \"bold\""),
    text("ottava", &["ottava"], "Octave line labels (8va, 15mb), when set as text: `#set ottava(label-font: \"text\")`. By default they are glyphs of the music font, which text rules leave alone.").settings(&[("label-font", "clefs.octave-label-font")]).defaults("style: \"italic\"")
        .fields_of(&[field("octaves", FieldKind::Int, "1", "As in `#ottava(1)`: 1 for 8va, -1 for 8vb, 2 for 15ma, -2 for 15mb.")]),
    text("player-label", &["label"], "Player labels on condensed staves (`1.`, `2.`, `a2`)."),
    text("cue-label", &["cue-label"], "The name over a cue."),
    text("instrument-change", &["instrument-change"], "The warning in the rests before a player changes instrument, *To Piccolo*: its `supplement` and the new instrument's name. Hide it with `#show instrument-change: none`.")
        .settings(&[("supplement", "instruments.change-supplement"), ("short", "instruments.change-short"), ("staff", "instruments.staff"), ("hide-unused", "instruments.hide-unused")]),
    text("instrument-label", &["instrument-label"], "The new instrument's name above its first note after a change. Hide it with `#show instrument-label: none`."),
    text("tab", &["tab"], "Fret numbers on tab staves. Its style settings are the `tab` group.").group("tab")
        .fields_of(&[
            field("string", FieldKind::Int, "1", "The string, counted from the highest."),
            field("fret", FieldKind::Int, "0", "The fret, counted from the capo; dead notes have none."),
        ]),
    text("palm-mute", &["palm-mute"], "Palm muting, `#palm-mute[ … ]`: P.M. with its line. The style settings of playing techniques are the `techniques` group.").group("techniques"),
    text("let-ring", &["let-ring"], "*let ring* with its line, `#let-ring[ … ]`.").group("techniques").defaults("style: \"italic\""),
    text("harmonic", &["harmonic"], "The text of pinch, touch and harp harmonics: P.H., T.H., H.H.").group("techniques"),
    text("bend", &["bend"], "The amounts of string bends (½, full).").group("techniques"),
    text("slide", &["slide"], "Text over slides, `#slide(text: \"gliss.\")`.").group("techniques").defaults("style: \"italic\""),
    text("slur-letter", &["slur-letter"], "H and P over slurs on tab staves (`tab.slur-letters`)."),
    text("tuning", &["tuning"], "Tuning and capo labels of fretted parts, and the tunings of bowed strings."),
    text("fingering", &["fingering"], "Fingerings: `c4-3`, `<c e g>4-135`, `c4-#fingering[♭4]`. What they mean depends on the instrument. Its style settings are the `fingering` group.").group("fingering"),
    text("fingering-diagram", &["fingering-diagram"], "The names in woodwind fingering diagrams, `#fingering-diagram(…)`: those of keys that have no shape. The holes and keys are drawn by the engraver; their style settings are the `fingering-diagram` group.").group("fingering-diagram"),
    text("pluck", &["pluck"], "Right-hand fingers of fretted instruments, `e4+i`. Its style settings are the `pluck` group.").group("pluck").defaults("style: \"italic\""),
    text("string-number", &["string-number"], "String numbers, `c4v3`: circled on fretted instruments, Roman on bowed strings. Its style settings are the `string-number` group.").group("string-number"),
    text("position", &["position"], "Position marks, `#position(3)`. Its style settings are the `position` group.").group("position"),
    text("extension", &["extension"], "The marks of a double bass's extension, `#extension(d)`, with their circle. Its style settings are the `extension` group.").group("extension"),
    text("barre", &["barre"], "Barré labels, `#barre(5)[ … ]`, with their line. Its style settings are the `barre` group.").group("barre"),
    text("sul", &["sul"], "String indications over a passage, `#sul(g)[ … ]`, with their line. Its style settings are the `sul` group.").group("sul").defaults("style: \"italic\""),
    text("line", &["line"], "The text of lines, `#line(text: \"rit.\")[ … ]`: at their start, middle and end. The lines themselves are drawn by the engraver; their style settings are the `lines` group.").group("lines").defaults("style: \"italic\""),
    text("dynamics", &["dynamics"], "The texts beside dynamics and along hairpins, `#dynamic(after: \"dolce\")[f]`, `#dynamic(along: \"molto\")[<]`. The dynamics are glyphs of the music font, which text rules leave alone; their style settings are the `dynamics` group.").group("dynamics").defaults("style: \"italic\""),
    text("cresc", &["cresc"], "The text of `#cresc` and `#dim`: *cresc.*, *dim.*, *poco a poco* and the texts along their lines. The lines and hairpins are drawn by the engraver; their style settings are the `cresc` group.").group("cresc").defaults("style: \"italic\""),
    text("hand", &["hand"], "Hand marks, `rh` and `lh`. Its style settings are the `hand` group.").group("hand"),
    text("pedals", &["harp-pedals"], "Harp pedal changes written as note names (C♯ F♮). The diagram is drawn by the engraver; its style settings are the `pedals` group.").group("pedals"),
    text("levers", &["levers"], "The levers of a lever harp written as note names: the setting at the start and changes to every string of a letter. The diamonds of single strings are drawn by the engraver; their style settings are the `levers` group.").group("levers"),
    text("registration", &["registration"], "Organ registrations, `#registration(…)`: a block with one line per division. Its style settings are the `registration` group.").group("registration"),
    text("stop-jamb", &["stop-jamb"], "The names in stop-jamb diagrams, `#stop-jamb(…)`. The knobs are drawn by the engraver; their style settings are the `stop-jamb` group.").group("stop-jamb"),
    text("manual", &["manual"], "Organ manual changes, `#manual(gt)`: *Gt.*, *Sw.*."),
    text("stops", &["stops"], "Organ stop changes, `#stops(add: …)`: + Trumpet 8′."),
    text("drawbars", &["drawbars"], "Drawbar registration numbers (88 8000 000) and manual labels. Its style settings are the `drawbars` group.").group("drawbars"),
    text("tacet", &["tacet"], "The word *tacet* on the staff or heading of a movement a player sits out.").defaults("style: \"italic\""),
    text("movement-heading", &["movement-heading"], "A movement's heading (`II. Adagio`). Its style settings are the `movements` group.").group("movements").defaults("weight: \"bold\"")
        .fields_of(&[field("number", FieldKind::Int, "2", "The movement's number.")]),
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

/// Typst's `text()` arguments, most used first, which `#set text(…)` and show-set rules take.
pub const TEXT_ARGS: &[&str] = &[
    "font", "size", "weight", "style", "fill", "tracking", "lang", "features", "stroke", "stretch", "spacing", "baseline",
    "region", "script", "dir", "hyphenate", "kerning", "fallback", "cjk-latin-spacing", "overhang", "top-edge", "bottom-edge", "costs",
    "alternates", "stylistic-set", "ligatures", "discretionary-ligatures", "historical-ligatures", "number-type",
    "number-width", "slashed-zero", "fractions", "variations",
];

/// Typst's own elements that a show rule may select inside text.
pub const TYPST_SELECTORS: &[&str] = &[
    "emph", "strong", "smallcaps", "regex", "super", "sub", "underline", "link", "box", "highlight", "raw", "strike", "overline",
    "linebreak", "smartquote", "math.equation",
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
    rules.iter().filter(|r| r.fields.is_empty() && r.kind == RuleKind::Show && !r.element.is_empty() && r.body.trim() == "none").map(|r| r.element.clone()).collect()
}

/// Other names of elements, as their commands have: `#rehearsal` is `#mark`.
pub const ALIASES: &[(&str, &str)] = &[("rehearsal", "mark"), ("ending", "volta"), ("tablature", "tab"), ("chord-symbol", "chords"), ("numeral", "numerals"), ("figures", "figured-bass"), ("finger", "fingering"), ("names", "instrument-name")];

/// The style group a rule names: `#set note(…)`, as the command is, is
/// `#set notes(…)`.
pub fn group_named(name: &str) -> &str {
    if name == "note" { "notes" } else { name }
}

/// The element a rule names, by its name or an alias.
pub fn element(name: &str) -> Option<&'static Element> {
    let name = ALIASES.iter().find(|(a, _)| *a == name).map_or(name, |(_, n)| n);
    ELEMENTS.iter().find(|e| e.name == name)
}

/// The name of every style group, as a set rule names it.
pub fn style_groups() -> Vec<&'static str> {
    crate::style::Style::docs().into_iter().map(|g| g.key).collect()
}

/// The outputs that `#set` and `#show` name: the full score, the part scores
/// and the lead sheet.
pub const OUTPUTS: &[&str] = &["score", "part", "lead-sheet"];

/// What an output is called in messages.
pub fn output_name(kind: &str) -> &'static str {
    match kind {
        "score" => "full score",
        "part" => "part scores",
        _ => "lead sheet",
    }
}

/// Every name a set rule takes: elements, style groups, `page`, `info`, ….
pub fn all_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ELEMENTS.iter().map(|e| e.name).collect();
    for g in style_groups() {
        if !v.contains(&g) {
            v.push(g);
        }
    }
    v.extend(["note", "info", "notation", "engraving"]);
    v.extend(OUTPUTS);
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
    /// The fields of `.where(…)`. The host never sees such a rule: the texts
    /// it selects get a scope that has it without its fields, and no other
    /// scope has it (see `resolve_fields`).
    #[serde(skip)]
    pub fields: Vec<(&'static str, FieldValue)>,
}

impl RuleOut {
    /// Whether the rule applies to a text of `role`, whatever its fields.
    pub fn applies(&self, role: &str) -> bool {
        self.roles.iter().any(|r| *r == role || *r == "*") || (self.kind == RuleKind::Show && self.roles.is_empty())
    }
}

pub fn out(r: &Rule) -> RuleOut {
    let roles = if r.element.is_empty() { vec![] } else { element(&r.element).map(|e| e.roles.to_vec()).unwrap_or_default() };
    RuleOut { kind: r.kind, element: r.element.clone(), roles, selector: r.selector.clone(), body: r.body.clone(), fields: r.fields.clone() }
}

/// The rules Rastrum starts with, before any of the score's.
pub fn defaults() -> Vec<RuleOut> {
    ELEMENTS
        .iter()
        .filter(|e| !e.defaults.is_empty())
        .map(|e| RuleOut { kind: RuleKind::Show, element: e.name.to_string(), roles: e.roles.to_vec(), selector: String::new(), body: format!("set text({})", e.defaults), fields: vec![] })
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

/// Work out which texts the rules with fields (`#show lyrics.where(verse: 2):
/// …`) select, so that hosts need not: each combination of rules that some
/// text is under becomes a scope of its own, and the rules are taken out of
/// the others.
pub(crate) fn resolve_fields(out: &mut Output) {
    if out.scopes.iter().flatten().all(|r| r.fields.is_empty()) {
        return;
    }
    let all = out.scopes.clone();
    let mut made: HashMap<(u32, Vec<bool>), u32> = HashMap::new();
    let mut scope_for = |scopes: &mut Vec<Vec<RuleOut>>, scope: u32, selects: &dyn Fn(&RuleOut) -> bool| -> u32 {
        let Some(rules) = all.get(scope as usize) else { return scope };
        let kept: Vec<bool> = rules.iter().map(|r| r.fields.is_empty() || selects(r)).collect();
        if rules.iter().zip(&kept).all(|(r, k)| r.fields.is_empty() || !k) {
            return scope;
        }
        *made.entry((scope, kept)).or_insert_with_key(|(_, kept)| {
            scopes.push(rules.iter().zip(kept).filter(|(_, k)| **k).map(|(r, _)| RuleOut { fields: vec![], ..r.clone() }).collect());
            scopes.len() as u32 - 1
        })
    };
    for t in out.systems.iter_mut().flat_map(|s| &mut s.texts) {
        let scope = scope_for(&mut out.scopes, t.scope, &|r| r.applies(t.role) && has_fields(t, &r.fields));
        if scope != t.scope {
            t.laid_out_scope = Some(t.scope);
            t.scope = scope;
        }
    }
    for m in &mut out.movements {
        let number = FieldValue::Int(m.number as i64);
        m.scope = scope_for(&mut out.scopes, m.scope, &|r| r.element == "movement-heading" && r.fields.iter().all(|(_, v)| *v == number));
    }
    out.scopes.iter_mut().for_each(|rules| rules.retain(|r| r.fields.is_empty()));
}

/// Whether a text has all of these fields.
fn has_fields(t: &TextItem, fields: &[(&'static str, FieldValue)]) -> bool {
    fields.iter().all(|(name, v)| match t.fields.iter().find(|(n, _)| n == name) {
        Some((_, own)) => own == v,
        None if *name == "text" => matches!(v, FieldValue::Text(v) if t.plain_text() == v.as_ref()),
        None => false,
    })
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

    /// The texts of `src` in order: role, text, and the bodies of the rules
    /// in music that apply to it (those after the default and score rules).
    fn styled(src: &str) -> Vec<(&'static str, String, Vec<String>)> {
        let out = crate::engrave(src, &crate::Options::default()).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        assert!(out.diagnostics.is_empty(), "{src}: {:?}", out.diagnostics);
        assert!(out.scopes.iter().flatten().all(|r| r.fields.is_empty()));
        let n = defaults().len();
        out.systems
            .iter()
            .flat_map(|s| &s.texts)
            .map(|t| (t.role, t.plain_text().into_owned(), out.scopes[t.scope as usize][n..].iter().filter(|r| r.applies(t.role)).map(|r| r.body.clone()).collect()))
            .collect()
    }

    /// The texts of `role` that are under a rule in music (or a rule with
    /// fields) whose body is `upper`.
    fn upper(src: &str, role: &str) -> Vec<String> {
        styled(src).into_iter().filter(|(r, _, b)| *r == role && b.iter().any(|b| b == "upper")).map(|t| t.1).collect()
    }

    #[test]
    fn rules_in_music_reach_what_follows_them() {
        // Lyrics: from the block, or the syllable, they are written before.
        assert_eq!(upper("#part(voice)[ c4 d e f #lyrics[ a b c d ]\n#show lyrics: upper\n#lyrics[ e f g h ] ]", "lyric"), ["e", "f", "g", "h"]);
        assert_eq!(upper("#part(voice)[ c4 d e f #lyrics[ a b #show lyrics: upper\n c d ] #lyrics[ e f g h ] ]", "lyric"), ["c", "d"]);
        // Chord symbols, in the staff's line and the system-wide one.
        assert_eq!(upper("#part(flute)[ #chords[ C s1 #show chords: upper\n F s1 ] c'1 d ]", "chord"), ["F"]);
        assert_eq!(upper("#chords[ C s1 #show chords: upper\n F s1 ]\n#part(flute)[ c'1 d ]", "chord"), ["F"]);
        // Octave lines, as `#ottava` is written.
        let ottava = "#set ottava(label-font: \"text\")\n#part(flute)[ #ottava(1) c'1 #ottava(0) d #show ottava: upper\n #ottava(1) e #ottava(0) ]";
        assert_eq!(upper(ottava, "ottava"), ["8va"]);
        // Fret numbers, string numbers and tuplets: from the note on.
        let guitar = "#part(guitar)[ #tab(show: both) c4v2 #show tab: upper\n #show string-number: upper\n d4v2 e4v2 #show tuplets: upper\n #tuplet(3)[ c8 d e ] ]";
        assert_eq!(upper(guitar, "tab").len(), 5, "{:?}", styled(guitar));
        assert_eq!(upper("#part(violin)[ c''4v2 #show string-number: upper\n d4v3 ]", "string-number").len(), 1);
        // Voltas, and bar numbers in `#global`, to the end of the score.
        assert_eq!(upper("#part(flute)[ c'1 | #volta(1) d :| #show volta: upper\n #volta(2) e ]", "volta"), ["2."]);
        let bars = "#set bar-numbers(show: all)\n#global[ s1 #show bar-numbers: upper\n ]\n#part(flute)[ c'1 | d | e ]";
        assert_eq!(upper(bars, "measure-number"), ["2", "3"]);
        // Names: on the systems after the rule.
        let names = "#set names(show: full, single-part: true)\n#part(flute)[ c'1 #break #show names: upper\n d ]\n#part(oboe)[ c'1 d ]";
        assert_eq!(upper(names, "name"), ["Flute"]);
        assert_eq!(styled(names).iter().filter(|t| t.0 == "name").count(), 4);
    }

    #[test]
    fn rules_reach_a_players_other_staves() {
        // The glockenspiel's staff has only fillers where the systems start.
        let src = |rule: &str| format!("#set names(show: full)\n#part(p, instrument: triangle)[ x1 | #break {rule}\n x1 | #instrument-change(glockenspiel) d1 |. ]\n#part(violin)[ c''1 | d | e |. ]");
        assert_eq!(upper(&src("#show names: upper"), "name"), ["Triangle", "Glockenspiel"]);
        assert_eq!(upper(&format!("#show names.where(text: \"Glockenspiel\"): upper\n{}", src("")), "name"), ["Glockenspiel"]);
    }

    #[test]
    fn rules_end_with_their_block() {
        let tab = |m: &str| upper(&format!("#part(guitar)[ #tab(show: tab) {m} ]"), "tab").len();
        assert_eq!(tab("c4 #voices[ d #show tab: upper\n e ] f"), 1);
        assert_eq!(tab("c4 #voices[ #show tab: upper\n d4 e ][ g,4 a ] f"), 2);
        assert_eq!(tab("#show tab: upper\n c4 #voices[ d4 e ][ g,4 a ] f"), 6);
        assert_eq!(tab("#tuplet(3)[ c8 #show tab: upper\n d e ] f4"), 2);
        // A variable brings its own rules, and the rules around it stay.
        assert_eq!(upper("#let x = [ #show tab: upper\n c4 ]\n#part(guitar)[ #tab(show: tab) d4 #x e ]", "tab").len(), 1);
        assert_eq!(upper("#let x = [ #show tab: lower\n c4 ]\n#part(guitar)[ #tab(show: tab) #show tab: upper\n d4 #x e ]", "tab").len(), 2);
        // Rules before the staves of a part, and only in one of them.
        let piano = |a: &str, b: &str| upper(&format!("#part(piano)[ {a} #staff[ {b} c'1 #lyrics[ la ] ] #staff[ c1 #lyrics[ lo ] ] ]"), "lyric");
        assert_eq!(piano("#show lyrics: upper\n", ""), ["la", "lo"]);
        assert_eq!(piano("", "#show lyrics: upper\n"), ["la"]);
    }

    #[test]
    fn rules_select_by_field() {
        let verses = "#part(voice)[ c2 d #lyrics(verse: \"1.\")[ a b ] #lyrics(verse: \"2.\")[ c d ] ]";
        assert_eq!(upper(&format!("#show lyrics.where(verse: 2): upper\n{verses}"), "lyric"), ["c", "2.", "d"]);
        assert_eq!(upper(&format!("#show lyrics.where(verse: 1, text: \"b\"): upper\n{verses}"), "lyric"), ["b"]);
        assert!(upper(&format!("#show lyrics.where(verse: 3): upper\n{verses}"), "lyric").is_empty());
        let marks = "#part(flute)[ #mark #tempo(4=60)[Lento] c'1 | #mark #tempo(4=120)[Presto] d^\"x\" | e_\"y\" ]\n#part(oboe)[ c'1 d e ]";
        for (sel, role, want) in [
            ("mark.where(text: A)", "rehearsal", vec!["A"]),
            ("tempo.where(bpm: 120)", "tempo", vec!["Presto"]),
            ("metronome.where(bpm: 60)", "metronome", vec![" = 60"]),
            ("markup.where(placement: below)", "expression", vec!["y"]),
            ("markup.where(text: \"x\")", "expression", vec!["x"]),
            ("names.where(part: \"oboe\", short: false)", "name", vec!["Oboe"]),
        ] {
            assert_eq!(upper(&format!("#show {sel}: upper\n{marks}"), role), want, "{sel}");
        }
        assert_eq!(upper("#set bar-numbers(show: all)\n#show bar-numbers.where(number: 2): upper\n#part(flute)[ c'1 d e ]", "measure-number"), ["2"]);
        assert_eq!(upper("#show tab.where(string: 2, fret: 1): upper\n#part(guitar)[ #tab(show: tab) 1v2 1v1 3v2 ]", "tab"), ["1"]);
        assert_eq!(upper("#set tuplets(number-font: \"text\")\n#show tuplets.where(actual: 5): upper\n#part(flute)[ #tuplet(3)[ c'8 d e ] #tuplet(5/4)[ c16 d e f g ] r2 ]", "tuplet"), ["5"]);
        // In music, and with a rule for all of them.
        let both = styled("#part(voice)[ #show lyrics: lower\n #show lyrics.where(text: \"b\"): upper\n c2 d #lyrics[ a b ] ]");
        let lyrics: Vec<&[String]> = both.iter().filter(|t| t.0 == "lyric").map(|t| t.2.as_slice()).collect();
        assert_eq!(lyrics, [&["lower".to_string()][..], &["lower".to_string(), "upper".to_string()][..]]);
        // `none` for some instrument names keeps the others.
        assert_eq!(styled("#show names.where(part: oboe): none\n#part(flute)[ c'1 ]\n#part(oboe)[ c'1 ]").iter().filter(|t| t.0 == "name").count(), 2);
    }

    #[test]
    fn movement_headings_are_selected_by_number() {
        let src = "#show movement-heading.where(number: 2): upper\n#movement(title: \"A\")[ #part(flute)[ c1 ] ]\n#movement(title: \"B\")[ #part(flute)[ c1 ] ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        let upper: Vec<bool> = out.movements.iter().map(|m| out.scopes[m.scope as usize].iter().any(|r| r.body == "upper")).collect();
        assert_eq!(upper, [false, true]);
    }

    #[test]
    fn selected_texts_are_measured_on_their_own() {
        // Two texts that differ only in a field: a host measures them under
        // different rules, and each is laid out with its own extent.
        let src = "#show markup.where(placement: below): set text(size: 3em)\n#part(flute)[ c'1^\"x\" | c_\"x\" ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        let req = crate::measure::text_requests(&out, true);
        let x: Vec<_> = req.texts.iter().filter(|t| t.text == "x").collect();
        assert_eq!(x.len(), 2);
        assert_ne!((&x[0].key, x[0].scope), (&x[1].key, x[1].scope));
        let extent = |w: f64| crate::measure::Extent::line(w, 2.0);
        let extents = x.iter().map(|t| (t.key.clone(), extent(if req.scopes[t.scope as usize].iter().any(|r| r.body.contains("3em")) { 30.0 } else { 1.0 }))).collect();
        let wide = crate::engrave(src, &crate::Options { text_extents: extents, ..Default::default() }).unwrap();
        let again = crate::measure::text_requests(&wide, true);
        assert_eq!(again.texts.iter().map(|t| &t.key).collect::<Vec<_>>(), req.texts.iter().map(|t| &t.key).collect::<Vec<_>>());
    }

    #[test]
    fn where_errors() {
        let errors = |src: &str| -> Vec<String> {
            let (_, d, _) = crate::parser::parse(src);
            d.iter().map(|d| format!("{d:?}")).collect()
        };
        for (rule, want) in [
            ("#show lyrics.where(vers: 2): upper", "did you mean `verse`"),
            ("#show lyrics.where(verse: two): upper", "`verse` is a whole number"),
            ("#show markup.where(placement: left): upper", "`above`, `below` or `auto`"),
            ("#show title.where(text: \"x\"): upper", "`title` has no field"),
            ("#show lyrics.where(2): upper", "named fields only"),
            ("#show lyrics.where(): upper", "needs a field"),
            ("#show lyrics.first: upper", "cannot select part"),
        ] {
            let e = errors(&format!("{rule}\n#part(flute)[ c1 ]"));
            assert!(e.len() == 1 && e[0].contains(want), "{rule}: {e:?}");
        }
        assert!(errors("#show text.where(size: 9pt): upper\n#part(flute)[ c1 ]").is_empty());
        // Rules in music for texts that it does not have.
        for rule in ["#show title: upper", "#show bar-numbers: upper"] {
            let e = errors(&format!("#part(flute)[ {rule}\n c1 ]"));
            assert!(e.len() == 1 && e[0].contains("has no effect here"), "{rule}: {e:?}");
        }
        assert!(errors("#global[ #show bar-numbers: upper\n s1 ]\n#part(flute)[ c1 ]").is_empty());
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
