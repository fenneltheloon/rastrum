//! The command table: the single description of every `#command`.
//!
//! The parser looks commands up here: which names and aliases exist, where
//! they may appear, which arguments they take (positional and named, by
//! name), and whether they take text or music in brackets. The documentation's
//! command reference, `rastrum commands` and the Typst `commands()` function
//! are all generated from it. What a command *does* is implemented in
//! `parser::build_command`; a test checks that every entry is implemented and
//! that its example parses.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Serialize, Serializer};

/// Where a command may appear and what it applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// Written after a note; applies to that note.
    Note,
    /// In music; takes effect where it appears.
    Here,
    /// In music (that part or voice from there on) or at the top level (every part).
    Anywhere,
    /// Only at the top level.
    TopLevel,
    /// Builds the file's structure (`#part`, `#staff`, `#title`, …); where it
    /// goes is given by the entry's `place`.
    Structure,
}

impl Scope {
    pub fn describe(self) -> &'static str {
        match self {
            Scope::Note => "after a note",
            Scope::Here => "in music",
            Scope::Anywhere => "in music or at the top level",
            Scope::TopLevel => "top level only",
            Scope::Structure => "structure",
        }
    }
    /// True if the command may be written at the top level of a file.
    pub fn top_level(self) -> bool {
        matches!(self, Scope::Anywhere | Scope::TopLevel)
    }
    /// True if the command may be written inside music.
    pub fn in_music(self) -> bool {
        !matches!(self, Scope::TopLevel | Scope::Structure)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParamKind {
    /// Positional and required (may also be given by name).
    Required,
    /// Positional and optional (may also be given by name).
    Optional,
    /// Only by name: `name: value`.
    Named,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Param {
    pub name: &'static str,
    pub kind: ParamKind,
    /// The accepted values, for people: `box | circle | none`, `bool`, `duration`.
    pub values: &'static str,
    pub doc: &'static str,
    /// Read into the object's adjustment as it is written, checked against
    /// `values` (see [`crate::tweak::Tweak::opts`]).
    #[serde(skip)]
    pub own: bool,
}

/// What a command takes in brackets after its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Body {
    None,
    /// `[some text]`
    Text,
    /// `[c8 d e]`
    Music,
}

#[derive(Clone, Copy, Debug)]
pub struct CommandDoc {
    /// Canonical name first, then aliases that behave identically.
    pub names: &'static [&'static str],
    pub category: &'static str,
    pub scope: Scope,
    pub params: &'static [Param],
    pub body: Body,
    /// What the bracketed content is, for the signature: `text`, `notes`, `label`.
    pub body_label: &'static str,
    pub doc: &'static str,
    /// A short example. For music scopes it is music inside a part; for
    /// top-level commands it is a line at the top of a file; for structural
    /// commands it is a whole file.
    pub example: &'static str,
    /// Where a structural command goes, for people: `top level, movement`.
    pub place: &'static str,
    /// A signature written by hand, for commands that are not function calls
    /// (`#let name = [music]`, `#include "path"`).
    pub syntax: &'static str,
    /// It draws an object: it takes the options that every object takes too
    /// ([`crate::tweak::COMMON`]).
    pub object: bool,
}

impl CommandDoc {
    pub fn name(&self) -> &'static str {
        self.names[0]
    }

    pub fn param(&self, name: &str) -> Option<&'static Param> {
        self.all_params().find(|p| p.name == name)
    }

    /// Its own options, then the ones every object takes.
    pub fn all_params(&self) -> impl Iterator<Item = &'static Param> {
        let params = self.params;
        let common: &'static [Param] = if self.object { crate::tweak::COMMON } else { &[] };
        params.iter().chain(common.iter().filter(move |c| params.iter().all(|p| p.name != c.name)))
    }

    pub fn positional(&self) -> impl Iterator<Item = &'static Param> {
        self.params.iter().filter(|p| p.kind != ParamKind::Named)
    }

    pub fn takes_args(&self) -> bool {
        self.object || !self.params.is_empty()
    }

    /// The options every object takes, if it is one: `` `scale`, `dx`, … ``.
    pub fn common_names(&self) -> Option<String> {
        let own = self.params.len();
        self.object.then(|| self.all_params().skip(own).map(|p| format!("`{}`", p.name)).collect::<Vec<_>>().join(", "))
    }

    /// A mark with nothing but options that adjust it, usually written with
    /// none.
    pub fn is_mark(&self) -> bool {
        self.object && self.params.iter().all(|p| p.own)
    }

    /// Where the command goes, for people.
    pub fn place(&self) -> &'static str {
        if self.place.is_empty() { self.scope.describe() } else { self.place }
    }

    /// Typst-style signature: `#mark(label, enclosure: box | circle | none)[label]`.
    pub fn signature(&self) -> String {
        if !self.syntax.is_empty() {
            return self.syntax.to_string();
        }
        let mut s = format!("#{}", self.name());
        if self.takes_args() {
            let mut parts: Vec<String> = self
                .params
                .iter()
                .map(|p| match p.kind {
                    ParamKind::Required => p.name.to_string(),
                    ParamKind::Optional => format!("{}?", p.name),
                    ParamKind::Named => format!("{}: {}", p.name, p.values),
                })
                .collect();
            if self.object {
                parts.push("…".into());
            }
            s.push_str(&format!("({})", parts.join(", ")));
        }
        if self.body != Body::None {
            s.push_str(&format!("[{}]", self.body_label));
        }
        s
    }

    const fn new(names: &'static [&'static str], category: &'static str, scope: Scope, doc: &'static str, example: &'static str) -> Self {
        CommandDoc { names, category, scope, params: &[], body: Body::None, body_label: "", doc, example, place: "", syntax: "", object: false }
    }
    const fn object(mut self) -> Self {
        self.object = true;
        self
    }
    const fn at(mut self, place: &'static str) -> Self {
        self.place = place;
        self
    }
    const fn syntax(mut self, syntax: &'static str) -> Self {
        self.syntax = syntax;
        self
    }
    const fn params(mut self, params: &'static [Param]) -> Self {
        self.params = params;
        self
    }
    const fn text(mut self, label: &'static str) -> Self {
        self.body = Body::Text;
        self.body_label = label;
        self
    }
    const fn music(mut self, label: &'static str) -> Self {
        self.body = Body::Music;
        self.body_label = label;
        self
    }
}

impl Serialize for CommandDoc {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct View<'a> {
            names: &'a [&'a str],
            signature: String,
            category: &'a str,
            scope: Scope,
            place: &'a str,
            params: &'a [Param],
            /// Whether it takes the options of [`crate::tweak::COMMON`] too.
            object: bool,
            body: Body,
            body_label: &'a str,
            doc: &'a str,
            example: &'a str,
        }
        View {
            names: self.names,
            signature: self.signature(),
            category: self.category,
            scope: self.scope,
            place: self.place(),
            params: self.params,
            object: self.object,
            body: self.body,
            body_label: self.body_label,
            doc: self.doc,
            example: self.example,
        }
        .serialize(s)
    }
}

const fn req(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Required, values, doc, own: false }
}
const fn opt(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Optional, values, doc, own: false }
}
const fn named(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Named, values, doc, own: false }
}
/// An option read into the object's adjustment, by name.
const fn own(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Named, values, doc, own: true }
}
/// The same, also given by position.
const fn own_first(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Optional, values, doc, own: true }
}

/// Every dynamic the parser accepts, written bare (`p`, `mf`) or as `#name`.
pub const DYNAMICS: &[&str] = &[
    "pppppp", "ppppp", "pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "fffff",
    "ffffff", "sf", "sfz", "sffz", "sfp", "sfpp", "fp", "fz", "rf", "rfz", "sfzp", "n", "pf",
];

use Scope::*;
type C = CommandDoc;

const OPENING: Param = own("opening", "number", "How far apart its lines are at the wide end, in staff spaces. Default `dynamics.hairpin-opening`.");

const PLACEMENT: Param = own("placement", "above | below | auto", "The side of the staff it goes on. Default `auto`: where its kind of mark goes.");

/// The `values` of an option that holds a text, and of one that holds texts
/// by their place.
pub const TEXT_VALUES: &str = "string | markup";
pub const ALONG_VALUES: &str = "(percent: string | markup, …) | string | markup";

const BEFORE: Param = own("before", TEXT_VALUES, "Text in front of it: `before: \"più\"`, or Typst markup, `before: [*più*]`.");
const AFTER: Param = own("after", TEXT_VALUES, "Text behind it: `after: \"dolce\"`. That of a hairpin or line goes at its end.");
const ALONG: Param = own("along", ALONG_VALUES, "Texts anywhere along it, each after its place in percent of the length: `along: (25%: \"poco\", 75%: [*molto*])`. A text alone goes in the middle.");
const TEXT_POSITION: Param = own("text-position", "outside | inline", "Where the texts along a hairpin go: `outside`, beyond it from the staff, or `inline`, in a gap in the hairpin. Default `dynamics.hairpin-text`.");

const DYNAMIC: &[Param] = &[PLACEMENT, own("parentheses", "bool", "Print it in parentheses, as an editor's dynamic."), BEFORE, AFTER];
const ARTICULATION: &[Param] = &[PLACEMENT];
const FERMATA: &[Param] = &[
    own_first("shape", "normal | short | long | very-short | very-long | short-henze | long-henze", "How long it is held: `short` is angular, `long` square, `very-short` and `very-long` doubled; the Henze signs are half circles. Default `normal`."),
    PLACEMENT,
];
const ACCIDENTALS: &str = "flat | sharp | natural | double-sharp | double-flat";
const TURN: &[Param] = &[
    own_first("style", "normal | inverted | slashed", "`inverted` starts from the lower note; `slashed` is the same, as a turn struck through. Default `normal`."),
    own("upper", ACCIDENTALS, "Accidental of the upper note, printed above the sign."),
    own("lower", ACCIDENTALS, "Accidental of the lower note, printed below the sign."),
    PLACEMENT,
];
const MORDENT: &[Param] = &[own("lower", ACCIDENTALS, "Accidental of the lower note, printed below the sign."), PLACEMENT];
const PRALL: &[Param] = &[own("upper", ACCIDENTALS, "Accidental of the upper note, printed above the sign."), PLACEMENT];
const BREATH: &[Param] = &[own_first("shape", "comma | tick | upbow | salzedo", "The sign. Default `comma`.")];
const CAESURA: &[Param] = &[own_first("shape", "normal | short | thick | curved | single", "The sign. Default `normal`.")];
const CURVE: &[Param] = &[
    own_first("style", "solid | dashed | dotted", "The curve. Dashed is the usual sign of an editor's slur or tie. Default `solid`."),
    PLACEMENT,
    own("height", "number", "How far it arches from the line between its ends, in staff spaces."),
    own("thickness", "number", "Its thickness in the middle, in staff spaces."),
];

const SLUR: &[Param] = &[
    CURVE[0],
    CURVE[1],
    CURVE[2],
    CURVE[3],
    own("before", TEXT_VALUES, "Text just outside the curve where it starts."),
    own("after", TEXT_VALUES, "Text just outside the curve where it ends."),
    own("along", ALONG_VALUES, "Texts just outside the curve, each after its place in percent of its length: `along: (50%: \"sul tasto\")`. A text alone goes in the middle."),
];

const HAIRPIN_PARAMS: &[Param] = &[
    opt("style", "solid | dashed | dotted", "The hairpin's lines. Default solid."),
    named("parentheses", "bool", "Draw the hairpin in parentheses."),
    named("thickness", "number", "Line thickness in staff spaces. Default `dynamics.hairpin-thickness`."),
    named("color", "color", "A Typst colour. Default `dynamics.color`."),
    BEFORE,
    AFTER,
    ALONG,
    TEXT_POSITION,
    OPENING,
    PLACEMENT,
];

/// The options of `#dynamic`: those of a hairpin, which include a dynamic's.
const DYNAMIC_PARAMS: &[Param] = HAIRPIN_PARAMS;

/// What `#dynamic` takes round a dynamic, and round a hairpin.
pub static DYNAMIC_MARK: CommandDoc = C::new(&["dynamic"], "Dynamics", Note, "", "").params(DYNAMIC).object();
pub static HAIRPIN_MARK: CommandDoc = C::new(&["dynamic"], "Dynamics", Note, "", "").params(HAIRPIN_PARAMS).object();

const CRESC_PARAMS: &[Param] = &[
    opt("form", "text | hairpin", "`text`: the word and a line after it; `hairpin`: a hairpin. Default `cresc.form`."),
    opt("style", "solid | dashed | dotted | wavy | zigzag | none", "The line after the text (`none`: the text alone), or a hairpin's lines (`solid`, `dashed`, `dotted`). Default `cresc.style`, or `cresc.hairpin-style` for a hairpin."),
    named("text", "string | markup | none", "The text at the start, instead of *cresc.* or *dim.* (`cresc.cresc-text`, `cresc.dim-text`). `none`: no text."),
    named("poco", "none | start | middle | spread | end | bool", "Where *poco a poco* goes: after the text, in the middle, its words spread over the line, or at the end. `true` is `start`. Default `cresc.poco`."),
    named("middle", "string | markup", "Text in the middle of the line, which breaks round it."),
    named("middle-at", "percent", "Where the middle text goes: `30%` of the way along. Default `cresc.middle-at`."),
    named("spread", "string | markup", "Words spread evenly over the line, broken at spaces: `spread: \"cre scen do\"`."),
    named("end-text", "string | markup", "Text at the end; the line stops before it."),
    named("thickness", "number", "Line thickness in staff spaces. Default `cresc.thickness`."),
    named("dash-length", "number", "Length of a dash, in staff spaces. Default `cresc.dash-length`."),
    named("dash-gap", "number", "Gap between dashes. Default `cresc.dash-gap`."),
    named("dot-gap", "number", "Distance between dots. Default `cresc.dot-gap`."),
    named("parentheses", "bool", "A hairpin in parentheses. Default `cresc.parentheses`."),
    named("color", "color", "A Typst colour for the line or hairpin. Default `cresc.color`. Colour the text with `#show cresc: set text(fill: …)`."),
    named("id", "name", "Name it so it can overlap other hairpins; same as writing `@name` after the command."),
    BEFORE,
    AFTER,
    ALONG,
    TEXT_POSITION,
    OPENING,
    PLACEMENT,
];

pub const COMMANDS: &[CommandDoc] = &[
    // ── Dynamics ──
    C::new(&["p", "pp", "ppp", "mp", "mf", "f", "ff", "fff", "fp", "sf", "sfz", "sffz", "sfp", "fz", "rf", "rfz", "n", "…"], "Dynamics", Note,
        "A dynamic under its note (above it on vocal staves), attached to the note with `-`: `c4-p`, `c4-f`. Any combination from pppppp to ffffff, plus sf, sfz, sffz, sfp, sfpp, fp, fz, rf, rfz, sfzp, n (niente) and pf. A dynamic also ends an unnamed hairpin. Shorthands join a dynamic and a hairpin: `-p<` and `-mf>` start a hairpin on the dynamic, `-!f` ends the open hairpin on it, and `-!f>` also starts the next one there. Several attach in a row: `c4-f-<`. Text that touches it goes before or after it: `c4-\"più\"f`, `c4-p\"dolce\"`, with Typst markup `c4-p#[*dolce*]`. The command form `#p` works too. Options go in the long form, `#dynamic(parentheses: true)[p]`.",
        "c4-p d e-mf f-f g-sfz"),
    C::new(&["dynamic"], "Dynamics", Note,
        "A dynamic or hairpin with options: `#dynamic(parentheses: true)[p]` is `-p` in parentheses, and `#dynamic(dashed)[<]` a dashed `-<`. The brackets hold one dynamic, or `<` or `>`. A hairpin's name goes in them or after them: `#dynamic(dashed)[<@a]`. `along`, `style`, `thickness`, `opening` and `text-position` are for hairpins. For text alone a dynamic has a shorthand, `c4-p\"dolce\"`.",
        "c4 #dynamic(parentheses: true)[p] #dynamic(dashed, along: \"molto\")[<] d e f-f")
        .params(DYNAMIC_PARAMS).text("dynamic").object(),
    C::new(&["<"], "Dynamics", Note, "Start a crescendo hairpin at its note, attached with `-`: `c4-<`. A name (`c4-<@a`) lets several hairpins overlap. Options go in the long form, `#dynamic(dashed, along: \"molto\")[<]`.", "c4-< d e f-ff"),
    C::new(&[">"], "Dynamics", Note, "Start a diminuendo hairpin at its note, attached with `-`: `c4->`.", "c4-> d e f-p"),
    C::new(&["cresc"], "Dynamics", Note,
        "Start a crescendo written out at its note: *cresc.* and a line to where it ends, at the next dynamic, at `!` or where the next hairpin starts, as a hairpin does. `#cresc(hairpin)` draws a hairpin instead. Its look comes from the `cresc` style group unless an option says otherwise; its text is the `cresc` element. Text values are plain text in quotes or Typst markup in brackets.",
        "c4 #cresc d e f | g1-f").params(CRESC_PARAMS).object(),
    C::new(&["dim", "decresc"], "Dynamics", Note, "Start a diminuendo written out at its note: *dim.* (or *decresc.*) and a line, with the options of `#cresc`.", "c4 #dim(poco: spread) d e f | g1-p").params(CRESC_PARAMS).object(),
    C::new(&["!"], "Dynamics", Note, "End the hairpin (unnamed, or the one named with `-!@a`) at its note, attached with `-`.", "c4-< d e-! f"),
    // ── Articulations ──
    C::new(&["staccato"], "Articulations", Note, "Staccato dot (shorthand: `*` after the note).", "c4 #staccato d*").params(ARTICULATION).music("notes").object(),
    C::new(&["tenuto"], "Articulations", Note, "Tenuto line (shorthand: `_`).", "c4 #tenuto d_").params(ARTICULATION).music("notes").object(),
    C::new(&["accent"], "Articulations", Note, "Accent (shorthand: `>`).", "c4 #accent d>").params(ARTICULATION).music("notes").object(),
    C::new(&["marcato"], "Articulations", Note, "Marcato (shorthand: `^`).", "c4 #marcato d^").params(ARTICULATION).music("notes").object(),
    C::new(&["staccatissimo"], "Articulations", Note, "Staccatissimo wedge.", "c4 #staccatissimo d").params(ARTICULATION).music("notes").object(),
    C::new(&["fermata"], "Articulations", Note, "Fermata over the note or rest. A shape says how long it is held: `#fermata(short)`, `#fermata(long)`.", "c2 d #fermata | e #fermata(long) f").params(FERMATA).music("notes").object(),
    // ── Ornaments ──
    C::new(&["trill", "tr"], "Ornaments", Note, "Trill sign. The upper note is the next note of the scale, as the key signature and earlier accidentals make it; give its accidental to change it, which prints that accidental above the sign.", "c2 #trill d #trill(upper: flat) c")
        .params(&[opt("upper", "flat | sharp | natural | double-sharp | double-flat", "Accidental of the upper note, in concert pitch. Also `f`, `s`, `n`, `ss`, `ff`, or `b`, `#`, `x`, `bb`."), PLACEMENT]).object(),
    C::new(&["turn"], "Ornaments", Note, "Turn.", "c2 #turn d #turn(inverted, upper: flat)").params(TURN).music("notes").object(),
    C::new(&["mordent"], "Ornaments", Note, "Mordent.", "c2 #mordent d #mordent(lower: sharp)").params(MORDENT).music("notes").object(),
    C::new(&["prall"], "Ornaments", Note, "Short trill (pralltriller).", "c2 #prall d #prall(scale: 1.1)").params(PRALL).music("notes").object(),
    // ── Techniques ──
    C::new(&["upbow"], "Techniques", Note, "Up-bow, above the staff (shorthand: `-u` after the note).", "c4 #upbow d-u e-d").params(ARTICULATION).music("notes").object(),
    C::new(&["bellows-open"], "Techniques", Note, "Open the bellows of an accordion (draw), above the staff.", "c4 #bellows-open d e #bellows-close f").params(ARTICULATION).music("notes").object(),
    C::new(&["bellows-close"], "Techniques", Note, "Close the bellows of an accordion (push), above the staff.", "c4 #bellows-open d e #bellows-close f").params(ARTICULATION).music("notes").object(),
    C::new(&["downbow"], "Techniques", Note, "Down-bow, above the staff (shorthand: `-d` after the note).", "c4 #downbow d-d e-u").params(ARTICULATION).music("notes").object(),
    C::new(&["retake"], "Techniques", Note, "Bow retake: a comma above the staff after the note, telling the player to lift the bow and start again from the same end.", "c4-d d #retake e-d f").music("notes").object(),
    C::new(&["harmonic", "flageolet"], "Techniques", Note,
        "A harmonic on every note in the brackets, or on the note before it (shorthand: `c4 harmonic`). The written note is the one that sounds, and Rastrum works out how the instrument plays it: on an open string (a circle over the note), or by stopping a lower note and touching the string above it (an open diamond). A warning says when it cannot be played. `artificial`, `touch`, `pinch` and `harp` take the stopped note instead, and so does `touch:`. A fret in tab is the place touched. On a harp the note is the string plucked, which sounds an octave higher.",
        "#harmonic[d''4 b''] #harmonic(artificial)[a,] #harmonic(touch: 5+7)[g,]")
        .params(&[
            opt("kind", "auto | natural | artificial | touch | pinch | harp", "`auto` (the default): however it can be played. `natural`: on an open string. `artificial`: above a stopped note. On fretted instruments, `touch` (touched after it is plucked, T.H.), `pinch` (P.H.) and `harp` (touched and plucked by one hand, H.H.)."),
            named("touch", "semitones | fourth | fifth | … | a+b", "Where the string is touched, in semitones above the written open string or stopped note: `5` or `fourth`, `7` or `fifth`, `4` or `major-third`, `3` or `minor-third`, `12` or `octave`. Two places at once, `5+7`, make a double-node harmonic. Default for a stopped note: 12 on fretted instruments, 5 on others."),
            named("partial", "2–12", "The partial that sounds: 2 is the octave, 3 the twelfth, 4 the second octave."),
            named("note", "sounding | touched | stopped", "What the written note is, where it is not what the kind takes."),
            named("sounding", "bool", "Print the pitch that sounds after the note, small and in parentheses. Default: `techniques.sounding-pitches`."),
            PLACEMENT,
        ]).music("notes").object(),
    C::new(&["slide", "gliss", "glissando"], "Techniques", Note,
        "A slide (glissando) to the next note: a line between the two, from notehead to notehead and from fret number to fret number. A slur over the two notes says that the second is not plucked. `in:` slides into the note from an unspecified pitch and `out:` away from it, with no second note.",
        "c4 #slide g' f( #gliss(wavy, text: \"gliss.\") d) | e2 #slide(in: below) g #slide(out: down)")
        .params(&[
            opt("style", "straight | wavy", "The line. Default `techniques.slide-style`."),
            named("text", "string", "Text over the line, `\"gliss.\"`. Default `techniques.slide-text`."),
            named("in", "below | above", "Slide into the note from below or above. Of the texts it takes `before:`."),
            named("out", "up | down", "Slide away from the note, up or down. Of the texts it takes `after:`."),
            BEFORE,
            AFTER,
            ALONG,
        ]).object(),
    C::new(&["bend"], "Techniques", Note,
        "A string bend. Without an amount it bends the string to the next note, or lets it back down to it: notation joins the two noteheads with an angled line; tab draws an arrow with the amount bent (½, full) and keeps the fret. With an amount, `#bend(1/2)`, the note itself is bent, with no note written for where it goes.",
        "g'4 #bend a #bend g e #bend(1/4) | g2 #bend(1/2, release: true) r")
        .params(&[
            opt("amount", "1/4 | 1/2 | 3/4 | 1 | 1 1/2 | 2 | full", "How far, in whole tones: `1/2` is a semitone, `1` or `full` a tone. Left out: to the next note."),
            named("release", "bool", "Let the string back down after the bend. Needs an amount."),
        ]).object(),
    C::new(&["prebend"], "Techniques", Note,
        "A pre-bend: the string is bent before it is plucked. The written note is the sounding one; the fretted pitch is printed before it as a small stemless note in parentheses, and tab shows its fret with an upright arrow. `#bend` after it releases the string to the next note.",
        "a'4 #prebend(1) #bend g e2")
        .params(&[opt("amount", "1/2 | 1 | 1 1/2 | 2 | full", "How far the string is bent, in whole tones. Default `1`.")]).object(),
    C::new(&["vibrato"], "Techniques", Note,
        "Vibrato: a wavy line over the note before it, for as long as it lasts, or over the music in brackets.",
        "c4 #vibrato d #vibrato(wide)[ e f ]")
        .params(&[opt("width", "normal | wide", "How wide the vibrato is. Default `normal`."), BEFORE, AFTER, ALONG])
        .music("notes").object(),
    C::new(&["palm-mute"], "Techniques", Note,
        "Palm muting: P.M. at the note before it, or P.M. and a dashed line over the music in brackets.",
        "c8 #palm-mute d #palm-mute[ e f g a b c ]").params(&[BEFORE, AFTER, ALONG]).music("notes").object(),
    C::new(&["let-ring", "lv"], "Techniques", Note,
        "Let the strings ring. After a note or chord: open (laissez vibrer) ties. With music in brackets: *let ring* and a dashed line over it.",
        "c4 #let-ring r #let-ring[ c8 e g c ]").params(&[BEFORE, AFTER, ALONG]).music("notes").object(),
    C::new(&["open"], "Techniques", Note, "Open (brass).", "c4 #open d #stopped").params(ARTICULATION).music("notes").object(),
    C::new(&["stopped"], "Techniques", Note, "Stopped (+).", "c4 #stopped d").params(ARTICULATION).music("notes").object(),
    C::new(&["snap", "snappizz"], "Techniques", Note, "Snap (Bartók) pizzicato.", "c4 #snap d").params(ARTICULATION).music("notes").object(),
    C::new(&["breath", "breathe"], "Techniques", Note, "Breath mark after the note.", "c2 #breath d").params(BREATH).music("notes").object(),
    C::new(&["caesura"], "Techniques", Note, "Caesura after the note.", "c2 #caesura d").params(CAESURA).music("notes").object(),
    // ── Text ──
    C::new(&["markup", "text"], "Text", Note,
        "Staff or system text at the preceding note or barline. Bracketed content is Typst markup: `*bold*`, `_emphasis_`, `#smallcaps[…]` and any other Typst markup work, and a dynamic is written `#p`, `#mf`, … and drawn in the music font. Parentheses hold options only; the text goes in the brackets. The shorthand attaches plain text to the note: `c4^\"dolce\"` (above), `c4_\"pizz.\"` (below) or `c4-\"text\"` (automatic); `#markup` attaches the same way, `c4_#markup[_sub._ #p]`, or stands on its own after the note. After a barline it is attached to the barline and ends there: `:|#markup[_Da Capo_]`, `|.^\"Fine\"`. In a part it is staff text; in `#global[ … ]`, or with `system: true`, it is system text (above the top staff or below the bottom one, in the score and every part). Text is upright and regular unless its options or markup say otherwise. Named arguments other than those below are Typst `text()` arguments, given as Typst values: `fill: red`, `font: \"Noto Sans\"`, `tracking: 0.5pt`.",
        "c4^\"dolce\" d e_\"pizz.\" f | g_#markup[_sub._ #p] a b #markup(placement: above, weight: \"bold\")[solo] c")
        .params(&[
            named("placement", "above | below | auto", "Where the text goes. `auto` (the default): above the staff, below it for the lower voice of a staff with several voices; above the system for system text. Also set by a `^`, `_` or `-` prefix."),
            named("system", "bool", "`true`: system text, printed once above (or below) the whole system and in every part score. Default: system text in `#global[ … ]`, staff text in a part."),
            named("align", "start | center | end", "How the text lines up with its note or barline: starting at it (the default at a note and at a start repeat), centred on it, or ending at it (the default at other barlines)."),
            named("size", "length", "Text size: `11pt`, `4mm`, or relative to the default, `1.2em`."),
            named("style", "normal | italic | oblique", "Typst font style. Default `normal`."),
            named("weight", "regular | bold | …", "Typst font weight, e.g. `\"bold\"` or `600`. Default `regular`."),
            named("font", "string | array", "Typst font family, e.g. `\"Noto Sans\"`."),
            named("fill", "color", "Typst text colour, e.g. `red`, `rgb(\"#555\")`."),
            named("stroke", "stroke", "Typst text outline."),
            named("tracking", "length", "Typst letter spacing."),
            named("spacing", "length", "Typst word spacing."),
            named("baseline", "length", "Typst baseline shift."),
            named("stretch", "ratio", "Typst font stretch."),
            named("lang", "string", "Typst language code (for hyphenation and quotes)."),
            named("region", "string", "Typst region code."),
            named("features", "array | dictionary", "Typst OpenType features."),
            named("ligatures", "bool", "Typst standard ligatures."),
            named("number-type", "lining | old-style", "Typst number style."),
        ])
        .text("markup").object(),
    C::new(&["ped", "pedal", "sustainOn"], "Text", Note, "Sustain pedal down at the preceding note.", "c2 #ped d #pedup")
        .params(&[BEFORE, AFTER, own("along", ALONG_VALUES, "Texts between the sign and where the pedal comes up, each after its place in percent of the way: `along: (50%: \"half\")`. A text alone goes in the middle.")]).object(),
    C::new(&["pedup", "unped", "sustainOff"], "Text", Note, "Sustain pedal up.", "c2 #ped d #pedup").params(&[BEFORE, AFTER]).object(),
    // ── Lines ──
    C::new(&["line"], "Lines", Note,
        "A line over a stretch of music. With music in brackets it runs from the first note to the last: `#line(dashed)[ c4 d e f ]`. Without, it starts at the note before it and runs to `#endline` (or to where the next line of the same name starts), like a hairpin: `c4 #line(wavy) d e f #endline`. A name, `#line@a` and `#endline@a`, lets lines overlap; overlapping lines are stacked away from the staff. Its look comes from the `lines` style group unless an argument says otherwise; its text is the `line` element. Text values are plain text in quotes (`\"rit.\"`) or Typst markup in brackets (`[_poco a poco_]`).",
        "#line(dashed, end: arrow, text: \"rit.\")[ c4 d e f ] | g4 #line(wavy)@a a b #line(end: hook)@b c | d #endline@a e f #endline@b g")
        .params(&[
            opt("style", "solid | dashed | dotted | wavy | zigzag | double | none", "The body of the line. Default `lines.style`."),
            named("start", "none | arrow | open-arrow | hook | hook-up | hook-down | bar", "The cap at the start. `hook` bends toward the staff. Default `lines.start`."),
            named("end", "none | arrow | open-arrow | hook | hook-up | hook-down | bar", "The cap at the end. Default `lines.end`."),
            named("text", "string | markup", "Text at the start; the line follows it. Repeated in parentheses after a system break (`lines.continuation-text`)."),
            named("middle", "string | markup", "Text in the middle of the line, which breaks round it."),
            named("end-text", "string | markup", "Text at the end; the line stops before it."),
            named("spread", "string | markup", "Words spread evenly over the line, broken at spaces: `spread: \"cre - scen - do\"`."),
            named("repeat", "string | markup", "A text or symbol repeated along the line: `repeat: [#glyph(\"stringsUpBow\")]`."),
            named("repeat-gap", "number", "About how far apart the repeated texts are, in staff spaces. Default 4."),
            BEFORE,
            AFTER,
            ALONG,
            named("placement", "above | below | auto", "The side of the staff. `auto` (the default): `lines.placement`, below for the lower voice of a staff with several voices."),
            named("attach", "staff | notes", "`staff` (the default): a level line outside the staff. `notes`: from notehead to notehead, angled when the notes are, as a voice-leading line."),
            named("thickness", "number", "Line thickness in staff spaces. Default `lines.thickness`."),
            named("dash", "(number, number, …)", "A dash pattern: the lengths of a dash and the gap after it, in staff spaces, as many pairs as you like: `dash: (1.2, 0.3, 0.3, 0.3)`."),
            named("dash-length", "number", "Length of a dash. Default `lines.dash-length`."),
            named("dash-gap", "number", "Gap between dashes. Default `lines.dash-gap`."),
            named("dot-gap", "number", "Distance between dots. Default `lines.dot-gap`."),
            named("glyph", "string", "A glyph of the music font repeated as the body, by its SMuFL name: `glyph: \"wiggleSawtooth\"`."),
            named("color", "color", "A Typst colour, `red`, `rgb(\"#c00\")`. Default `lines.color`."),
            named("id", "name", "Name the line so it can overlap others; same as writing `@name` after the command."),
        ])
        .music("notes").object(),
    C::new(&["endline"], "Lines", Note, "End the open line (unnamed, or the one named with `#endline@a`) at the note before: the line runs to the end of that note.", "c4 #line(dashed) d e f #endline g")
        .params(&[opt("id", "name", "The name of the line to end; same as writing `@name` after the command.")]),
    C::new(&["vline"], "Lines", Note,
        "A vertical line beside the chord before it, from its lowest note to its highest: which hand plays the notes, notes to be played together. Hooks bend toward the chord.",
        "<c e g>2 #vline(end: hook, start: hook) <d f a> #vline(wavy, side: right)")
        .params(&[
            opt("style", "solid | dashed | dotted | wavy | zigzag | double | none", "The body of the line. Default `lines.style`."),
            named("start", "none | arrow | open-arrow | hook | bar", "The cap at the top. Default `none`."),
            named("end", "none | arrow | open-arrow | hook | bar", "The cap at the bottom. Default `none`."),
            named("side", "left | right", "Which side of the chord. Default `left`."),
            named("thickness", "number", "Line thickness in staff spaces. Default `lines.thickness`."),
            named("dash", "(number, number, …)", "A dash pattern: the lengths of a dash and the gap after it, in staff spaces, as many pairs as you like: `dash: (1.2, 0.3, 0.3, 0.3)`."),
            named("dash-length", "number", "Length of a dash. Default `lines.dash-length`."),
            named("dash-gap", "number", "Gap between dashes. Default `lines.dash-gap`."),
            named("dot-gap", "number", "Distance between dots. Default `lines.dot-gap`."),
            named("glyph", "string", "A glyph of the music font repeated as the body, by its SMuFL name: `glyph: \"wiggleSawtooth\"`."),
            named("color", "color", "A Typst colour. Default `lines.color`."),
            own("before", TEXT_VALUES, "Text above its top."),
            own("after", TEXT_VALUES, "Text below its bottom."),
            own("along", ALONG_VALUES, "Texts beside it, away from the chord, each after its place in percent of its height from the top: `along: (50%: \"m.g.\")`. A text alone goes in the middle."),
        ]).object(),
    // ── Structure ──
    C::new(&["key"], "Structure", Anywhere,
        "Key signature from this point. Inside a part it affects that part only; at the top level or in `#global[ … ]` it affects every part. Note names written after it follow it: in D major `f` is F♯ and `fn` is F♮. Without a mode, the case of the tonic gives it: `#key(D)` is D major and `#key(d)` D minor.",
        "c4 d e f | #key(D) d e f g | #key(d dorian) d e f g")
        .params(&[
            req("tonic", "pitch | none", "The tonic, written like a note (`d`, `fs`, `bf`): an uppercase letter (`D`, `Fs`, `Bf`) is major and a lowercase one minor when no mode follows. `none` removes the key signature."),
            opt("mode", "major | minor | dorian | phrygian | lydian | mixolydian | locrian", "Overrides the tonic's case. Default: major for an uppercase tonic, minor for a lowercase one."),
        ]).object(),
    C::new(&["meter"], "Structure", Anywhere,
        "Time signature from this point. Inside a part it affects that part only (staves may have different meters); at the top level or in `#global[ … ]` it affects every part.",
        "#meter(3/4) c4 d e | #meter(6/8) c8 d e f g a")
        .params(&[req("meter", "n/d | a+b/d | common | cut | none", "`3/4`, `6/8`, additive `2+2+3/8`, or the symbols `common` (C) and `cut` (¢). `none` is free meter: each bar lasts to the next written barline.")]).object(),
    C::new(&["clef"], "Structure", Here, "Clef change. Until the first one, the clef is chosen to fit the music, among those the instrument's players read; a written clef holds until the next, or `#clef(auto)`. At the start of a staff, it also places the first note: in the octave nearest the clef's middle line.", "c4 d e f | #clef(bass) c,4 b a g")
        .params(&[req("name", "clef", "treble, bass, alto, tenor, soprano, mezzosoprano, baritone, treble_8, treble^8, treble^15, bass_8, bass^8, percussion; or `auto`, to have the clef chosen to fit the music again.")]).object(),
    C::new(&["tempo"], "Structure", Anywhere, "Tempo mark: text, a metronome mark or both.",
        "#tempo(4=72)[Andante] c4 d e f | #tempo(4=60, parens: true)[Meno mosso] g1")
        .params(&[
            opt("metronome", "beat=bpm", "Metronome mark: `4=120`, `4.=60`, `2=80-88`."),
            named("beat", "duration", "The beat of the metronome mark, instead of `beat=bpm`."),
            named("bpm", "number | range", "The speed of the metronome mark, instead of `beat=bpm`."),
            named("parens", "bool", "Print the metronome mark in parentheses. Default `false`."),
        ])
        .text("text").object(),
    C::new(&["barline"], "Structure", Here,
        "A barline with options: `#barline(double, color: red)`. Without a kind it is a single one, `|`.",
        "c4 d e f #barline(dashed, opacity: 50%) g1 #barline(final)")
        .params(&[opt("kind", "single | double | final | dashed | repeat-start | repeat-end | repeat-both", "The kind of barline: `|`, `||`, `|.`, `|!`, `|:`, `:|` or `:|:`. Default `single`.")])
        .object(),
    C::new(&["bar-number"], "Structure", Here,
        "The number of the bar it is written in: shown where it would not be, left out, or adjusted.",
        "c1 | #bar-number(show: true, scale: 1.3) d1 | e1")
        .params(&[own("show", "bool", "`true`: print it; `false`: leave it out. Default: as the `bar-numbers` settings say.")])
        .object(),
    C::new(&["partial", "pickup", "anacrusis"], "Structure", Anywhere, "Pickup bar of the given length: at the very start, or at a later barline, where a new section begins with a pickup. It is not counted in the bar numbers.", "#partial(4) g4 | c d e f")
        .params(&[req("length", "duration", "The length of the pickup: `4`, `8`, `4.`.")]),
    C::new(&["bar-length"], "Structure", Anywhere,
        "Give the bar that starts here its own length, whatever the time signature says; no time signature is drawn for it. The bars after it follow the meter again. Inside a part it affects that part only; in `#global[ … ]` every part.",
        "c4 d e f | #bar-length(5/4) g4 a b c d | e1")
        .params(&[req("length", "n/d | duration", "The length of the bar: `5/4`, `7/8`, or a note value such as `2.`.")]),
    C::new(&["cadenza"], "Structure", Here,
        "Music out of the meter, as long as its notes: the meter stops where it starts and goes on where it ends. Started at a barline, it is one bar. Barlines written inside are drawn on this part only and are not checked. The other parts wait, with a bar rest under a pause (Gould, *Behind Bars*, p. 610).",
        "c4 d e f | #cadenza[ g8 a b c d4 e f g a ] | c,1")
        .params(&[
            named("pause", "bool", "Put a pause on the rest of the parts that wait. Default `true`."),
            named("label", "string", "The text over that rest in part scores. Default `cadenza`; an empty string leaves it out."),
        ])
        .music("music"),
    C::new(&["mark", "rehearsal"], "Structure", Here, "Rehearsal mark: automatic (A, B, C…), or the label given as content: `#mark[X]`.",
        "#mark c1 | #mark[X] d1 | #mark(enclosure: circle)[Coda] e1")
        .params(&[
            named("enclosure", "box | circle | none", "Overrides the `marks.rehearsal-enclosure` style for this mark."),
        ])
        .text("label").object(),
    C::new(&["segno"], "Structure", Here, "Segno sign.", "#segno c1").object(),
    C::new(&["coda"], "Structure", Here, "Coda sign.", "#coda c1").object(),
    C::new(&["volta", "ending"], "Structure", Here, "Volta bracket (first/second ending) starting at this bar.", "|: c1 | #volta(1) d1 :| #volta(2) e1 |.")
        .params(&[opt("number", "number", "The ending number: `1` prints \"1.\". Give any other label as content: `#volta[1.–3.]`."),
            own("before", TEXT_VALUES, "Text in front of the label, inside the bracket."),
            own("after", TEXT_VALUES, "Text at the end of the bracket: `after: \"first time only\"`."),
            own("along", ALONG_VALUES, "Texts inside the bracket, each after its place in percent of its length. A text alone goes in the middle."),
        ])
        .text("label").object(),
    C::new(&["bar-repeat", "repeat-bars", "percent"], "Structure", Here,
        "A bar repeat: play the last `bars` bars again. It takes as many bars as it repeats (times `times:`), starting at a barline, and draws a repeat sign instead of the music: one slash between two dots, with one slash for each bar it repeats, in the bar for one bar, and for more bars on the middle barline (or in the middle bar) with the number of bars above it. Any number of bars works, not only 1, 2 and 4, and a system never breaks inside its bars. Written bare, `bar-repeat`, it repeats the last bar once.",
        "c4 d e f | bar-repeat | g4 a b c | d1 | #bar-repeat(2) | #bar-repeat(times: 2)")
        .params(&[
            opt("bars", "number", "How many bars to repeat: the bars just before it. Default 1."),
            named("times", "number", "How many times to repeat them in a row: `#bar-repeat(times: 4)` is four one-bar repeats. Default 1."),
        ]).object(),
    C::new(&["count", "bar-count"], "Structure", Here,
        "Count the bars of the bracketed music: they are numbered from `from`, and every `every`th number is printed above the staff, in parentheses: (4) (8) (12). It counts any bars, a run of bar repeats or a vamp, and is styled with the `count` element and the `count` style group. Over a run of bar repeats, start it at the written bar, so the first repeat is 2.",
        "#count[ c4 d e f | #bar-repeat(times: 7) ] | g1")
        .params(&[
            opt("every", "number", "Print every `every`th number. Default `count.every` (4); `1` numbers every bar."),
            named("from", "number", "The number of the first bar. Default 1."),
            named("parentheses", "bool", "Overrides `count.parentheses`."),
            own("before", TEXT_VALUES, "Text in front of the first number printed."),
            own("after", TEXT_VALUES, "Text behind the last number printed: `after: \"times\"`."),
            own("along", ALONG_VALUES, "Texts over the counted bars, each after its place in percent of them. A text alone goes in the middle."),
        ])
        .music("music").object(),
    C::new(&["slashes"], "Structure", Here,
        "Rhythm slashes, one a beat, from here to the end of the bar, or of the `bars`th bar counting this one: the player improvises or plays the chords above. A single slash is written `/`, and lasts to the next beat (`/4`, `/2.` give it a length).",
        "#slashes | c4 d e f | / / g2 | #slashes(2)")
        .params(&[opt("bars", "number", "How many bars to fill, counting the bar it starts in. Default 1.")]).object(),
    C::new(&["attacca"], "Structure", Here,
        "Go straight on to the next movement: prints *attacca* (or the text given as content, `#attacca[attacca subito]`) after the movement's last bar and keeps the next movement on the same page. Write it in any one part.",
        "c1 |. #attacca")
        .text("text").object(),
    C::new(&["break", "linebreak"], "Structure", Here, "Force a system break here. At a barline, the system ends there; inside a bar, the bar is divided between the two systems, with no barline at the end of the first and the bar number in parentheses on the second (Gould). Divide a bar between whole beats.", "c1 | #break d1"),
    C::new(&["ottava"], "Structure", Here,
        "Ottava line. Pitches stay as written in the input; the notes are drawn an octave lower under the line. Until the first one, very high and low passages get octave lines by themselves on instruments that use them.",
        "#ottava(1) c''4 d e f #ottava(0) g1")
        .params(&[req("octaves", "1 | -1 | 2 | -2 | 0 | auto", "`1` 8va, `-1` 8vb, `2` 15ma, `-2` 15mb, `0` ends the line; `auto` has octave lines added where the music needs them again."), BEFORE, AFTER, ALONG]).object(),
    C::new(&["8va"], "Structure", Here, "Shorthand for `#ottava(1)`.", "#8va c''4 d e f #loco g1").params(&[BEFORE, AFTER, ALONG]).object(),
    C::new(&["8vb"], "Structure", Here, "Shorthand for `#ottava(-1)`.", "#8vb c4 d e f #loco g1").params(&[BEFORE, AFTER, ALONG]).object(),
    C::new(&["15ma"], "Structure", Here, "Shorthand for `#ottava(2)`.", "#15ma c'''4 d e f #loco g1").params(&[BEFORE, AFTER, ALONG]).object(),
    C::new(&["loco"], "Structure", Here, "Shorthand for `#ottava(0)`: end the ottava line.", "#8va c''4 d e f #loco g1"),
    C::new(&["transpose"], "Structure", TopLevel, "Engrave transposing instruments at written pitch (default) or concert pitch.", "#transpose(concert)")
        .params(&[req("pitch", "written | concert", "`written` (default) or `concert`.")]),
    // ── Voices and beams ──
    C::new(&["stem"], "Notes", Here,
        "Adjust the stems of the notes in the brackets: `#stem(length: 5)[c4]`. Their direction is an option of the note, `#note(stem: up)[c4]`, or a set rule from there on, `#set note(stem: up)`.",
        "c4 #stem(length: 5)[d] #stem(color: red)[ e f ]")
        .params(&[
            own("length", "number", "Its length from the notehead, in staff spaces. An octave (3.5) is the normal length."),
        ])
        .music("notes")
        .object(),
    C::new(&["note"], "Notes", Here,
        "Adjust each note and chord in the brackets, with its stem, flag, accidentals, dots and marks: `#note(color: red)[c4]`. A scaled note is drawn as a cue-sized one is, its stem and beams with it. `stem` is the direction of their stems; `#set note(stem: up)` sets it from there on, to the end of the block.",
        "c4 #note(color: red)[d] #note(scale: 0.8, opacity: 60%)[ e f ] | #note(stem: up)[ c' d ] #set note(stem: down) e, f")
        .params(&[own("stem", "up | down | auto", "Stem direction; `auto` is the usual one. Overrides `notes.stem`.")])
        .music("notes")
        .object(),
    C::new(&["rest"], "Notes", Here,
        "Adjust each rest in the brackets, bar rests and bar repeats included: `#rest(dy: -1)[r4]`.",
        "c4 #rest(dy: -1)[r] d #rest(color: gray)[r]").music("rests").object(),
    C::new(&["accidental"], "Notes", Here,
        "Adjust the accidentals of the notes and chords in the brackets: `#accidental(brackets: true)[fs4]`. Inside a chord it goes round the notes it is for, `<c #accidental(dx: -0.3)[ef] g>`. It changes the accidentals that are printed; write `cs!` to print one that is not needed.",
        "#accidental(parentheses: true)[cs4] <#accidental(dx: -0.3)[ef] g> f2")
        .params(&[own("parentheses", "bool", "Put it in parentheses."), own("brackets", "bool", "Put it in square brackets, as an editor's accidental.")])
        .music("notes")
        .object(),
    C::new(&["dots"], "Notes", Here, "Adjust the augmentation dots of the notes and rests in the brackets.", "#dots(dx: 0.3)[c4.] d8 e2").music("notes").object(),
    C::new(&["flag"], "Notes", Here, "Adjust the flags of the notes in the brackets.", "#flag(color: red)[c8] r d4 e2").music("notes").object(),
    C::new(&["tie"], "Notes", Note,
        "Tie the note before it to the next, as `~` does, with options: `c2 #tie(dashed) c`. Inside a chord it ties the note before it alone: `<c e #tie(dashed) g>2`.",
        "c2 #tie(dashed) c <c e #tie(dashed) g>2 <d e>").params(CURVE).object(),
    C::new(&["slur"], "Notes", Here,
        "A slur with options over the music in brackets. Without brackets it starts at the note before it and ends at `)`, as `(` does; `#slur(dashed)@a` ends at `)@a`.",
        "#slur(dashed)[ c4 d e f ] | #slur(placement: below, height: 2)[ g a ] b2").params(SLUR).music("notes").object(),
    C::new(&["beam"], "Voices and beams", Here,
        "A beam with options over the music in the brackets: `#beam(color: red)[ c8 d ]`. Without options it is the beam that `[c8 d]` is.",
        "#beam(direction: down)[ c8 d e f ] #beam(thickness: 0.4)[ g8 a b c ]")
        .params(&[own("direction", "up | down | auto", "The side of the notes it goes on."), own("thickness", "number", "Its thickness in staff spaces. Default `beams.thickness`.")])
        .music("notes")
        .object(),
    C::new(&["notehead", "head"], "Notes", Here,
        "The shape or colour of the noteheads in the brackets: `#notehead(x)[c4]`, `#notehead(slash)[ c4 c c c ]`. Inside a chord it goes round the notes it is for: `<c #notehead(diamond)[g']>` (a harmonic). The shape wins over `noteheads.shape`, shape notes and note names; see the `noteheads` settings.",
        "#notehead(x)[c4] d <e #notehead(diamond)[g]> #notehead(color: red)[ f e ] d c")
        .params(&[
            opt("shape", "normal | x | circle-x | diamond | triangle | triangle-down | slash | square | plus | circled", "The notehead's shape. Default: unchanged."),
            named("color", "color", "The notehead's colour, a Typst colour: `red`, `rgb(\"#c00\")`."),
            own("parentheses", "bool", "Put the notehead in parentheses: a note that is optional, or not sounded again."),
        ])
        .music("notes").object(),
    C::new(&["nobeam"], "Voices and beams", Note, "Keep the preceding note out of automatic beams.", "c8 d #nobeam e f g a b c"),
    C::new(&["autobeam"], "Voices and beams", Here, "Switch automatic beaming for this voice. With it off, only `[ ]` beams are drawn.", "#autobeam(off) c8 d [e f g] a b c")
        .params(&[req("on", "bool", "`on`/`true` or `off`/`false`.")]),
    C::new(&["beamgroups", "beaming"], "Voices and beams", Here,
        "Beat grouping for automatic beams in this voice: for all notes in units of the time signature's denominator, `#beamgroups(3+3+2)`, or for each note value in units of that value, `#beamgroups(8: 6, 16: 4)`. Groups repeat until the bar is full. A new `#beamgroups` replaces the whole of the one before.",
        "#meter(3/4) #beamgroups(8: 6, 16: 4) c8 d e f g a | c16 d e f g a b c d c b a")
        .params(&[
            opt("groups", "a+b+… | default", "For example `3+3+2` in 8/8; `default` restores the meter's grouping. It holds for the note values that are not given groups of their own."),
            named("8", "a+b+… | default", "The groups of eighth notes, counted in eighths: `8: 6` beams six together."),
            named("16", "a+b+… | default", "The groups of sixteenths, counted in sixteenths, and of shorter notes without groups of their own. A beat with sixteenths is beamed apart from the eighths around it."),
            named("32", "a+b+… | default", "The groups of 32nd notes, counted in 32nds, and of shorter notes without groups of their own."),
            named("64", "a+b+… | default", "The groups of 64th notes, counted in 64ths, and of 128ths without groups of their own."),
            named("128", "a+b+… | default", "The groups of 128th notes, counted in 128ths."),
        ]),
    C::new(&["voices"], "Voices and beams", Here,
        "Independent lines sharing a staff, one bracketed block each, the blocks touching. It starts where it is written: the first voice carries on the music around it, the others last as long as their blocks. In a bar where both voices have notes the first takes stems up, the second stems down, up to the end of the block. A block may be a `#dynamics[ … ]` line. Music without `#voices` is one voice.",
        "c4 d e f | #voices[ e4 f g a | b1 ][ c4 d e c | d1 ] | c1")
        .music("one block per voice"),
    C::new(&["divisi"], "Voices and beams", Here,
        "The players of a section split into two or more lines, one bracketed block per division, the blocks touching. It starts where it is written: the first division carries on the music around it, and the music after the divisi is played by everyone again (`unis.`). Rastrum notates it as chords, as voices on the section's staff, or on one staff per division, which appear only from the start of a system and carry the music before and after the divisi on every staff.",
        "c4 d e f | #divisi[ e4 f g a | b1 ][ c4 d e c | g1 ] | c1")
        .params(&[
            opt("mode", "auto | chords | voices | staves", "How the divisi is notated. `auto` (the default, `divisi.mode`) chooses chords when the divisions share a rhythm, voices for two lines that do not cross, and separate staves otherwise."),
            named("solo", "n | (n, …)", "The divisions played by a solo player, counted from 1: labelled `solo`, the others `gli altri`, and `tutti` where the section plays together again."),
            named("label", "string", "The text at the split, in place of `divisi.label` (`div.`)."),
        ])
        .music("one block per division"),
    C::new(&["ossia"], "Voices and beams", Here,
        "An alternative to the music from where it is written (an easier version, or another reading), on a small staff above the part's for as long as it lasts, joined to it by dotted barlines (Gould, *Behind Bars*, \"The ossia\"). The part's own music goes on as written.",
        "c4 d e f | #ossia[ e4 g c e ] g,4 a b c | d1")
        .params(&[
            named("place", "above | below", "Where the ossia staff goes. Default `ossia.place` (`above`)."),
            named("label", "string", "The label at its start, in place of `ossia.label` (`ossia`)."),
            named("clef", "clef", "Its clef, for example `treble` above a cello. Default: the staff's clef where it starts."),
        ])
        .music("the alternative music"),
    C::new(&["grace"], "Voices and beams", Here, "Grace notes before the next note (consecutive eighths are beamed).", "c4 #grace[d16 e] f4 g a")
        .params(&[named("slash", "bool", "Draw a slash through the first stem. Default `false`.")])
        .music("notes").object(),
    C::new(&["acciaccatura", "slashed-grace"], "Voices and beams", Here, "Slashed grace note(s).", "c4 #acciaccatura[d8] e4 f g").music("notes").object(),
    C::new(&["appoggiatura"], "Voices and beams", Here, "Unslashed grace note(s).", "c4 #appoggiatura[d8] e4 f g").music("notes").object(),
    C::new(&["tuplet", "times"], "Voices and beams", Here, "Tuplets: n notes in the time of m, written `#tuplet(n:m)[ … ]`. The ratio may be one number: `#tuplet(3)` is three in the time of two, `#tuplet(5)` five in the time of four. It holds any amount of music, across barlines too, and prints one tuplet for each n notes.", "#tuplet(3:2)[c8 d e] #tuplet(3)[f g a] b4")
        .params(&[
            opt("ratio", "n:m | n", "`3:2` is three in the time of two (`3/2` works too). A single number takes the usual ratio: 3→3:2, 5→5:4. Default `3:2`."),
            named("unit", "duration", "The note value counted: `#tuplet(3, unit: 8)` prints a tuplet for each three eighths. Default: read from the music."),
            own("number", "number | ratio | none", "What is printed. Default `tuplets.number`."),
            own("bracket", "auto | always | never", "Whether it has a bracket. Default `tuplets.bracket`."),
            PLACEMENT,
        ])
        .music("notes").object(),
    // ── Fretted instruments ──
    C::new(&["tab", "tablature"], "Fretted instruments", Here,
        "Which staves a fretted part shows: notation and tablature linked (`both`), `notation` alone or `tab` alone. Applies to the whole part; the default is the style setting `tab.show`. With brackets and no arguments, `#tab[3v5 8 2v4]` groups tab notes, which are allowed anywhere in music.",
        "#tab(show: tab) c4 e g 1v2")
        .params(&[
            named("show", "both | notation | tab", "The staves to show. Overrides `tab.show`."),
            named("rhythms", "auto | on | off", "Rhythms on the tab staff. Overrides `tab.rhythms`."),
        ])
        .music("tab notes"),
    C::new(&["tuning"], "Fretted instruments", Here,
        "The strings of a fretted instrument, violin, viola, cello or double bass from here on: a named preset, or every string from the lowest up in scientific pitch. Bowed strings that are all moved by the same interval make a transposing instrument, such as a double bass in solo tuning (see `scordatura.notation`). A change after the start prints the new tuning above the staff.",
        "#tuning(preset: drop-d) d,4 a d f")
        .params(&[
            named("preset", "standard | solo | viennese | drop-d | dadgad | open-g | …", "A named tuning for this instrument; see the tuning list."),
            named("strings", "string", "Open strings from the lowest up, such as `\"D2 A2 D3 G3 B3 E4\"`. `G4/5` is a string that starts at fret 5, like a banjo's fifth string, and `E1+C1` a double bass's E string with an extension down to C."),
        ]).object(),
    C::new(&["capo"], "Fretted instruments", Here,
        "Put a capo on (or take it off with `fret: 0`) from here on, also in the middle of a bar. Tab frets count from the capo; the notation follows `capo.notation`.",
        "#capo(fret: 2) a4 b c d #capo(fret: 0) e1")
        .params(&[named("fret", "number", "The fret the capo is on; `0` takes it off.")]).object(),
    C::new(&["position"], "Fingering", Here,
        "A hand position. With a number, `half` or `thumb`, it prints the position above the next note (III, ½ pos., *thumb pos.*; see the `position` element). On a fretted part a number also steers the automatic choice of strings and frets toward that position from here on. `fret:` only steers, printing nothing, and `fret: auto` lets the engine choose freely again.",
        "#position(fret: 5) a4 b c d #position(fret: auto) e1 | #position(3) d'4 e f g")
        .params(&[
            opt("position", "number | half | thumb", "The position to print: `3` prints III, `half` ½ pos., `thumb` *thumb pos.* (cello and double bass)."),
            named("fret", "number | auto", "Steer the fret choice of a fretted part to this fret, without printing anything; `auto` lets the engine choose freely again."),
        ]).object(),
    C::new(&["extension"], "Fingering", Here,
        "A double bass's extension from here on. With a note, `e`, `ef`, `d`, `df`, `c` or `b`, the lowest string is set to it, and the mark goes over the next note or rest (a circled D; see the `extension` element). `auto` places the changes: each goes in the last rest before the low notes that need it, and sets the string to the lowest of them, or back to E where an E comes. The string starts at E. Low notes that a written setting does not reach give a warning.",
        "#extension(auto) g,4 a r2 | d,2 e | r4 g2.")
        .params(&[
            req("note", "e | ef | d | df | c | b | auto", "The note the string is set to, or `auto` to place the changes until the next `#extension`."),
            named("placement", "above | below", "The side of the staff. The default is above, and below for the lower of two voices."),
        ]).object(),
    C::new(&["fingering", "finger"], "Fingering", Note,
        "A fingering written as text, at the preceding note: inflected trombone positions (`♭4`), woodwind alternate fingerings (`T + 1`), anything the shorthand does not cover. It is styled like the fingering shorthand (`c4-3`), with the `fingering` element's rules, and attaches the same way: `c4-#finger[♭4]` (automatic), `c4^#finger[…]` (above), `c4_#finger[…]` (below). Named arguments other than those below are Typst `text()` arguments.",
        "c4-#finger[♭4] d e^#finger(editorial: true)[2] f")
        .params(&[
            named("placement", "auto | above | below | left | right", "Where it goes. `auto` (the default) follows the instrument's convention; also set by a `^`, `_` or `-` prefix."),
            named("editorial", "bool", "Print it in parentheses, as an editor's suggestion."),
            named("shift", "bool", "Draw a line before it for the shift from the note before, as `/` does in `c4-/1`."),
            named("size", "length", "Text size: `8pt`, `3mm`, or relative to the default, `1.2em`."),
            named("fill", "color", "Typst text colour."),
            named("font", "string | array", "Typst font family."),
            named("style", "normal | italic | oblique", "Typst font style."),
            named("weight", "regular | bold | …", "Typst font weight."),
        ])
        .text("fingering").object(),
    C::new(&["fingering-diagram"], "Fingering", Note,
        "A woodwind fingering as a diagram of the instrument's holes and keys, at the preceding note. Without a text it is the note's basic fingering. Otherwise write what is held down in the order of the diagram: the left hand's keys and holes, `|`, then the right hand's, `\"T 123 G# | 12- Eb\"`. `-` is an open hole, `½` or `/` after a hole half closes it, and `0` puts down a ring and leaves its hole open. The holes and keys are those of the instrument that plays, and a key it does not have gives a warning. It attaches like a fingering: `c4^#fingering-diagram(…)` (above), `c4_#fingering-diagram(…)` (below).",
        "c4 #fingering-diagram(\"1 | 1\") d e2")
        .params(&[
            opt("holes", "string", "What is held down, `\"T 123 G# | 12- Eb\"`. A hand that holds nothing is left empty: `\"| 123\"`. Without it, the basic fingering of the note for its instrument."),
            named("direction", "auto | vertical | horizontal", "How the holes run. Overrides `fingering-diagram.direction`."),
            named("placement", "above | below", "The side of the staff; also set by a `^` or `_` prefix. Overrides `fingering-diagram.placement`."),
        ]).object(),
    C::new(&["rh"], "Fingering", Note, "Right hand: prints r.h. (or the `hand` element's labels) at the preceding note. Usually written bare, `c4 rh`.", "c4 rh d e #rh f")
        .params(&[named("notes", "number", "With `#set hand(labels: bracket)`: how many notes of the chord the hand takes, from the top. Default: all of them.")]).object(),
    C::new(&["lh"], "Fingering", Note, "Left hand: prints l.h. (or the `hand` element's labels) at the preceding note. Usually written bare, `c4 lh`.", "c4 lh d e #lh f")
        .params(&[named("notes", "number", "With `#set hand(labels: bracket)`: how many notes of the chord the hand takes, from the bottom. Default: all of them.")]).object(),
    C::new(&["hand"], "Fingering", Note, "A hand mark at the preceding note: `#hand(right)` is the same as `rh`, `#hand(left)` as `lh`.", "c4 #hand(left) d e f")
        .params(&[
            req("hand", "right | left", "Which hand plays the note."),
            named("notes", "number", "With `#set hand(labels: bracket)`: how many notes of the chord the hand takes, from the top for the right hand and from the bottom for the left. Default: all of them."),
        ]).object(),
    C::new(&["sul"], "Fingering", Here,
        "Play the bracketed music on one string: prints *sul G* (or the string's Roman numeral, with `#set sul(style: roman)`) and a dashed line over the music. The string is a letter (`g`, `d`, `a`, `e`, `c`) or a number counted from the highest string (`4`), which always prints as a Roman numeral.",
        "#sul(g)[ d'4 e f g ]")
        .params(&[req("string", "letter | number", "The string: `g`, `d`, `4`."), BEFORE, AFTER, ALONG])
        .music("notes").object(),
    C::new(&["barre"], "Fingering", Here,
        "A barré over the bracketed music: prints C V (½C V for a partial barré) and a line over the music, and steers the automatic fret choice to that fret.",
        "#barre(5)[ a,4 c e a ]")
        .params(&[
            req("fret", "number", "The fret the finger lies across."),
            named("partial", "bool", "A partial barré (½C)."),
            BEFORE,
            AFTER,
            ALONG,
        ])
        .music("notes").object(),
    // ── Harp and organ ──
    C::new(&["pedals"], "Harp and organ", Here,
        "Harp pedals from here on. All seven pedals make a full setting, printed as a pedal diagram; fewer make a change, printed as note names (C♯ F♮). Pedals are spelled like notes: `d`, `cs`, `bf` (B♭), `en`; a pedal with no accidental is natural and `|` is only for reading. `auto` works out a full setting from the notes that follow. The music is checked against the pedals, and a note they cannot play gives a warning. Text in brackets is printed instead of the pedals.",
        "#pedals(\"d cs bf | ef f g a\") c4 d e f | #pedals(\"cn\") c1")
        .params(&[
            opt("pedals", "string | auto", "The pedals, `\"d c b | e f g a\"`, or `auto`."),
            named("show", "diagram | names | none", "How to print it; `none` changes the pedals silently. Default: a diagram for a full setting, names for a change (`pedals.opening`, `pedals.changes`)."),
            named("enclosure", "none | box | circle", "A frame round a change. Overrides `pedals.enclosure`."),
            named("placement", "between | above | below", "Centred between the harp's staves (default), above the staff it is written in, or below it. Overrides `pedals.placement`."),
        ])
        .text("text").object(),
    C::new(&["levers"], "Harp and organ", Here,
        "A lever harp's levers from here on. Strings are spelled like notes: with an octave (`fs4`, C4 is middle C) one string, without one (`fs`) every string of that letter. All seven letters make a full setting, printed as note names; fewer make a change, printed as a hollow diamond on the staff for a single string and as a name for a whole letter. `auto` works out a full setting from the notes that follow. The music is checked against the levers, and a note they cannot play gives a warning. What the strings sound with the levers down is `levers.tuning`, E♭ major by default.",
        "#levers(\"c d e f g a b\") c'4 d e f | #levers(\"fs5\") fs1")
        .params(&[
            req("levers", "string | auto", "The strings, `\"c d ef f g a bf\"`, `\"fs4 cs5\"`, or `auto`."),
            named("show", "diamonds | names | none", "How to print it; `none` changes the levers silently. Overrides `levers.opening` and `levers.changes`."),
            named("placement", "between | above | below", "Where the names go: between the harp's staves (default), above the staff it is written in, or below it. Overrides `levers.placement`."),
        ]).object(),
    C::new(&["salzedo"], "Harp and organ", Note,
        "A harp technique's sign, from Carlos Salzedo's *Modern Study of the Harp*, at the note, rest or spacer before it: `c4 #salzedo(thunder)`. Signs go above the staff (below it for the lower voice), and those that damp with both hands between the harp's staves. Explain a sign in words where it first appears.",
        "c4 #salzedo(thunder) d r #salzedo(damp-both) e #salzedo(tam-tam, placement: below)")
        .params(&[
            req("sign", "suppleness | oboic-flux | thunder | whistling | metallic | metallic-one-string | tam-tam | upper-end | timpanic | fluidic-left | fluidic-right | aeolian-up | aeolian-down | isolated | snare-drum | muffle | damp-both | damp-low | damp-below | damp-above | metal-rod | tuning-key | tuning-key-handle | tuning-key-shank | tuning-key-gliss | string-noise", "The sign."),
            named("placement", "above | below | between", "Where it goes: above or below the staff, or between the harp's staves. Default: the sign's usual place."),
        ]).object(),
    C::new(&["registration"], "Harp and organ", Here,
        "An organ registration: one block with a line per division, then the couplers, from the next note on. The opening registration goes above the first system, at its left; later ones above their staff. A value in quotes is printed as written, with footages typeset (`8'` → 8′, `2 2/3'` → 2⅔′); a value in brackets is Typst markup.",
        "#registration(sw: \"Gedackt 8', Oboe 8'\", gt: \"Principal 8'\", ped: \"Subbass 16'\", couplers: \"Sw/Gt\") c4 d e f")
        .params(&[
            named("sw", "string | markup", "Swell."),
            named("gt", "string | markup", "Great."),
            named("ch", "string | markup", "Choir."),
            named("pos", "string | markup", "Positive."),
            named("solo", "string | markup", "Solo."),
            named("bomb", "string | markup", "Bombarde."),
            named("echo", "string | markup", "Echo."),
            named("ped", "string | markup", "Pedal."),
            named("couplers", "string | array", "Couplers, `\"Sw/Gt, Gt/Ped\"` or `(\"Sw/Gt\", \"Gt/Ped\")`."),
            named("enclosure", "none | box", "Overrides `registration.enclosure`: a frame round the whole block."),
            named("placement", "auto | staff | system", "Overrides `registration.placement`: above its staff, or above the whole system."),
        ]).object(),
    C::new(&["stop-jamb"], "Harp and organ", Here,
        "A picture of the organ's drawknobs at the next note: every stop as a knob with its name, by division, those on the left jamb and those on the right, with the couplers between them. A `+` before a stop draws it: its knob is filled.",
        "#stop-jamb(sw: \"+Gedackt 8', Oboe 8'\", gt: \"+Principal 8', Mixture IV\", ped: \"+Subbass 16'\", couplers: \"+Sw/Gt\") c4 d e f")
        .params(&[
            named("sw", "string | array", "Swell: `\"+Gedackt 8', Oboe 8'\"` or `(\"+Gedackt 8'\", \"Oboe 8'\")`."),
            named("gt", "string | array", "Great."),
            named("ch", "string | array", "Choir."),
            named("pos", "string | array", "Positive."),
            named("solo", "string | array", "Solo."),
            named("bomb", "string | array", "Bombarde."),
            named("echo", "string | array", "Echo."),
            named("ped", "string | array", "Pedal."),
            named("couplers", "string | array", "Couplers, `\"+Sw/Gt, Gt/Ped\"`."),
            named("placement", "auto | staff | system", "Overrides `stop-jamb.placement`: above its staff, or above the whole system."),
        ]).object(),
    C::new(&["manual"], "Harp and organ", Here,
        "The division this staff plays from the next note on, above the staff: *Gt.*, *Sw.*. Text in brackets is printed instead.",
        "#manual(sw) c4 d e f | #manual(gt) g1")
        .params(&[
            req("division", "gt | sw | ch | pos | solo | bomb | echo | ped", "The division."),
            named("placement", "above | below", "Default `above`."),
        ])
        .text("text").object(),
    C::new(&["stops"], "Harp and organ", Here,
        "Stops added and taken off at the next note, above the staff: + Trumpet 8′, − Mixture. Text in brackets is printed instead, for pistons and anything else (`#stops[Gen. 4]`).",
        "c4 d #stops(add: \"Trumpet 8'\", off: \"Mixture\") e f")
        .params(&[
            named("add", "string | array", "Stops to add."),
            named("off", "string | array", "Stops to take off."),
            named("division", "gt | sw | ch | pos | solo | bomb | echo | ped", "Name the division before the changes (Sw.: + Oboe 8′)."),
            named("placement", "above | below", "Default `above`."),
        ])
        .text("text").object(),
    C::new(&["drawbars"], "Harp and organ", Here,
        "A drawbar organ's setting from the next note on, as a drawbar diagram or its registration number (88 8000 000).",
        "#drawbars(\"88 8000 000\") c4 d e f")
        .params(&[
            req("setting", "string", "Nine digits 0–8 for a manual (spaces are ignored), two for the pedal."),
            named("manual", "upper | lower | pedal", "Which manual; labelled when not `upper`. Default `upper`."),
            named("show", "diagram | numbers | both", "Overrides `drawbars.show`."),
        ]).object(),
    // ── Parts and cues ──
    C::new(&["cue"], "Parts and cues", Here,
        "A cue: the bracketed music is this part's own (usually rests); over it, the notes another part plays at the same time are drawn small, labelled with that part's name. The cue reads the other part's music when the score is engraved, so it always matches. Cues appear in part scores only, unless `cues.in-score` is on. The part comes first, then named options in any order; every `cues` style setting can be given to one cue.",
        "R | #cue(@oboe)[R] | c1")
        .params(&[
            req("part", "@label", "The part to cue: `@oboe`, `@violin1`."),
            named("staff", "number", "The staff of a multi-staff part, from 1. Default 1."),
            named("voice", "number", "The voice on that staff, from 1. Default 1."),
            named("label", "short | full | none | text", "Overrides `cues.label`."),
            named("octave", "number", "Moves this cue by whole octaves, e.g. `-1`."),
            named("clef", "source | host", "Overrides `cues.clef`."),
            named("transpose", "auto | host | concert | written | interval", "Overrides `cues.transpose`."),
            named("size", "number", "Overrides `cues.size`."),
            named("end-label", "text", "Overrides `cues.end-label`, e.g. `end-label: Play`."),
            named("dynamics", "bool", "Overrides `cues.dynamics`."),
            named("articulations", "bool", "Overrides `cues.articulations`."),
            named("slurs", "bool", "Overrides `cues.slurs`."),
            named("text", "bool", "Overrides `cues.text`."),
            named("lyrics", "bool", "Overrides `cues.lyrics`."),
            named("ornaments", "bool", "Overrides `cues.ornaments`."),
            named("techniques", "bool", "Overrides `cues.techniques`."),
            named("fermatas", "bool", "Overrides `cues.fermatas`."),
            named("beams", "bool", "Overrides `cues.beams`."),
            named("tuplets", "bool", "Overrides `cues.tuplets`."),
            named("chord-symbols", "bool", "Overrides `cues.chord-symbols`."),
            named("grace-notes", "bool", "Overrides `cues.grace-notes`."),
            named("lines", "bool", "Overrides `cues.lines`."),
            named("label-placement", "stem | above", "Overrides `cues.label-placement`."),
            named("label-pitch", "bool", "Overrides `cues.label-pitch`."),
            named("label-octave", "bool", "Overrides `cues.label-octave`."),
            named("label-staff-gap", "number", "Overrides `cues.label-staff-gap`."),
            named("label-gap", "number", "Overrides `cues.label-gap`."),
            named("clef-position", "before | after", "Overrides `cues.clef-position`."),
        ])
        .music("music").object(),
    C::new(&["instrument-change"], "Parts and cues", Here,
        "The player changes instrument, from here to the end of the part or the next change: transposition, clef, key signature, range and the name on later systems. The part shows \"To Piccolo\" in the rests before the change and the new instrument's name at its first note; the `instrument-change` and `instrument-label` elements style them.",
        "c''4 d e f | r1 | #instrument-change(piccolo) g4 a b c")
        .params(&[
            req("id", "instrument id", "The instrument to change to: `piccolo`, `clarinet-a`."),
            named("name", "string", "Its name, for the first note and later systems. Default: the instrument's own, or the part's where the player returns to the instrument they started on."),
            named("short", "string", "Its short name, for later systems."),
            named("staff", "auto | change | new", "What happens to the staff where the instrument needs another kind: `change` changes the staff from here on, `new` gives the instrument a staff of its own, and `auto` is `new` between percussion instruments and `change` otherwise. Overrides `#set instrument-change(staff: …)`."),
        ]).object(),
    // ── Rules ──
    C::new(&["set"], "Rules", Anywhere,
        "A set rule, as in Typst: change the settings of an element from here on. At the top of a file it applies to the whole score; in a movement, to that movement; in music, to what follows it in the same block. `#set text(…)` takes Typst's `text()` arguments and applies to every text; other text elements (`tempo`, `markup`, `mark`, `title`, …; see the element list) take only their own engraving settings, and their text is styled with a show-set rule, `#show tempo: set text(weight: \"regular\")`, as in Typst; style groups (`beams`, `slurs`, …) take their style settings; `#set page(…)` takes Typst's page arguments and `#set info(…)` the header fields. Engraving settings, `page` and `info` apply to the whole score, so they are set outside music. `#set score(…)` and `#set part(…)` hold settings for the full score or the part scores only, each element's in a dictionary; `#set part(@horn, …)` is for one part score, and `#set part(@oboe, @horn, …)` also limits which players get one.",
        "#set text(size: 9pt) c''4^\"dolce\" d e f")
        .params(&[
            req("element", "element(settings)", "What to set and how: `text(size: 9pt)`, `mark(enclosure: circle)`, `beams(thickness: 0.6)`, `page(paper: \"a5\")`, `info(title: [Sonata])`, `score(page: (paper: \"a3\"), transpose: concert)`."),
        ])
        .syntax("#set element(setting: value, …)"),
    C::new(&["show"], "Rules", Anywhere,
        "A show rule, as in Typst: change how text is shown. The selector is a text element (`tempo`, `mark`, `markup`, `title`, …), text (`\"pizz.\"`, `regex(\"…\")`), a Typst element in text (`strong`, `emph`) or nothing (every text). The transform is any Typst code that a Typst show rule takes, `upper`, `box.with(stroke: 0.5pt)`, `it => [(#it)]` or a show-set rule, `set text(weight: \"regular\")`, which styles the selected text as in Typst. The transform runs to the end of the line; a show-set rule ends at its closing parenthesis. Typst evaluates it on every text it selects, under the same scoping as `#set`. `#show score: …` and `#show part: …` (or `#show part.where(label: \"horn\"): …`) hold rules for the full score or the part scores only: a set rule, or a function such as `it => { show names: none; it }`.",
        "#show \"pizz.\": smallcaps\nc4_\"pizz.\" d e f")
        .params(&[
            req("selector", "element | string | regex | Typst element", "What to transform; nothing before the `:` selects every text."),
            req("transform", "Typst code", "What to show instead: a function, `set` rule or content."),
        ])
        .syntax("#show selector: transform"),
    C::new(&["only"], "Parts and cues", Here,
        "Commands that apply to one kind of output only: line breaks, page-turn texts or labels for the part scores, or marks for the full score. The brackets may hold commands only, no notes or rests.",
        "c1 #only(in: parts)[#break] d1")
        .params(&[named("in", "score | parts", "The output the commands apply to. Required.")])
        .music("commands"),
    // ── Blocks and header ──
    C::new(&["part"], "Blocks and header", Structure,
        "A part: one player's music. The label names the player; `instrument:` (or the label) names the instrument they start on. In a work with movements, each movement holds the parts that play in it; a player with no part in a movement is tacet there. Names given in one movement carry over to the others.",
        "#part(violin1, name: \"Violin I\", short: \"Vln. I\")[ c4 d e f | g1 ]")
        .at("top level, movement")
        .params(&[
            req("label", "label", "The instrument id, optionally numbered: `violin1`. Unique in the project; everything else refers to the part by it, as `@violin1`."),
            opt("name", "string", "The full name, printed before the first system. `\"\"` hides it."),
            opt("short", "string", "The short name, printed before later systems."),
            named("instrument", "instrument id", "The instrument the player starts on: `instrument: clarinet-a`. Default: the label without its number. Change it later with `#instrument-change(…)`."),
            named("part-score", "label", "A part score shared with the other players who name it: `part-score: flutes` makes `flutes.pdf`. The player then gets no part score of their own."),
        ])
        .music("music"),
    C::new(&["staff"], "Blocks and header", Structure,
        "One staff of a part with several (piano, harp, organ). Holds music and `#lyrics`.",
        "#part(piano)[ #staff[ c4 d e f ] #staff[ c,1 ] ]")
        .at("in a part")
        .music("music"),
    C::new(&["dynamics"], "Blocks and header", Structure,
        "A line of spacers that runs beside the music from where it is written and carries dynamics, hairpins and other marks at beats where no note starts. Write it first to cover the whole staff. In a part, beside its `#staff[ … ]` blocks, it starts with the music and its marks are centred between the two staves (the ones it is written between, or the first two). It never changes stems or rests.",
        "#part(violin)[ #dynamics[ s2 s2-< | s1-f ] c1 | d1 ]")
        .at("in music, a part or a staff")
        .params(&[opt("place", "above | below | auto", "Where its marks go: above or below the staff, or `auto` (the default): where the staff's dynamics go, or between the staves for a line beside them (then `above` is above the first staff and `below` is below the last).")])
        .music("spacers"),
    C::new(&["chords"], "Blocks and header", Structure,
        "Chord symbols, each written as a quoted string before the spacer it goes on. In music it is a line that runs beside the staff from where it is written; at the top level it is the score's system-wide chord line, drawn above each group of staves (`chords.system`). It never changes stems or rests. Options such as `color` adjust every symbol; `#chord-symbol(…)[G7]` adjusts one.",
        "#part(guitar)[ #chords[ C s2 G7 s2 | C s1 ] e2 d | c1 ]")
        .at("at the top level, or in music, a part or a staff")
        .params(&[opt("place", "above | below | auto", "In music only: where the symbols go, above or below the staff, or `auto` (the default): `chords.place`.")])
        .music("spacers").object(),
    C::new(&["lyrics"], "Blocks and header", Structure,
        "One verse of lyrics, set under the first voice. Options adjust every syllable; `#lyric(…)[Glo-]` adjusts one. `syl-` continues a word, `_` skips a note, `~` joins two words on one note, `|` is ignored; `#include \"verse.txt\"` reads the syllables from a file.",
        "#part(soprano)[ c4 d e #lyrics(verse: \"1.\")[ Glo- ri- a ] ]")
        .at("in a part or staff")
        .params(&[named("verse", "string", "A label printed before the verse's first syllable: `verse: \"2.\"`.")])
        .text("syllables").object(),
    C::new(&["lyric"], "Blocks and header", Structure,
        "A syllable with options: `#lyric(color: red)[Glo-]`, where a plain one is written bare.",
        "#part(soprano)[ c4 d e #lyrics[ #lyric(color: red)[Glo-] ri- a ] ]")
        .at("in `#lyrics`")
        .text("syllable")
        .object(),
    C::new(&["chord-symbol"], "Blocks and header", Structure,
        "A chord symbol with options: `#chord-symbol(dy: -1)[C7]`, where a plain one is written bare.",
        "#part(guitar)[ #chords[ #chord-symbol(color: red)[C7] s1 ] c1 ]")
        .at("in `#chords`")
        .text("symbol")
        .object(),
    C::new(&["numerals"], "Blocks and header", Structure,
        "Roman numeral analysis, each numeral written before the spacer it goes on: `V7`, `viio6/5`, `V7/V`, with a key before it (`G: V7`) or two readings of a pivot chord (`vi|G: ii`). In music it is a line that runs beside the staff from where it is written; at the top level it is the score's own line, drawn below each system (`numerals.system`). `#numeral[…]` writes one on a note.",
        "#part(piano)[ #numerals[ I s2 V7 s2 | I s1 ] <c e g>2 <b d f g> | <c e g>1 ]")
        .at("at the top level, or in music, a part or a staff")
        .params(&[opt("place", "above | below | auto", "In music only: where the numerals go, above or below the staff, or `auto` (the default): `numerals.place`.")])
        .music("spacers").object(),
    C::new(&["numeral"], "Blocks and header", Structure,
        "A Roman numeral on the note before it, `c4 #numeral[V7]`, or in `#numerals` one with options: `#numeral(color: red)[V7]`.",
        "#part(piano)[ <c e g>2 #numeral[I] <b d g>2 #numeral[V6] ]")
        .at("after a note, or in `#numerals`")
        .text("numeral")
        .object(),
    C::new(&["figured-bass"], "Blocks and header", Structure,
        "Figured bass, each column of figures in angle brackets, the highest first, before the time it takes: `<6>2 <6 4>2`. `#`, `b` and `n` are accidentals, `6\\` and `5/` have a stroke through them, `_` leaves a row empty and `-` holds the figure before with a line. In music it is a line that runs beside the staff from where it is written; at the top level it is the score's own line, drawn below each system (`figured-bass.system`). `#figures[…]` writes one column on a note.",
        "#part(cello)[ #figured-bass[ <6>2 <6 5>2 | <_>1 ] e2 f | g1 ]")
        .at("at the top level, or in music, a part or a staff")
        .params(&[opt("place", "above | below | auto", "In music only: where the figures go, above or below the staff, or `auto` (the default): `figured-bass.place`.")])
        .music("spacers").object(),
    C::new(&["figures"], "Blocks and header", Structure,
        "Figures on the bass note before them, `c4 #figures[6 4]`, or in `#figured-bass` a column with options: `#figures(color: red)[6 4]`.",
        "#part(cello)[ e2 #figures[6] f #figures[6 5] | g1 ]")
        .at("after a note, or in `#figured-bass`")
        .text("figures")
        .object(),
    C::new(&["global"], "Blocks and header", Structure,
        "Changes over time that apply to every part: spacers (`s1*4`) and structural commands such as `#key`, `#meter`, `#mark` and `#break`.",
        "#global[ s1*2 #meter(3/4) ]\n#part(flute)[ c1 | d | e2. ]")
        .at("top level, movement")
        .music("spacers and commands"),
    C::new(&["movement"], "Blocks and header", Structure,
        "One movement of a work. Its body holds what the top level of a file holds, for that movement only.",
        "#movement(adagio, title: \"Adagio\")[ #part(flute)[ c1 ] ]")
        .at("top level")
        .params(&[
            opt("handle", "label", "How the rest of the project names the movement (`--movement adagio`); never printed."),
            opt("title", "string", "The full name, printed in the movement's heading."),
        ])
        .music("top-level content"),
    C::new(&["let"], "Blocks and header", Structure,
        "A variable: music inserted with `#name`, each time as a fresh copy. With `line.with(…)` it is a line type of your own instead: `#line`, `#vline`, `#cresc` or `#dim` with these options, which each use can add to (`#pressure(text: \"more\")[ … ]`).",
        "#let motif = [ c8 d e f ]\n#part(flute)[ #motif #motif ]")
        .at("top level, movement")
        .syntax("#let name = [music]"),
    C::new(&["include"], "Blocks and header", Structure,
        "Read a file where it is written, relative to the file that contains the `#include`. Inside a part, the file is that part's music: `#part(cello)[ #include \"parts/cello/2.ras\" ]`.",
        "#include \"parts/flute.ras\"")
        .at("anywhere")
        .syntax("#include \"path\""),
];

/// The dynamics entry (its names list is only a sample of `DYNAMICS`).
fn dynamics_entry() -> &'static CommandDoc {
    &COMMANDS[0]
}

/// Look a command up by any of its names. Returns the entry and the name to
/// dispatch on: the canonical name, or for dynamics the dynamic itself.
pub fn lookup(name: &str) -> Option<(&'static CommandDoc, &str)> {
    if DYNAMICS.contains(&name) {
        return Some((dynamics_entry(), name));
    }
    // The parser asks for almost every word of the music.
    static BY_NAME: OnceLock<HashMap<&str, &CommandDoc>> = OnceLock::new();
    let by_name = BY_NAME.get_or_init(|| {
        let mut m = HashMap::new();
        for c in COMMANDS {
            for n in c.names.iter().filter(|n| **n != "…") {
                m.entry(*n).or_insert(c);
            }
        }
        m
    });
    by_name.get(name).map(|c| (*c, c.name()))
}

/// True if `name` is a command (so it cannot be a variable name).
pub fn is_command(name: &str) -> bool {
    lookup(name).is_some()
}

/// All command names (including aliases).
pub fn all_names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().flat_map(|c| c.names.iter().copied()).filter(|n| *n != "…").chain(DYNAMICS.iter().copied())
}

/// Commands that had another name in an earlier release: the old one and the
/// new one. The old name is an error with one fix, which the editors offer and
/// `rastrum migrate` applies.
const RENAMED: &[(&str, &str)] = &[
    ("time", "meter"),
    ("stemup", "set note(stem: up)"),
    ("voiceOne", "set note(stem: up)"),
    ("stemdown", "set note(stem: down)"),
    ("voiceTwo", "set note(stem: down)"),
    ("stemauto", "set note(stem: auto)"),
    ("oneVoice", "set note(stem: auto)"),
];

/// What the command that was once called `name` is called now.
pub fn renamed(name: &str) -> Option<&'static str> {
    RENAMED.iter().find(|r| r.0 == name).map(|r| r.1)
}

/// Suggest the closest known command for a misspelled one.
pub fn suggest(name: &str) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for n in all_names() {
        let d = distance(n, name);
        if best.map_or(true, |b| d < b.1) {
            best = Some((n, d));
        }
    }
    best.filter(|b| b.1 <= 2 && name.len() > 2).map(|b| b.0)
}

pub(crate) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + (ca != *cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry is implemented by the parser and its example parses cleanly.
    #[test]
    fn every_example_parses() {
        for c in COMMANDS {
            assert!(!c.example.is_empty(), "#{} has no example", c.name());
            if c.scope == Scope::Structure {
                // A whole file; includes read a one-part file.
                let loader = |_: &str| Ok::<_, String>("#part(flute)[ c1 ]".to_string());
                let (_, diags, _) = crate::parser::parse_project(c.example, &loader);
                let errors: Vec<_> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
                assert!(errors.is_empty(), "example of #{} fails: {}\n{errors:?}", c.name(), c.example);
                assert!(c.names.iter().any(|n| c.example.contains(&format!("#{n}"))), "example of #{} does not use it", c.name());
                continue;
            }
            let src = if c.scope == Scope::TopLevel { format!("{}\n#part(flute)[ c1 ]", c.example) } else { format!("#part(flute)[ {} ]", c.example) };
            let (_, diags, _) = crate::parser::parse(&src);
            let errors: Vec<_> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
            assert!(errors.is_empty(), "example of #{} fails: {src}\n{errors:?}", c.name());
            let names: Vec<&str> = if c.category == "Dynamics" && c.name() == "p" { vec!["p"] } else { c.names.to_vec() };
            // Dynamics and hairpins are written bare; `#cresc` and `#dim` with `#`.
            let used = |n: &str| (c.category == "Dynamics" && c.example.contains(&format!("-{n}"))) || c.example.contains(&format!("#{n}"));
            assert!(names.iter().any(|n| used(n)), "example of #{} does not use it", c.name());
        }
    }

    /// An old name is an error with the new name as its one fix.
    #[test]
    fn an_old_name_suggests_the_new_one() {
        for (old, now) in RENAMED {
            assert!(!is_command(old) && is_command(now.split(' ').next().unwrap()), "#{old}");
            // (Even with a variable of a similar name.)
            let src = if *old == "time" {
                format!("#let {old}s-x = [ c4 ]\n#{old}(3/4)\n#part(flute)[ c2. | #{old}(3/4) c ]")
            } else {
                format!("#let {old}s-x = [ c4 ]\n#part(flute)[ c2 #{old} c | #{old} c1 ]")
            };
            let (_, diags, _) = crate::parser::parse(&src);
            assert_eq!(diags.len(), 2, "{diags:?}");
            for d in &diags {
                assert_eq!(d.suggestions.iter().map(|s| (&src[s.start..s.end], s.replacement.as_str())).collect::<Vec<_>>(), [(*old, *now)]);
            }
        }
    }

    /// Every name, alias and dynamic reaches the parser's implementation.
    #[test]
    fn every_name_is_implemented() {
        for n in all_names() {
            let (c, _) = lookup(n).unwrap();
            if c.scope == Scope::Structure {
                // Parsed by the parser's structure code; their examples cover them.
                assert!(crate::parser::STRUCTURE.contains(&n) || crate::parser::HEADER_KEYS.contains(&n), "#{n}");
                continue;
            }
            let mut src = format!("#{n}");
            for p in c.positional().filter(|p| p.kind == ParamKind::Required) {
                let v = match p.name {
                    "tonic" => "d",
                    "meter" => "3/4",
                    "name" => "bass",
                    "length" => "4",
                    "octaves" => "1",
                    "pitch" => "concert",
                    "direction" => "up",
                    "on" => "off",
                    "part" => "@oboe",
                    "element" | "selector" | "transform" => "x",
                    "id" => "piccolo",
                    "hand" => "right",
                    "string" => "g",
                    "fret" => "5",
                    "division" => "gt",
                    "setting" => "\"888000000\"",
                    "sign" => "thunder",
                    "levers" => "auto",
                    "note" => "d",
                    "holes" => "\"123 | 1\"",
                    other => panic!("no sample value for parameter `{other}`"),
                };
                src = format!("#{n}({v})");
            }
            // Commands with required named arguments.
            match n {
                "cue" => src = "#cue(@oboe)".into(),
                "set" => src = "#set text(size: 9pt)".into(),
                "show" => src = "#show tempo: upper\n".into(),
                "only" => src = "#only(in: parts)".into(),
                "tuning" => src = "#tuning(preset: drop-d)".into(),
                "capo" => src = "#capo(fret: 2)".into(),
                "beamgroups" | "beaming" => src = format!("#{n}(2+2)"),
                "position" => src = "#position(fret: 5)".into(),
                "registration" => src = "#registration(gt: \"Principal 8'\")".into(),
                "stop-jamb" => src = "#stop-jamb(gt: \"+Principal 8'\")".into(),
                "stops" => src = "#stops(add: \"Oboe 8'\")".into(),
                "notehead" | "head" => src = format!("#{n}(x)"),
                "note" | "rest" | "accidental" | "dots" | "flag" | "beam" | "bar-number" | "stem" => src = format!("#{n}(dy: 1)"),
                _ => {}
            }
            match c.body {
                Body::Text if n == "dynamic" => src.push_str("[mf]"),
                Body::Text => src.push_str("[x]"),
                Body::Music if n == "only" => src.push_str("[break]"),
                Body::Music if n == "divisi" => src.push_str("[c8 d e][a8 b c]"),
                Body::Music => src.push_str("[c8 d e]"),
                Body::None => {}
            }
            let full = if c.scope == Scope::TopLevel { format!("{src}\n#part(flute)[ c1 ]") } else { format!("#part(flute)[ c4 {src} d ]") };
            let (_, diags, _) = crate::parser::parse(&full);
            let errors: Vec<_> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
            assert!(errors.is_empty(), "#{n}: {full}\n{errors:?}");
        }
    }

    #[test]
    fn signatures() {
        assert_eq!(lookup("mark").unwrap().0.signature(), "#mark(enclosure: box | circle | none, …)[label]");
        assert_eq!(lookup("fermata").unwrap().0.signature(), "#fermata(shape?, placement: above | below | auto, …)[notes]");
        assert_eq!(lookup("decresc").unwrap().1, "dim");
        assert_eq!(lookup("dynamic").unwrap().0.signature(), "#dynamic(style?, parentheses: bool, thickness: number, color: color, before: string | markup, after: string | markup, along: (percent: string | markup, …) | string | markup, text-position: outside | inline, opening: number, placement: above | below | auto, …)[dynamic]");
        assert_eq!(lookup("<").unwrap().0.signature(), "#<");
        assert_eq!(lookup("sfz").unwrap().1, "sfz");
    }
}
