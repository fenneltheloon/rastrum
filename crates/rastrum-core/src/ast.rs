//! Syntax tree for Rastrum source files.

use crate::pitch::{Frac, Mode};
use crate::tweak::{Tw, Tweak};

/// A range of global byte offsets in a project's sources (see
/// [`Sources`](crate::source::Sources)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Spans hash as nothing: the hash of a value is the hash of its content, not
/// of where in the source it was written, so that layout results stay valid
/// when an edit moves music without changing it (see
/// [`incremental`](crate::incremental)). Equal spans still hash equally. Only
/// [`hash128_with_spans`](crate::incremental::hash128_with_spans) counts them.
impl std::hash::Hash for Span {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        crate::incremental::hash_span(self, state);
    }
}

#[derive(Clone, Debug, Default, Hash)]
pub struct Document {
    /// Header fields (`#set info(title: […])`, `#set info(composer: […])`, …) in order.
    pub header: Vec<(String, String)>,
    /// Top-level directives applying to every part (`key`, `meter`, `tempo`, …).
    pub globals: Vec<Item>,
    /// The `#global[ … ]` block: a timeline of spacers and structural commands
    /// (time, key, marks, breaks) that applies to every part.
    pub global_music: Vec<Item>,
    /// The top-level `#chords[ … ]` blocks: one system-wide line of chord
    /// symbols on spacers, drawn above each group of staves (`chords.system`).
    pub system_chords: Vec<Item>,
    /// The same of `#numerals[ … ]` and of `#figured-bass[ … ]`.
    pub system_numerals: Vec<Item>,
    pub system_figures: Vec<Item>,
    /// Settings from set rules, as dotted keys (`beams.thickness`).
    pub style: Vec<StyleEntry>,
    /// Set and show rules for text, written at this level (the whole file, or
    /// the whole movement): Typst evaluates them on every text they select.
    pub rules: Vec<Rule>,
    /// Rules written in music, each with the scope it continues (see
    /// [`ScopeNode`]). Only the work's top document holds them.
    pub scopes: Vec<ScopeNode>,
    pub parts: Vec<PartDef>,
    /// Parts hidden by `#show @label: none`: they are read (a cue can show
    /// them) but get no staff in this output.
    pub hidden_parts: Vec<(String, Span)>,
    /// `#set score(…)`, `#set part(…)` and `#set part(@horn, …)`, in order.
    pub outputs: Vec<OutputBlock>,
    /// `#movement(handle, title: "Name")[ … ]` blocks, in order. Empty for a work of
    /// one movement written without them.
    pub movements: Vec<Movement>,
    /// Which movement and part each included file belongs to (for compiling one
    /// file of a project in context).
    pub file_owners: Vec<FileOwner>,
    /// The ```` ```typst … ``` ```` blocks at this level, in order.
    pub typst: Vec<TypstBlock>,
}

/// A ```` ```typst … ``` ```` block between the parts or the movements (see
/// [`embed`](crate::embed)).
#[derive(Clone, Debug, Hash)]
pub struct TypstBlock {
    /// The code, trimmed.
    pub code: String,
    pub contents: crate::embed::Contents,
    /// The folder of the file it is in, from the main file's.
    pub dir: String,
    /// It comes after a part of its movement, or of the score.
    pub after_parts: bool,
    /// How many movements come before it (in the work's own blocks).
    pub movements_before: usize,
    /// The movement it is in, counted from 0 (set by [`embed::blocks`](crate::embed)).
    pub movement: Option<usize>,
    pub span: Span,
}

/// One movement of a work: what the top level of a file holds, for that
/// movement only.
#[derive(Clone, Debug, Default, Hash)]
pub struct Movement {
    /// `adagio` in `#movement(adagio)`: how the rest of the project names the movement.
    pub handle: Option<(String, Span)>,
    /// The full name, printed in the heading (`title: "Adagio"`, or `#set info(title: […])` inside).
    pub title: Option<String>,
    /// The movement's own header fields, commands, `global`, style, parts and
    /// output blocks.
    pub doc: Document,
    pub span: Span,
}

/// An included file and where in the project it was included.
#[derive(Clone, Debug, Hash)]
pub struct FileOwner {
    pub file: String,
    /// Index of the movement it is inside, if any.
    pub movement: Option<usize>,
    /// Label of the part it is inside, if any.
    pub part: Option<String>,
}

/// Which output a `#set score(…)` or `#set part(…)` applies to.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum OutputTarget {
    /// `#set score(…)`: the full score.
    Score,
    /// `#set part(…)` or `#set part(@oboe, @horn, …)`: every part score, or those listed.
    Parts { only: Option<Vec<(String, Span)>> },
    /// `#set part(@horn, …)`: one part score.
    Part(String, Span),
    /// `#set lead-sheet(…)`: the lead sheet.
    LeadSheet,
}

/// Settings for one kind of output: header fields, top-level commands and
/// style entries that apply on top of the main file's when building it.
#[derive(Clone, Debug, Hash)]
pub struct OutputBlock {
    pub target: OutputTarget,
    pub header: Vec<(String, String)>,
    pub globals: Vec<Item>,
    pub style: Vec<StyleEntry>,
    pub rules: Vec<Rule>,
    /// Parts hidden in this output by `#show @label: none`.
    pub hidden_parts: Vec<(String, Span)>,
    pub span: Span,
}

/// A set or show rule for text, kept as Typst source for Typst to evaluate.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Rule {
    pub kind: RuleKind,
    /// The element it applies to (`tempo`, `markup`, `text`), or empty for a
    /// show rule with a Typst selector (`"pizz."`, `strong`) or none.
    pub element: String,
    /// A show rule's Typst selector, when `element` is empty.
    pub selector: String,
    /// `.where(verse: 2)` after the element: the rule applies only to the
    /// texts whose fields have these values.
    pub fields: Vec<(&'static str, crate::rules::FieldValue)>,
    /// A set rule's `text()` arguments (`#set text(…)`), or a show rule's
    /// transform (`upper`, `set text(…)`).
    pub body: String,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleKind {
    Set,
    Show,
}

/// A rule written in music. It applies to what follows it in its block: texts
/// carry the id of the innermost scope they are in (1 + the index in
/// [`Document::scopes`]; 0 is outside every rule written in music).
#[derive(Clone, Debug, Hash)]
pub struct ScopeNode {
    pub parent: u32,
    pub rule: Rule,
}

#[derive(Clone, Debug, Hash)]
pub struct StyleEntry {
    pub key: String,
    pub value: serde_json::Value,
    pub span: Span,
}

#[derive(Clone, Debug, Hash)]
pub struct PartDef {
    /// The part's label, `violin1` in `#part(violin1)`: unique in the project; referred to as `@violin1`. Cues and output
    /// settings refer to the part by it.
    pub handle: String,
    pub handle_span: Span,
    /// The starting instrument's id: `instrument:` if given, else the label
    /// without its trailing number.
    pub instrument: String,
    /// Where `instrument:` was given; `None` when it comes from the label.
    pub instrument_span: Option<Span>,
    pub name: Option<String>,
    pub short_name: Option<String>,
    pub staves: Vec<StaffDef>,
    /// The rules in music in effect where the part's music starts (those
    /// written before its first note): for texts that belong to no note.
    pub scope: u32,
    pub span: Span,
    /// The sketch part made from music written at the top level of a file
    /// with no `#part` blocks.
    pub implicit: bool,
}

impl PartDef {
    /// True if the part has any music (a player-list entry has none).
    pub fn has_music(&self) -> bool {
        !self.staves.is_empty()
    }
}

#[derive(Clone, Debug, Default, Hash)]
pub struct StaffDef {
    pub voices: Vec<Vec<Item>>,
    /// Verses of lyrics, each attached to the first voice.
    pub lyrics: Vec<Verse>,
    pub span: Span,
}

/// One `#lyrics[ … ]` block.
#[derive(Clone, Debug, Default, Hash)]
pub struct Verse {
    /// `#lyrics(verse: "2.")`: printed before its first syllable.
    pub label: Option<String>,
    pub syllables: Vec<Syllable>,
}

#[derive(Clone, Debug, Hash)]
pub struct Syllable {
    pub text: String,
    /// `foo-`: hyphen to the next syllable.
    pub hyphen: bool,
    /// `_`: no syllable, extend the previous one (melisma).
    pub skip: bool,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
    /// `#lyric(…)[Glo-]`, and the options of its `#lyrics(…)`.
    pub tweak: Tw,
    /// Where it is written.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Accidental {
    DoubleFlat,
    Flat,
    Natural,
    Sharp,
    DoubleSharp,
}

#[derive(Clone, Debug, Hash)]
pub struct PitchSpec {
    /// 0 = c … 6 = b
    pub step: u8,
    /// The written accidental: `None` when the note has none and takes its
    /// alteration from the key signature, `Some(0)` for `n` (natural).
    pub alter: Option<i8>,
    /// Octave marks: +1 per `'`, -1 per `,`.
    pub octave_marks: i8,
    /// `!`: always print the accidental.
    pub force_accidental: bool,
    /// `?`: print a cautionary accidental in parentheses.
    pub cautionary: bool,
    /// Drum name, for percussion staves.
    pub drum: Option<String>,
    /// The string to play the note on, counted from the highest (`c4v5`, or
    /// the `v4` of a tab note).
    pub string: Option<u8>,
    /// A tab note (`2v4`, `xv5`): the fret, or `None` for a dead note. Its
    /// pitch comes from the tuning and capo.
    pub tab: Option<Option<u8>>,
    /// Fingerings written on this pitch inside a chord: `<c-1 e-3 g-5>`.
    pub fingering: Vec<Fingering>,
    /// `#notehead(…)[…]` written round this pitch inside a chord.
    pub look: HeadLook,
    /// `#accidental(…)[…]` written round this pitch inside a chord.
    pub acc: Tw,
    /// `~` written on this pitch inside a chord (`<c e~ g>4`): where, when
    /// only this note of the chord is tied to the next. `#tie(…)` does the
    /// same.
    pub tie: Option<Span>,
    /// The options of `#tie(…)` on this pitch: `<c e #tie(dashed) g>4`.
    pub tie_tweak: Tw,
    pub span: Span,
}

/// How notes look, as set in music: `#set noteheads(shape: diamond)`,
/// `#set note(stem: up)`, `#set fingering(kind: harp)`. `None`: the style's setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// `noteheads.shape`.
    pub shape: Option<String>,
    /// `noteheads.shape-notes`.
    pub shape_notes: Option<String>,
    /// `noteheads.names`.
    pub names: Option<String>,
    /// `noteheads.color`.
    pub head_color: Option<String>,
    /// `notes.color`.
    pub color: Option<String>,
    /// `fingering.kind`: how the notes' fingerings are read.
    pub fingering: Option<String>,
    /// `notes.stem`: `up`, `down` or `auto`.
    pub stem: Option<String>,
    /// `stem` was set before the `#voices` or `#divisi` the notes are in:
    /// in a bar that two voices share, each voice's stems go its own way.
    pub stem_outside: bool,
}

/// `#notehead(diamond, color: red)` on one note or one pitch of a chord.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct HeadLook {
    pub shape: Option<String>,
    pub color: Option<String>,
    /// The options every object takes, and `parentheses:`.
    pub tweak: Tw,
}

impl HeadLook {
    /// This look inside `outer`, which it wins over: `#notehead(x)[ … ]` round
    /// a note with a look of its own.
    pub fn within(self, outer: &HeadLook) -> HeadLook {
        HeadLook {
            shape: self.shape.or_else(|| outer.shape.clone()),
            color: self.color.or_else(|| outer.color.clone()),
            tweak: crate::tweak::nest(self.tweak, outer.tweak.as_deref()),
        }
    }
}

/// One sign of a fingering, as written. What it means depends on the
/// instrument playing it (see `fingering`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FingerSign {
    /// A run of digits: `3`, `135` (one finger per digit, or a valve
    /// combination on valved brass).
    Digits(String),
    /// `t` (or `T`), with any digits after it: thumb, a thumb valve or
    /// trigger (`t1`), thumb position on cello and bass, toe on organ pedals.
    Thumb(String),
    /// A letter: `h` (heel), `R` and `L` (sticking), or a plucking finger
    /// `p i m a c` after `+`.
    Letter(char),
    /// A harmonica hole with its breath (`4b`, `4d''`, `6bo`, `5ds`), a chord
    /// button of an accordion (`M`, `m`, `dim`), or a finger on its
    /// counter-bass row (`c3`).
    Word(String),
}

/// A fingering attached to a note: `c4-3`, `c4^3`, `c1-4-3`, `e4+i`,
/// `c4-#finger[♭4]`.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Fingering {
    /// The signs, in order: on a single note a substitution (`-4-3`), after
    /// a chord one per note from the lowest.
    pub signs: Vec<FingerSign>,
    /// The signs written with a `/` before them (`-/1`), by their place in
    /// `signs`: a line shows the shift to that finger.
    pub shifts: Vec<usize>,
    /// The signs written with an `x` before them (`-x2`), by their place in
    /// `signs`: the hand extends to that finger.
    pub extended: Vec<usize>,
    /// Written with `+`: the plucking (right) hand of a fretted instrument.
    pub pluck: bool,
    /// Written after a chord (`<c e g>4-135`): one finger per note.
    pub chord: bool,
    pub placement: Placement,
    /// `placement: left` or `right` from `#fingering(…)`.
    pub side: Option<&'static str>,
    /// `#fingering[…]`: text printed as fingering.
    pub text: Option<Markup>,
    /// `#fingering-diagram("123 | 12")`: the holes and keys held down
    /// (`None`: the note's basic fingering), and `direction:` (empty: the
    /// style's).
    pub diagram: Option<(Option<String>, String)>,
    /// `#fingering(editorial: true)`: in parentheses.
    pub editorial: bool,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

impl PitchSpec {
    pub fn is_tab(&self) -> bool {
        self.tab.is_some()
    }
    /// The alteration as written, ignoring any key (for command arguments
    /// such as `#key(fs)`, which are absolute).
    pub fn absolute_alter(&self) -> i8 {
        self.alter.unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Duration {
    /// 0 = breve, 1 = whole, 2 = half, 3 = quarter, 4 = eighth …
    /// stored as the denominator exponent + 1 (breve = 0).
    pub log: u8,
    pub dots: u8,
}

impl Duration {
    pub fn denominator_to_log(d: u32) -> Option<u8> {
        Some(match d {
            0 => 0,
            1 => 1,
            2 => 2,
            4 => 3,
            8 => 4,
            16 => 5,
            32 => 6,
            64 => 7,
            128 => 8,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Articulation {
    Staccato,
    Tenuto,
    Marcato,
    Accent,
    Staccatissimo,
    Fermata,
    Trill,
    Turn,
    Mordent,
    Prall,
    UpBow,
    DownBow,
    /// An accordion's bellows, drawn apart and pushed together.
    BellowsOpen,
    BellowsClose,
    Harmonic,
    Open,
    Stopped,
    Snap,
    /// `#salzedo(thunder)`: a harp technique's sign, and where it goes.
    Harp(&'static crate::salzedo::HarpSign, crate::salzedo::SignPlace),
    Breath,
    /// Bow retake: a comma above the staff after the note.
    Retake,
    Caesura,
}

/// A playing technique drawn from its note, on notation and tab staves alike:
/// what a slide, a bend or a harmonic adds to the note before the command.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum Technique {
    /// `#slide`: a line to the next note.
    Slide { wavy: Option<bool>, text: Option<String>, scope: u32 },
    /// `#slide(in: below)`: into the note from an unspecified pitch.
    SlideIn { below: bool, wavy: Option<bool>, scope: u32 },
    /// `#slide(out: down)`: away from the note to an unspecified pitch.
    SlideOut { down: bool, wavy: Option<bool>, scope: u32 },
    /// `#bend`: the string is bent (or released) to the next note.
    Bend { scope: u32 },
    /// `#bend(1/2, release: true)`: the note itself is bent by this many
    /// quarter tones, and let back down.
    BendBy { quarters: u8, release: bool, scope: u32 },
    /// `#prebend(1)`: the string is bent before it is plucked, by this many
    /// quarter tones; the written pitch is the sounding one.
    PreBend { quarters: u8, scope: u32 },
    /// `#harmonic`, `#harmonic(artificial, touch: 5)`: see `harmonics`.
    Harmonic(HarmonicSpec),
    /// `#let-ring` on one note: open (laissez vibrer) ties.
    LetRing,
}

/// What is known of a harmonic: the options of `#harmonic`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct HarmonicSpec {
    pub kind: HarmonicKind,
    /// Where the string is touched, in semitones above the open string or the
    /// stopped note: one place, or two at once.
    pub touch: Vec<u8>,
    pub partial: Option<u8>,
    /// What the written note is; `None`: what the kind takes.
    pub note: Option<HarmonicNote>,
    /// Print the sounding pitch in brackets.
    pub sounding: Option<bool>,
    /// The note is tied to one with this harmonic.
    pub tied: bool,
    /// It has been worked out for the instrument.
    pub done: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HarmonicKind {
    /// Whatever plays the note.
    #[default]
    Auto,
    Natural,
    Artificial,
    /// Plucked, then touched.
    Touch,
    /// The plectrum and the thumb.
    Pinch,
    /// Touched and plucked by the same hand.
    Harp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HarmonicNote {
    Sounding,
    Touched,
    Stopped,
}

impl Technique {
    /// It leads to the next note.
    pub fn to_next(&self) -> bool {
        matches!(self, Technique::Slide { .. } | Technique::Bend { .. })
    }
    /// The rules in music it is under (see [`ScopeNode`]).
    pub fn scope(&self) -> u32 {
        match self {
            Technique::Slide { scope, .. } | Technique::SlideIn { scope, .. } | Technique::SlideOut { scope, .. } | Technique::Bend { scope } | Technique::BendBy { scope, .. } | Technique::PreBend { scope, .. } => *scope,
            Technique::Harmonic(_) | Technique::LetRing => 0,
        }
    }
    /// It belongs to the end of the note, so to the last of the tied notes a
    /// long note is written as (else to the first).
    pub fn at_end(&self) -> bool {
        self.to_next() || matches!(self, Technique::SlideOut { .. } | Technique::LetRing)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarType {
    Single,
    Double,
    Final,
    RepeatStart,
    RepeatEnd,
    RepeatBoth,
    Dashed,
    Invisible,
}

#[derive(Clone, Debug, Hash)]
pub enum TimeSpec {
    Fraction(u32, u32),
    /// Additive meter, e.g. 3+2+2/8.
    Additive(Vec<u32>, u32),
    Common,
    Cut,
    /// `#meter(none)`: free meter, from here to the next time signature.
    None,
}

/// Where a text goes: `^` above, `_` below, `-` automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Placement {
    Above,
    Below,
    #[default]
    Auto,
}

/// A text size as written in `#markup(size: …)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextSize {
    Pt(f64),
    Mm(f64),
    /// Relative to the default size for this kind of text.
    Em(f64),
}

impl std::hash::Hash for TextSize {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            TextSize::Pt(x) | TextSize::Mm(x) | TextSize::Em(x) => x.to_bits().hash(state),
        }
    }
}

/// Text attached to the music: a plain string (`c4^"dolce"`), or Typst
/// markup (`#markup[*sub.* #p]`) that Typst evaluates.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Markup {
    /// The text: printed as it is, or Typst markup when `markup` is set.
    pub text: String,
    /// `text` is Typst markup (content in `#markup[…]` brackets).
    pub markup: bool,
    pub placement: Placement,
    /// `Some(true)`: system text (above or below the whole system);
    /// `Some(false)`: staff text; `None`: from where it is written
    /// (`#global[ … ]` gives system text, a part gives staff text).
    pub system: Option<bool>,
    /// Horizontal alignment to the note: "start", "middle" or "end".
    pub anchor: &'static str,
    pub size: Option<TextSize>,
    /// Italic / bold, from `style:` / `weight:`; `None`: upright, regular.
    pub italic: Option<bool>,
    pub bold: Option<bool>,
    /// Other named arguments for Typst's `text()`, as Typst source
    /// (`fill: red, tracking: 0.5pt`).
    pub args: String,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
    /// The engraver widens the bar so the text fits inside it, clear of the
    /// next bar's texts (instrument-change warnings).
    pub fit_bar: bool,
    /// Of a registration, `enclosure:` (`none`, `box`) and `placement:`
    /// (`auto`, `staff`, `system`); `None`: the style's choice.
    pub enclosure: Option<String>,
    pub place: Option<String>,
    /// The text's role (the element its rules name); empty: staff or system
    /// text (`expression`, `system-text`).
    pub role: &'static str,
    /// Where it was written (empty for text Rastrum adds), for the preview's
    /// click-to-source. Equal texts written in two places compare equal.
    pub span: Written,
    /// The options every object takes.
    pub tweak: Tw,
    /// It is attached to a barline (`:|^"Fine"`), not to a note.
    pub bar: Option<AtBar>,
}

/// The barline a text is attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AtBar {
    /// How long after the start of the event that holds the text it is.
    pub after: Frac,
    /// It is a start repeat: the text belongs to the bar after the barline,
    /// not to the one before, and is held by an event of that bar.
    pub start: bool,
}

/// A span that is not part of the value it is in: it hashes as nothing (as
/// [`Span`] does) and any two compare equal, so values written in different
/// places stay equal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Written(pub Span);

impl std::hash::Hash for Written {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for Written {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Debug, Hash)]
pub struct TempoSpec {
    pub text: Option<String>,
    pub beat: Option<Duration>,
    pub bpm: Option<String>,
    /// Written as `(4=120)`: print the metronome mark in parentheses.
    pub paren: bool,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
}

/// What [`Command::Adjust`] adjusts of the event before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Adjusted {
    Note,
    Rest,
    Accidental,
    Dots,
    Flag,
    Stem,
}

/// The groups of `#beamgroups`. Groups repeat until the bar is full; an empty
/// list is the meter's own grouping.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BeamGroups {
    /// In units of the time signature's denominator, for the note values
    /// without groups of their own.
    pub base: Vec<u32>,
    /// `16: 4`: groups for one note value, in units of that value (its
    /// denominator, 8 to 128), from long to short.
    pub by_value: Vec<(u32, Vec<u32>)>,
}

impl BeamGroups {
    /// The note values that can have groups of their own.
    pub const VALUES: [&'static str; 5] = ["8", "16", "32", "64", "128"];

    /// The groups for notes of the value `1/value`, and their unit if it is not
    /// the time signature's. Those of sixteenths also hold for shorter notes
    /// without their own; those of eighths do not, because a beat divided into
    /// shorter notes is beamed on its own (Ross, p. 92).
    pub fn of(&self, value: u32) -> (&[u32], Option<u32>) {
        let own = self.by_value.iter().rev().find(|(v, _)| *v == value || *v >= 16 && *v < value);
        match own {
            Some((v, g)) if !g.is_empty() => (g, Some(*v)),
            Some(_) => (&[], None),
            None => (&self.base, None),
        }
    }
}

#[derive(Clone, Debug, Hash)]
pub enum Command {
    Key { tonic: PitchSpec, mode: Mode },
    KeyNone,
    Time(TimeSpec),
    /// A clef by name, or `auto` to have it chosen from here on.
    Clef(String),
    Tempo(TempoSpec),
    Partial(Duration),
    /// `#bar-length(5/4)`: the bar that starts here lasts this long, whatever
    /// the meter (a fraction of a whole note).
    BarLength(u32, u32),
    Dynamic(String),
    /// Hairpins carry an optional name (`<@a`) so several can overlap.
    HairpinCresc(Option<String>),
    HairpinDim(Option<String>),
    HairpinEnd(Option<String>),
    /// `#cresc(…)`, `#dim(…)`, and `#dynamic(…)[<]`, `#dynamic(…)[>]` with options: a
    /// crescendo or diminuendo with its look. It starts and ends as a
    /// hairpin does (by name, at a dynamic or `!`).
    Cresc { cresc: bool, id: Option<String>, spec: Box<CrescSpec> },
    Articulation(Articulation),
    /// `#slide`, `#bend(1)`, `#harmonic`: a technique on the note before.
    Technique(Technique),
    /// `#palm-mute`, `#vibrato` on the one note before
    /// (see `LineStart` for a passage).
    NoteLine { role: &'static str, label: String, scope: u32 },
    /// `#trill(upper: flat)`: a trill whose upper note has this alteration (concert pitch).
    Trill(i8),
    /// Staff or system text: `^"dolce"`, `_"pizz."`, `-"text"`,
    /// `#markup(placement: above, size: 12pt)[*con fuoco*]`.
    Markup(Markup),
    /// `#mark`, `#mark[B]`, `#mark(enclosure: circle)[Coda]`.
    Rehearsal { label: Option<String>, enclosure: Option<String>, scope: u32 },
    Segno,
    Coda,
    Pedal,
    PedalUp,
    Break,
    Volta(String),
    Transpose(String),
    Ottava(i8),
    /// `#ottava(auto)`: octave lines are chosen from here on.
    OttavaAuto,
    /// `#nobeam`: keep the preceding note out of automatic beams.
    NoBeam,
    /// `#autobeam(on|off)`: switch automatic beaming for this voice.
    AutoBeam(bool),
    /// `#attacca`, `#attacca[attacca subito]`: go straight on to the next movement.
    Attacca(Option<String>),
    /// `#beamgroups(3+3+2)`, `#beamgroups(8: 6, 16: 4)`: beat grouping for
    /// automatic beams.
    BeamGroups(BeamGroups),
    /// `#tab(show: both)`: which staves a fretted part shows, and whether
    /// its tab staff has rhythms.
    Tab { show: Option<String>, rhythms: Option<String> },
    /// `#tuning(preset: drop-d)` / `#tuning(strings: "D2 A2 D3 G3 B3 E4")`.
    Tuning { preset: Option<String>, strings: Option<String>, span: Span },
    /// `#capo(fret: 2)`; 0 takes it off.
    Capo(u8),
    /// `#position(fret: 5)`: prefer frets around this one; `None` = automatic.
    Position(Option<u8>),
    /// `c4-3`, `e4+i`, `c4-#finger[♭4]`: a fingering on the note before.
    Fingering(Fingering),
    /// `#position(3)`, `#position(half)`, `#position(thumb)`: a printed
    /// position mark on the next note (with the fret, on fretted parts, to
    /// steer the fret choice too).
    PositionMark { label: String, fret: Option<u8>, scope: u32 },
    /// `rh`, `lh`, `#hand(right)`: a hand mark on the note before.
    /// `notes`: how many notes of the chord the hand takes (all if not said).
    Hand { right: bool, notes: Option<u8>, scope: u32 },
    /// `#sul(g)[ … ]` and `#barre(5)[ … ]`: a line over the music with a
    /// label at its start (`sul G`, `C V`). `role` is the element.
    LineStart { role: &'static str, label: String, scope: u32 },
    LineEnd { role: &'static str },
    /// `#line(dashed, end: arrow)@a`: start a line at the note before
    /// (`here: false`), or at the next note (`here: true`, the start of
    /// `#line(…)[ … ]`). The name lets lines overlap, as hairpins do; starting
    /// a line ends the open line with the same name.
    LineOpen { id: Option<String>, spec: LineSpec, here: bool },
    /// `#endline@a`: end the open line with this name at the note before.
    LineClose(Option<String>),
    /// `#vline(…)` after a chord: a vertical line beside it.
    VLine(VLineSpec),
    /// `#count(4, from: 2)[ … ]`: number the bars of the bracketed music,
    /// from `from`, printing every `every`th number above the staff.
    /// `None`: the `count` style's default.
    CountStart { every: Option<u32>, from: u32, parens: Option<bool>, scope: u32 },
    CountEnd,
    /// `#instrument-change(piccolo, name: "…", short: "…")`: the player changes
    /// instrument from here on. `staff:` says what happens to the staff.
    ChangeInstrument { id: String, name: Option<String>, short: Option<String>, staff: Option<StaffChange> },
    /// `#pedals("d cs bf | ef f g a")`: harp pedals from here on.
    Pedals(PedalSpec),
    /// `#extension(d)`, `#extension(auto)`: a double bass's extension from here
    /// on. The text is the note as written, or `auto`.
    Extension(Markup),
    /// `#levers("fs4")`: a lever harp's levers from here on.
    Levers(LeverSpec),
    /// `#drawbars("88 8000 000", manual: lower)`: a drawbar organ's setting
    /// from here on.
    Drawbars(DrawbarSpec),
    /// `#stop-jamb(sw: "+Oboe 8', Mixture")`: a picture of the drawknobs.
    StopJamb(StopJambSpec),
    /// `#set noteheads(…)`, `#set notes(color: …)` in music, and the start
    /// and end of `#notehead(…)[ … ]`: how notes look from here on, and how
    /// their fingerings are read (`#set fingering(kind: …)`).
    Look(Look),
    /// The rules in music that the notes from here on are under (see
    /// [`ScopeNode`]).
    RuleScope(u32),
    /// The end of a block with this many [`Command::RuleScope`]s in it: the
    /// notes are under the rules from before them again.
    RuleScopeEnd(u32),
    /// `#notehead(x, color: red)[…]`, after each note in the brackets: that
    /// note's heads.
    Notehead(HeadLook),
    /// How the object that follows, the next item or command, is adjusted
    /// (`#prall(scale: 1.1)`).
    TweakNext(Box<Tweak>),
    /// `#note(…)[…]`, `#stem(length: 5)[…]`, after each note in the brackets:
    /// adjust what is drawn of that note.
    Adjust { what: Adjusted, tweak: Box<Tweak> },
    /// `#bar-number(…)`: the number of this bar, with its adjustment.
    BarNumber,
    /// Text that belongs to the next note rather than the one before it:
    /// `#manual(gt)`, `#stops(add: "Trumpet 8'")`, `#registration(…)`.
    TextHere(Vec<Markup>),
}

/// Text on a line: plain (`"rit."`) or Typst markup (`[_poco_ rit.]`).
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct LineText {
    pub text: String,
    pub markup: bool,
}

/// The body of a line beyond its style: lengths in staff spaces, as written.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct LineBody {
    /// A dash pattern of its own: the lengths of a dash, a gap, a dash, …
    pub dash: Vec<String>,
    pub dash_length: Option<String>,
    pub dash_gap: Option<String>,
    pub dot_gap: Option<String>,
    /// A glyph of the music font repeated along it, by its SMuFL name.
    pub glyph: Option<&'static str>,
}

/// How a line looks, from the arguments of `#line(…)`. `None` and empty
/// values fall back to the `lines` style group.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct LineSpec {
    /// The body: `solid`, `dashed`, `dotted`, `wavy` or `zigzag`.
    pub style: Option<String>,
    /// Caps: `none`, `arrow`, `open-arrow`, `hook`, `hook-up`, `hook-down`, `bar`.
    pub start_cap: Option<String>,
    pub end_cap: Option<String>,
    /// Text before the line, in its middle (the line breaks round it) and
    /// after it.
    pub text: Option<LineText>,
    pub middle: Option<LineText>,
    pub end_text: Option<LineText>,
    /// Words spread evenly along it, broken at spaces.
    pub spread: Option<LineText>,
    /// A text repeated along it, and the gap between two of them in staff
    /// spaces, as written.
    pub repeat: Option<LineText>,
    pub repeat_gap: Option<String>,
    pub body: LineBody,
    pub placement: Placement,
    /// `attach: notes`: drawn from notehead to notehead, angled if the
    /// notes are; `attach: staff` (the default): level, outside the staff.
    pub notes: Option<bool>,
    /// Thickness in staff spaces, as written (`0.2`).
    pub thickness: Option<String>,
    /// A Typst colour, as written.
    pub color: Option<String>,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
}

/// How a crescendo or diminuendo written `#cresc(…)` or `#dim(…)` (or
/// `#dynamic(…)[<]`, `#dynamic(…)[>]`) looks. `None` falls back to the `cresc` style group.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct CrescSpec {
    /// `text` (*cresc. - - -*) or `hairpin`.
    pub form: Option<String>,
    /// The line after the text (`solid`, `dashed`, `dotted`, `wavy`,
    /// `zigzag`, `none`), or a hairpin's lines (`solid`, `dashed`, `dotted`).
    pub style: Option<String>,
    /// The start text; `None`: *cresc.* or *dim.*, as the `cresc` group says.
    /// An empty text: none.
    pub text: Option<LineText>,
    /// The word the command was written as (`decresc` prints *decresc.*).
    pub word: String,
    /// Where *poco a poco* goes: `none`, `start`, `middle`, `spread`, `end`.
    pub poco: Option<String>,
    pub middle: Option<LineText>,
    /// Where the middle text goes, in percent of the length (`50`).
    pub middle_at: Option<String>,
    /// Words spread evenly over the length (`"cre scen do"`).
    pub spread: Option<LineText>,
    pub end_text: Option<LineText>,
    /// Numbers in staff spaces, as written.
    pub thickness: Option<String>,
    pub dash_length: Option<String>,
    pub dash_gap: Option<String>,
    pub dot_gap: Option<String>,
    /// A hairpin in parentheses.
    pub parentheses: Option<bool>,
    /// A Typst colour, as written.
    pub color: Option<String>,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
}

/// A vertical line beside a chord: `#vline(hook-left)`.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct VLineSpec {
    pub style: Option<String>,
    /// Caps at the top and the bottom.
    pub start_cap: Option<String>,
    pub end_cap: Option<String>,
    pub body: LineBody,
    /// `left` (the default) or `right` of the chord.
    pub right: Option<bool>,
    pub thickness: Option<String>,
    pub color: Option<String>,
}

impl VLineSpec {
    /// Its style, as what it means: a row of arpeggio signs is a wavy line.
    pub fn body_style(&self) -> Option<&str> {
        self.body.glyph.filter(|g| g.contains("rpeggiato")).map(|_| "wavy").or(self.style.as_deref())
    }
}

impl LineBody {
    /// These options, and those of `base` for what they leave out.
    pub fn over(self, base: &Self) -> Self {
        LineBody {
            dash: if self.dash.is_empty() { base.dash.clone() } else { self.dash },
            dash_length: self.dash_length.or_else(|| base.dash_length.clone()),
            dash_gap: self.dash_gap.or_else(|| base.dash_gap.clone()),
            dot_gap: self.dot_gap.or_else(|| base.dot_gap.clone()),
            glyph: self.glyph.or_else(|| base.glyph),
        }
    }
}

/// The style and body of a line over those of another: a style of its own
/// replaces the other's pattern or glyph, and the other way round.
fn body_over((style, body): (Option<String>, LineBody), base: (&Option<String>, &LineBody)) -> (Option<String>, LineBody) {
    if style.is_some() {
        let of_base = LineBody { dash: vec![], glyph: None, ..base.1.clone() };
        return (style, body.over(&of_base));
    }
    if body.glyph.is_some() || !body.dash.is_empty() {
        return (None, body);
    }
    (base.0.clone(), body.over(base.1))
}

impl LineSpec {
    /// These options, and those of `base` for what they leave out.
    pub fn over(self, base: &Self) -> Self {
        let (style, body) = body_over((self.style, self.body), (&base.style, &base.body));
        LineSpec {
            style,
            start_cap: self.start_cap.or_else(|| base.start_cap.clone()),
            end_cap: self.end_cap.or_else(|| base.end_cap.clone()),
            text: self.text.or_else(|| base.text.clone()),
            middle: self.middle.or_else(|| base.middle.clone()),
            end_text: self.end_text.or_else(|| base.end_text.clone()),
            spread: self.spread.or_else(|| base.spread.clone()),
            repeat: self.repeat.or_else(|| base.repeat.clone()),
            repeat_gap: self.repeat_gap.or_else(|| base.repeat_gap.clone()),
            body,
            placement: if self.placement == Placement::Auto { base.placement } else { self.placement },
            notes: self.notes.or_else(|| base.notes),
            thickness: self.thickness.or_else(|| base.thickness.clone()),
            color: self.color.or_else(|| base.color.clone()),
            scope: self.scope,
        }
    }
}

impl VLineSpec {
    /// These options, and those of `base` for what they leave out.
    pub fn over(self, base: &Self) -> Self {
        let (style, body) = body_over((self.style, self.body), (&base.style, &base.body));
        VLineSpec {
            style,
            start_cap: self.start_cap.or_else(|| base.start_cap.clone()),
            end_cap: self.end_cap.or_else(|| base.end_cap.clone()),
            body,
            right: self.right.or_else(|| base.right),
            thickness: self.thickness.or_else(|| base.thickness.clone()),
            color: self.color.or_else(|| base.color.clone()),
        }
    }
}

impl CrescSpec {
    /// These options, and those of `base` for what they leave out.
    pub fn over(self, base: &Self) -> Self {
        CrescSpec {
            form: self.form.or_else(|| base.form.clone()),
            style: self.style.or_else(|| base.style.clone()),
            text: self.text.or_else(|| base.text.clone()),
            word: self.word,
            poco: self.poco.or_else(|| base.poco.clone()),
            middle: self.middle.or_else(|| base.middle.clone()),
            middle_at: self.middle_at.or_else(|| base.middle_at.clone()),
            spread: self.spread.or_else(|| base.spread.clone()),
            end_text: self.end_text.or_else(|| base.end_text.clone()),
            thickness: self.thickness.or_else(|| base.thickness.clone()),
            dash_length: self.dash_length.or_else(|| base.dash_length.clone()),
            dash_gap: self.dash_gap.or_else(|| base.dash_gap.clone()),
            dot_gap: self.dot_gap.or_else(|| base.dot_gap.clone()),
            parentheses: self.parentheses.or_else(|| base.parentheses),
            color: self.color.or_else(|| base.color.clone()),
            scope: self.scope,
        }
    }
}

/// A harp pedal setting or change: `#pedals("cs f")`, `#pedals(auto)`.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct PedalSpec {
    /// Pedals given: diatonic step (0 = C … 6 = B) and alteration (-1, 0, 1).
    /// All seven make a full setting; fewer make a change.
    pub pedals: Vec<(u8, i8)>,
    /// `#pedals(auto)`: a full setting worked out from the music that follows.
    pub auto: bool,
    /// `show:` `diagram`, `names` or `none`; `None`: the style's choice.
    pub show: Option<String>,
    /// `enclosure:` `none`, `box` or `circle`; `None`: `pedals.enclosure`.
    pub enclosure: Option<String>,
    /// `placement:` `between`, `above` or `below`; `None`: `pedals.placement`.
    pub placement: Option<String>,
    /// Typst markup printed instead of the pedals (`#pedals("bn")[_B♮ quickly_]`).
    pub text: Option<String>,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
    pub span: Span,
}

/// A lever harp's setting or change: `#levers("c d ef f g a bf")`, `#levers("fs4")`.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct LeverSpec {
    /// Diatonic step (0 = C … 6 = B), alteration (-1, 0, 1) and octave;
    /// without an octave, every string of that letter.
    pub levers: Vec<(u8, i8, Option<i8>)>,
    /// `#levers(auto)`: a full setting worked out from the music that follows.
    pub auto: bool,
    /// `show:` `diamonds`, `names` or `none`; `None`: the style's choice.
    pub show: Option<String>,
    /// `placement:` of the names: `between`, `above` or `below`.
    pub placement: Option<String>,
    /// The rules in music it is under (see [`ScopeNode`]).
    pub scope: u32,
}

/// A drawbar organ setting: `#drawbars("88 8000 000")`.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct DrawbarSpec {
    /// Nine digits 0–8 (two for the pedal).
    pub digits: Vec<u8>,
    /// `upper`, `lower` or `pedal`.
    pub manual: String,
    /// `show:` `diagram`, `numbers` or `both`; `None`: `drawbars.show`.
    pub show: Option<String>,
    pub scope: u32,
    /// The options every object takes.
    pub tweak: Tw,
}

/// The drawknobs of an organ, `#stop-jamb(sw: "+Oboe 8', Mixture", …)`.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct StopJambSpec {
    /// Division keys (`sw`) and their knobs, in the order they are written.
    pub divisions: Vec<(&'static str, Vec<StopKnob>)>,
    pub couplers: Vec<StopKnob>,
    /// `placement:` `auto`, `staff` or `system`; `None`: `stop-jamb.placement`.
    pub placement: Option<String>,
    pub scope: u32,
    /// The options every object takes.
    pub tweak: Tw,
}

/// One drawknob: its label, and whether it is drawn.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct StopKnob {
    pub label: String,
    pub drawn: bool,
}

/// Where the marks of a `#dynamics[ … ]` line go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DynPlace {
    /// Where the staff's own dynamics go.
    #[default]
    Auto,
    Above,
    Below,
    /// Centred between this staff and the next one of the part: a line
    /// written in the part, beside its `#staff[ … ]` blocks.
    Between,
}

/// What the symbols of a line of spacers are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SymbolKind {
    /// Chord symbols, `#chords[ C7 1 ]`.
    #[default]
    Chords,
    /// Roman numerals, `#numerals[ V7 1 ]`.
    Numerals,
    /// Figured bass, `#figured-bass[ <6 4>1 ]`.
    Figures,
}

impl SymbolKind {
    pub const ALL: [SymbolKind; 3] = [SymbolKind::Chords, SymbolKind::Numerals, SymbolKind::Figures];

    /// The command of the line, which is also its element and style group.
    pub fn line(self) -> &'static str {
        match self {
            SymbolKind::Chords => "chords",
            SymbolKind::Numerals => "numerals",
            SymbolKind::Figures => "figured-bass",
        }
    }
    pub fn from_line(name: &str) -> Option<SymbolKind> {
        SymbolKind::ALL.into_iter().find(|k| k.line() == name)
    }
    /// The command of one symbol.
    pub fn single(self) -> &'static str {
        match self {
            SymbolKind::Chords => "chord-symbol",
            SymbolKind::Numerals => "numeral",
            SymbolKind::Figures => "figures",
        }
    }
    pub fn from_single(name: &str) -> Option<SymbolKind> {
        SymbolKind::ALL.into_iter().find(|k| k.single() == name)
    }
    /// What the symbols are called.
    pub fn symbols(self) -> &'static str {
        match self {
            SymbolKind::Chords => "chord symbols",
            SymbolKind::Numerals => "Roman numerals",
            SymbolKind::Figures => "figures",
        }
    }
    /// What the line is called, with its article.
    pub fn a_line(self) -> &'static str {
        match self {
            SymbolKind::Chords => "a chords line",
            SymbolKind::Numerals => "a numerals line",
            SymbolKind::Figures => "a figured bass line",
        }
    }
    /// A line of this kind, for error messages.
    pub fn example(self) -> &'static str {
        match self {
            SymbolKind::Chords => "#chords[ F7 s2 Bb7 s2 ]",
            SymbolKind::Numerals => "#numerals[ I s2 V7 s2 ]",
            SymbolKind::Figures => "#figured-bass[ <6>2 <6 4>2 ]",
        }
    }
    /// One symbol, for error messages.
    pub fn single_example(self) -> &'static str {
        match self {
            SymbolKind::Chords => "#chord-symbol(color: red)[C7]",
            SymbolKind::Numerals => "#numeral[V7]",
            SymbolKind::Figures => "#figures[6 4]",
        }
    }
    /// The text role of the symbols.
    pub fn role(self) -> &'static str {
        match self {
            SymbolKind::Chords => "chord",
            SymbolKind::Numerals => "numeral",
            SymbolKind::Figures => "figured-bass",
        }
    }
    /// Whether texts of this role are markup that Rastrum writes itself.
    pub fn is_role(role: &str) -> bool {
        SymbolKind::ALL.iter().any(|k| k.role() == role)
    }
}

#[derive(Clone, Debug, Hash)]
pub enum Item {
    Note {
        pitch: PitchSpec,
        dur: Option<Duration>,
        arts: Vec<Articulation>,
        span: Span,
    },
    Chord {
        pitches: Vec<PitchSpec>,
        dur: Option<Duration>,
        arts: Vec<Articulation>,
        span: Span,
    },
    /// A bare duration, `a4 8`: the last note, chord, rest, spacer or rhythm
    /// slash of the voice again, with this duration.
    Repeat {
        dur: Option<Duration>,
        arts: Vec<Articulation>,
        span: Span,
    },
    Rest {
        dur: Option<Duration>,
        arts: Vec<Articulation>,
        span: Span,
    },
    /// Spacer: takes time but draws nothing. `s1*8` repeats it `count` times.
    Skip { dur: Option<Duration>, count: u32, span: Span },
    /// Full-measure rest(s): `R` or `R*4`.
    MeasureRest { count: u32, span: Span },
    /// Full-measure spacer(s): `S` or `S*4` (in a line of spacers also `*4`).
    MeasureSkip { count: u32, span: Span },
    /// `#bar-repeat(bars, times: n)`: repeat the last `bars` bars, `times`
    /// times over. Takes `bars × times` whole bars, each drawn as part of a
    /// repeat sign instead of its music.
    BarRepeat { bars: u32, times: u32, span: Span },
    /// `/` or `/4`: a rhythm slash. Without a duration it lasts to the next
    /// beat of the meter.
    Slash { dur: Option<Duration>, arts: Vec<Articulation>, span: Span },
    /// `#slashes(n)`: rhythm slashes, one a beat, to the end of the `n`th bar
    /// from here (the current bar is the first).
    Slashes { bars: u32, span: Span },
    Bar { kind: BarType, span: Span },
    /// `(`; `postfix` when written directly after a note (`c4(`), which then starts the slur.
    /// Optional `id` (`(@a` … `)@a`) lets slurs overlap instead of nesting.
    SlurStart { postfix: bool, id: Option<String>, span: Span },
    SlurEnd { id: Option<String>, span: Span },
    BeamStart { postfix: bool },
    BeamEnd,
    Tie { span: Span },
    /// A symbol of the line it is in (`#chords`, `#numerals`,
    /// `#figured-bass`), on the spacer after it.
    ChordSymbol(String, Span),
    /// `#numeral[V7]`, `#figures[6 4]`: on the note before it, or in a line of
    /// its kind, one of the line's symbols.
    Symbol { kind: SymbolKind, text: String, span: Span },
    /// `#tuplet(3)[ … ]`: music in regridded time, `num` notes where there are
    /// normally `den`. `unit` is the note value counted, if written.
    Tuplet { num: u32, den: u32, unit: Option<Duration>, items: Vec<Item>, span: Span },
    Grace { items: Vec<Item>, slash: bool },
    /// `#only(in: parts)[…]`: commands kept only in the full score (`parts` false)
    /// or only in part scores (`parts` true).
    Only { parts: bool, items: Vec<Item>, span: Span },
    /// `#cue(@oboe)[R*2]`: the host's own music for the span, with the
    /// cued part's notes shown small above it.
    Cue { cue: CueSpec, items: Vec<Item>, span: Span },
    Cmd { cmd: Command, span: Span },
    /// A mark standing on its own in a line of spacers (`#global[ s1 "attacca" ]`,
    /// `#dynamics[ 2 < 2 f ]`): it goes where it is written, on what comes
    /// next, not on the spacer before it.
    Unattached { cmd: Command, span: Span },
    /// `#dynamics(place: above)[ s2 s2-< | s1-f ]`: spacers that carry marks,
    /// running beside the music from where the line is written.
    DynamicsLine { place: DynPlace, items: Vec<Item>, span: Span },
    /// `#chords(place: below)[ "F7" s2 "Bb7" s2 ]`: a line of spacers that
    /// carries chord symbols beside the music of its staff, from where it is
    /// written. `place` is `Some(true)` above the staff, `Some(false)` below,
    /// `None` the default (`chords.place`). `#numerals[ … ]` and
    /// `#figured-bass[ … ]` are the same with their own `kind`.
    ChordsLine { kind: SymbolKind, place: Option<bool>, items: Vec<Item>, span: Span },
    /// `#voices[ … ][ … ]`: voices sharing the staff from where it is
    /// written. The first goes on in the enclosing voice.
    Voices { voices: Vec<Vec<Item>>, span: Span },
    /// `#divisi(mode: auto, solo: 1)[ … ][ … ]`: the players of a section
    /// split into two or more lines, one block each, from where it is
    /// written. The first goes on in the enclosing voice, as with `#voices`.
    Divisi { spec: DivisiSpec, divisions: Vec<Vec<Item>>, span: Span },
    /// `#ossia(place: above, label: "ossia", clef: treble)[ … ]`: an
    /// alternative to the music from where it is written, on a small staff
    /// beside the part's for as long as it lasts.
    Ossia { spec: OssiaSpec, items: Vec<Item>, span: Span },
    /// `#cadenza[ … ]`: music out of the meter. The meter stops where it
    /// starts and goes on where it ends, and the other parts wait.
    Cadenza { spec: CadenzaSpec, items: Vec<Item>, span: Span },
}

impl Item {
    /// The music inside this item, one list per bracketed block.
    pub fn blocks(&self) -> Vec<&[Item]> {
        match self {
            Item::Tuplet { items, .. }
            | Item::Grace { items, .. }
            | Item::Only { items, .. }
            | Item::Cue { items, .. }
            | Item::DynamicsLine { items, .. }
            | Item::ChordsLine { items, .. }
            | Item::Ossia { items, .. }
            | Item::Cadenza { items, .. } => vec![items],
            Item::Voices { voices: v, .. } | Item::Divisi { divisions: v, .. } => v.iter().map(|b| b.as_slice()).collect(),
            _ => vec![],
        }
    }
}

/// The options of a `#cadenza`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CadenzaSpec {
    /// `pause:`: a pause on the bar rest of the parts that wait.
    pub pause: bool,
    /// `label:`: the text over that rest in part scores (empty: none).
    pub label: String,
}

/// The options of an `#ossia`.
#[derive(Clone, Debug, Default, Hash)]
pub struct OssiaSpec {
    /// `place:` above (`Some(true)`) or below the staff; `None`: `ossia.place`.
    pub above: Option<bool>,
    /// `label:`, in place of `ossia.label`.
    pub label: Option<String>,
    /// `clef:`, else the staff's clef where the ossia starts.
    pub clef: Option<String>,
}

/// What an instrument change does to the staff (`staff:`,
/// `instruments.staff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StaffChange {
    /// A staff for each instrument for a percussionist whose instruments
    /// need different kinds of staff; otherwise the one staff changes.
    Auto,
    /// The staff itself changes: its lines, clef, strings and number of staves.
    Change,
    /// The new instrument has a staff of its own.
    New,
}

impl StaffChange {
    pub fn parse(s: &str) -> Option<StaffChange> {
        Some(match s {
            "auto" => StaffChange::Auto,
            "change" => StaffChange::Change,
            "new" => StaffChange::New,
            _ => return None,
        })
    }
}

/// How a divisi passage is notated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DivisiMode {
    /// Rastrum chooses from the music (`divisi.mode`).
    Auto,
    /// Chords on shared stems, on the section's staff.
    Chords,
    /// One voice per division on the section's staff.
    Voices,
    /// One staff per division, from the start of the system.
    Staves,
}

impl DivisiMode {
    pub fn parse(s: &str) -> Option<DivisiMode> {
        Some(match s {
            "auto" => DivisiMode::Auto,
            "chords" => DivisiMode::Chords,
            "voices" => DivisiMode::Voices,
            "staves" => DivisiMode::Staves,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            DivisiMode::Auto => "auto",
            DivisiMode::Chords => "chords",
            DivisiMode::Voices => "voices",
            DivisiMode::Staves => "staves",
        }
    }
}

/// The options of a `#divisi`.
#[derive(Clone, Debug, Default, Hash)]
pub struct DivisiSpec {
    /// `mode:`, if given (else `divisi.mode`).
    pub mode: Option<DivisiMode>,
    /// The divisions played by a solo player, counted from 1 (`solo: 1`,
    /// `solo: (1, 2)`); the others are played by the rest of the section.
    pub solo: Vec<usize>,
    /// `label:`: the text at the split, in place of `divisi.label`.
    pub label: Option<String>,
}

/// What a `#cue` shows: which part, and per-cue overrides of the `cues` style.
#[derive(Clone, Debug, Hash)]
pub struct CueSpec {
    /// The cued part's label.
    pub part: String,
    pub part_span: Span,
    /// 1-based staff and voice of the cued part (default: the first).
    pub staff: Option<u32>,
    pub voice: Option<u32>,
    /// Overrides of `cues.*` settings for this cue (`slurs: false`, `transpose: concert`).
    pub overrides: Vec<(String, serde_json::Value)>,
}
