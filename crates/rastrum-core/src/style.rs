//! Engraving style: every layout, notation and engraving setting in one tree.
//!
//! Settings come from (lowest to highest priority) the built-in defaults, the
//! score's set rules, and the host's overrides (Typst `style:`
//! argument, `rastrum --set key=value`). Keys are dotted and kebab-case:
//! `beams.thickness`, `bar-numbers.show`, `page.size`.
//!
//! Every group is declared with `style_group!`, which also records each
//! setting's type, default and description. The documentation's style
//! reference is generated from that table, so it never goes out of date.
//!
//! Lengths are in staff spaces unless the description says otherwise.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ast::SymbolKind;

/// Documentation for one setting.
#[derive(Clone, Debug, Serialize)]
pub struct SettingDoc {
    pub key: String,
    /// `layout`, `notation` or `engraving` (see [`category`]).
    pub category: Category,
    pub ty: &'static str,
    pub default: Value,
    pub doc: &'static str,
}

/// Documentation for one group of settings.
#[derive(Clone, Debug, Serialize)]
pub struct GroupDoc {
    pub key: &'static str,
    pub title: &'static str,
    pub doc: &'static str,
    pub settings: Vec<SettingDoc>,
}

fn kebab(s: &str) -> String {
    s.replace('_', "-")
}

macro_rules! style_group {
    ($name:ident, $key:literal, $title:literal, $doc:literal { $( $field:ident : $ty:ty = $default:expr ; $fdoc:literal )* }) => {
        #[doc = $doc]
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
        pub struct $name { $( #[doc = $fdoc] pub $field: $ty, )* }
        impl Default for $name {
            fn default() -> Self { $name { $( $field: $default, )* } }
        }
        impl $name {
            pub fn group_doc() -> GroupDoc {
                let d = Self::default();
                GroupDoc {
                    key: $key,
                    title: $title,
                    doc: $doc,
                    settings: vec![ $( SettingDoc {
                        key: format!("{}.{}", $key, kebab(stringify!($field))),
                        category: category(&format!("{}.{}", $key, kebab(stringify!($field)))),
                        ty: stringify!($ty),
                        default: serde_json::to_value(&d.$field).unwrap_or(Value::Null),
                        doc: $fdoc,
                    }, )* ],
                }
            }
        }
    };
}

fn s(v: &str) -> String {
    v.to_string()
}

style_group!(LayoutStyle, "layout", "Layout", "What kind of output the file is, and how its systems are laid out: `#set layout(template: \"lead-sheet\", bars-per-system: 4)`. The command line's `--template` and `--part`, and Typst's `template:` and `part:`, win over `layout.template`." {
    template: String = s("score"); "The template the file is engraved with: `score` (a full score), `parts` (a part score of every part in the file: written pitch, uncondensed, multi-bar rests, `#set part(…)` settings and cues) `lead-sheet` (concert pitch, four bars a system, no instrument names, unless the file says otherwise) or `blank` (the parts' staves, with their clefs, keys and meters and no music, filling the page: manuscript paper). Set at the top of the main file only."
    melody: String = s("all"); "With the `lead-sheet` template: the part that carries the melody, which the lead sheet shows alone, by its label: `@voice`, or `(@voice, @flute)` for several. `all` (the default) shows every part. Chord symbols come from the system-wide `#chords[ … ]` line or the melody's own; where there are neither, from the first other part that has some. Set at the top of the main file, or in `#set lead-sheet(…)`. A project's layout that names its `parts` wins."
    blank_pages: u32 = 1; "With the `blank` template: how many pages of empty staves, when `blank-systems` is `auto`."
    blank_systems: String = s("auto"); "With the `blank` template: how many systems of empty staves, or `auto` to fill `blank-pages` pages (on a page of `auto` height, 8 systems)."
    bars_per_system: String = s("auto"); "Bars in each system: `auto` (as many as fit, balanced over the systems), a number, such as `4`, or a list, `(4, 4, 3, 5)`, for the systems of each movement one by one. The last of a list goes on for the systems after it; end it with `auto` to leave those to Rastrum: `(3, 3, auto)`. A forced `#break` still ends a system early, and a bar too wide for its system is divided between systems (`layout.split-long-bars`)."
    systems_per_page: String = s("auto"); "The most systems on a page: `auto` (as many as fit) or a number, such as `8`. Pages that more music follows get that many; a page where they do not fit, such as a first page with a title, gets fewer. Staves close up a little (`staves.least-gap`) where that makes room. Needs a paper size."
    page_turns: String = s("auto"); "Where pages end that the player has to turn, the right-hand ones: `auto` (in part scores: after a system that leaves time to turn, where there is one and it takes no more pages), `rests` (in any output: leave room on a page, or take another page, for the sake of a better turn, and prefer systems that end at a long rest) or `none` (fill every page). Four seconds of rest, by the tempo, are time enough; less is better than nothing. Needs a paper size."
    split_long_bars: bool = true; "Divide a bar too wide for a system between two or more systems, at beats, as Gould advises for a bar that does not fit on one line, rather than squeezing it. The first part ends without a barline and the bar number of the next is in parentheses. Off: such a bar goes on a system of its own, overfull."
    first_indent: String = s("auto"); "How far the first system of the piece, and of each movement, starts to the right of the systems after it: a number of staff spaces (`6`), a length (`12mm`), `0` for no indent, or `auto`. Full names that are longer than the short ones indent it already; this is the least it is indented. `auto`: 6 staff spaces, as in Dorico, on paper (a page with a width) where the later systems have no instrument names, as in part scores and solos, since Gould indents every movement; no more than the names need elsewhere, and in lead sheets, empty staves and music placed in a Typst document with `score`. Never more than half the line."
    indent: String = s("0"); "How far the systems after the first start from the left margin, where their names do not take more: a number of staff spaces (`4`) or a length (`10mm`). The first system is indented from there (`layout.first-indent`)."
});

style_group!(PageStyle, "page", "Page", "Paper, margins and the size of the music on the page. Used by the CLI and by `score-document`; the engraver itself only needs the resulting line width." {
    size: String = s("auto"); "Paper size: `auto` (the default: the page is sized to fit the music, one long system), a named size (`a4`, `a5`, `a3`, `us-letter`/`letter`, `us-legal`/`legal`, `us-tabloid`/`tabloid`, `iso-b4`/`b4`, `jis-b5`, `concert` (9×12 in), `part` (9.5×12.5 in), … — see the paper size reference), or a custom size such as `210mm x 297mm`, `9in x 12in` or `180mm x auto`."
    orientation: String = s("portrait"); "`portrait` or `landscape`. Turns a named or custom paper size; a page sized to fit the music has nothing to turn."
    width: String = s(""); "Sets the page width, or overrides the paper's: a length (`180mm`, `7in`, `500pt`) or `auto` for one long system (it then breaks only at `#break`, `layout.bars-per-system` and `page.auto-width`)."
    height: String = s(""); "Sets the page height, or overrides the paper's: a length, or `auto` for one page as tall as the music: with a width set, one long page to scroll."
    margin_top: String = s("auto"); "Top margin: a length, or `auto`: 15mm on paper; 4mm when the page size is `auto`, or 10mm if a later page has a running header or a page number at the top."
    margin_bottom: String = s("auto"); "Bottom margin: a length, or `auto`: 18mm on paper; 4mm when the page size is `auto`, or 10mm if a copyright line or page numbers go there."
    margin_left: String = s("auto"); "Left margin: a length, or `auto`: 15mm on paper, 4mm when the page size is `auto`."
    margin_right: String = s("auto"); "Right margin: a length, or `auto`: 15mm on paper, 4mm when the page size is `auto`."
    staff_space: String = s("auto"); "Distance between two staff lines (the rastral size). `auto` picks a size from the number of staves: 1.75mm for up to 4 staves, 1.5mm for up to 8, 1.25mm for up to 14, else 1.1mm. A 5-line staff is 4 spaces tall."
    system_gap: f64 = 4.0; "Extra vertical space between systems: the least there is where a page is justified (`page.justify`)."
    justify: String = s("auto"); "Move the systems of a page apart until the last one reaches the bottom margin, so that the white space between them looks even: `auto` (pages at least `page.justify-fill` full, and no farther than `page.max-system-gap`), `all` (every page with two systems or more, however far) or `none`. A page less full keeps the spacing of the page before it."
    justify_fill: f64 = 0.6; "With `page.justify: auto`: how full a page that the music ends on must be, from `0` to `1`, to be filled. Pages before the last are filled however full they are, but where one is less full than this, its staves first come closer (`staves.least-gap`) if that takes in the next system."
    max_system_gap: f64 = 16.0; "With `page.justify: auto`: the most white space between two systems, on average over their width, in staff spaces. What is left stays at the bottom of the page, so that two large systems do not drift to its ends."
    max_staff_spread: f64 = 12.0; "With `page.justify: auto`: how much farther apart the staves of a system may move to fill the page, in staff spaces between two parts (half as much inside a part, half as much again between instrument families). `0` moves only whole systems."
    page_numbers: bool = true; "Print page numbers (not on the first page of music)."
    number_position: String = s("auto"); "Where page numbers go: `top` (the top outer corner: the right of a right-hand page, the left of a left-hand page), `bottom` (the foot of the page, centred) or `auto` (`top` in part scores, `bottom` otherwise)."
    running_header: String = s("auto"); "On the pages after the first: the part's name and the title, centred and small, at the top. `on`, `off` or `auto` (on in part scores)."
    part_name_border: bool = true; "In a part score: draw a frame around the part's name at the top left of the first page."
    first_side: String = s("auto"); "Whether the music starts on a right-hand page (`right`, as a book does) or a left-hand page (`left`, so its first two pages face each other on the stand). `auto`: left when the music has an even number of pages, which saves a page turn, else right."
    binding: String = s("none"); "How the pages are printed and bound: `none` (sheets, laid out side by side), `duplex` (both sides of each sheet, bound at the left: the first page is a right-hand page, so music that starts on the left gets a title page before it) or `booklet` (as `duplex`, padded to a multiple of four pages and imposed two to a sheet, to fold and staple: `rastrum compile` writes the sheets)."
    title_page: String = s("auto"); "A title page before the music: `on`, `off` or `auto` (when the binding needs a right-hand page before music that starts on the left)."
    gutter: String = s("0mm"); "With `duplex` or `booklet` binding: extra margin on the bound edge (the left of right-hand pages, the right of left-hand pages)."
    title_block: bool = true; "Typeset the title, subtitle, composer and other header fields above the first system."
    auto_width: String = s("none"); "The widest systems may be on a page as wide as the music (`page.width`, or `page.size`, is `auto`): a length, at which longer music breaks into systems that fill it, or `none` (the default) for one long system. Paper has a width of its own."
});

style_group!(TextStyle, "text", "Text", "Fonts and sizes for every kind of text. Sizes are in staff spaces (1 staff space at the default 1.75mm rastral size ≈ 5pt)." {
    font: String = s("Noto Serif"); "Font family for all score text (titles, lyrics, expressions, names, tempo marks). Any font Typst can find works: the bundled Noto fonts, fonts in the font paths (`--font-path`, `[fonts] paths` in rastrum.toml) and the system's fonts. Falls back to Noto Serif when missing. In a Typst document that uses the Rastrum package, the default is the document's own font."
    display_font: String = s(""); "Font for the title, subtitle and movement headings. Empty (the default): `text.font`."
    lyric_font: String = s(""); "Font for lyrics; empty = `text.font`."
    chord_font: String = s(""); "Font for chord symbols; empty = `text.font`."
    numeral_font: String = s(""); "Font for Roman numerals; empty = `text.font`."
    tab_font: String = s("Noto Sans"); "Font for tablature fret numbers. Falls back to `text.font` when missing, which is also the default in a Typst document that uses the Rastrum package."
    title_size: f64 = 22.0; "Title size in points."
    subtitle_size: f64 = 14.0; "Subtitle size in points."
    header_size: f64 = 11.0; "Composer, lyricist, arranger and opus size in points."
    lyric_size: f64 = 2.1; "Lyrics."
    chord_size: f64 = 2.4; "Chord symbols."
    numeral_size: f64 = 2.5; "Roman numerals."
    expression_size: f64 = 2.0; "Staff text (`^\"dolce\"`, `#markup[…]`) and, with `clefs.octave-label-font: \"text\"`, octave line labels."
    tempo_size: f64 = 2.3; "Tempo marks and system text (`^\"Fine\"` in `#global[ … ]`)."
    name_size: f64 = 2.1; "Instrument names at the start of systems."
    rehearsal_size: f64 = 2.8; "Rehearsal marks (about 14pt at the default rastral size, as in Dorico and MuseScore)."
    volta_size: f64 = 1.8; "Volta (ending) labels."
    label_size: f64 = 1.9; "Player labels in condensed staves (`1.`, `2.`, `a2`)."
});

style_group!(MusicStyle, "music", "Music font", "The SMuFL font music symbols are drawn in. Rastrum ships Bravura; any other SMuFL font (Leland, Petaluma, Finale Maestro, …) works when the host can find it: see the fonts chapter of the documentation." {
    font: String = s("Bravura"); "The music font: a family name (`Leland`), found in the font paths (`--font-path`, `[fonts] paths` in rastrum.toml) and the system's fonts, or the path of a font file (`fonts/Leland.otf`), relative to the score. In Typst, pass the font with the `music-font:` argument instead. Glyphs the font lacks are drawn from Bravura."
    variations: Vec<String> = vec![]; "Axis values for a variable music font, as `tag: value` pairs: `(\"wght: 500\", \"opsz: 20\")`, or `--set music.variations=\"wght: 500, opsz: 20\"`. Empty: the font's default instance. Glyph boxes and advances are then measured from the instanced outlines."
    metadata: String = s(""); "The font's SMuFL metadata file (`leland_metadata.json`), relative to the score. Empty: look beside the font file and in the standard SMuFL folders. Without metadata, glyph boxes are measured from the outlines and the font's anchors (where stems attach) are unknown."
    use_font_defaults: bool = true; "Draw lines at the thicknesses the music font recommends in its metadata (`engravingDefaults`): staff lines, stems, beams, barlines, slurs, hairpins and so on. A setting given in the score wins over the font's. `false`: Rastrum's own thicknesses, which are made for Bravura, with any font."
});

style_group!(StaffStyle, "staves", "Staves", "Staff lines, vertical spacing and which staves are shown." {
    line_thickness: f64 = 0.11; "Thickness of staff lines."
    gap: f64 = 6.5; "Minimum distance between the outer lines of staves of different parts."
    gap_within_part: f64 = 5.0; "Minimum distance between staves of the same instrument (piano, harp, organ)."
    least_gap: f64 = 4.0; "How close staves may come where that fits one more system on a page that would stay largely empty (`page.justify`), between their outer lines: the height of a staff. Never closer than `staves.clearance` allows."
    clearance: f64 = 1.0; "Minimum clearance between the notation of neighbouring staves."
    ledger_line_thickness: f64 = 0.16; "Ledger line thickness."
    ledger_line_extension: f64 = 0.4; "How far ledger lines extend beyond the notehead on each side."
    hide_empty: bool = false; "Hide staves that only contain rests in a system (also turned on by `condense.enabled`)."
    hide_empty_first_system: bool = false; "Also hide empty staves on the first system (normally all instruments are shown there)."
    color: String = s("auto"); "Colour of staff lines and ledger lines; `auto` is black."
});

style_group!(SystemDividerStyle, "system-dividers", "System dividers", "The pair of thick diagonal strokes between two systems on a page, which shows at a glance where one system ends (Gould, *Behind Bars*, \"System dividers\"). They sit midway between the systems and reach halfway into the margin." {
    show: String = s("auto"); "`auto` (in full scores of at least `system-dividers.min-parts` parts, unless every part is a voice), `all` (between any two systems on a page, in part scores too) or `none`."
    min_parts: u32 = 10; "With `show: auto`: how many parts a score needs to get dividers. Chamber scores, which keep all their staves in every system, do not need them."
    side: String = s("left"); "Where they go: `left`, `right` or `both` (which helps when systems are very close together)."
    length: String = s("normal"); "Length of the strokes: `normal`, `long` or `extra-long`."
});

style_group!(NoteStyle, "notes", "Notes", "Noteheads, stems, dots, accidentals and voices. A set rule may also name it as the command is, `#set note(stem: up)`." {
    notehead_scale: f64 = 1.08; "Size of noteheads relative to the font's design size (1.0 = exactly one staff space tall). Slash noteheads keep the font's size, so their ends sit on the staff lines."
    stem_thickness: f64 = 0.12; "Stem thickness."
    stem_length: f64 = 3.5; "Normal stem length, measured from the notehead centre."
    dot_scale: f64 = 1.2; "Size of augmentation dots."
    dot_gap: f64 = 0.35; "Space between a notehead and its first dot."
    accidental_scale: f64 = 1.0; "Size of accidentals."
    accidental_gap: f64 = 0.22; "Space between an accidental and its notehead."
    grace_scale: f64 = 0.62; "Size of grace notes relative to normal notes."
    voice_offset: bool = true; "Offset noteheads of different voices horizontally when they would collide (seconds, crossing voices, unisons of different note values)."
    rest_avoidance: bool = true; "Move rests of one voice vertically out of the way of another voice's notes."
    color: String = s("auto"); "Colour of notes and rests: noteheads, stems, flags, dots and accidentals, unless `noteheads.color` or `accidentals.color` says otherwise. A Typst colour: `red`, `rgb(\"#c00\")`, `luma(40%)`; `auto` is black. Also set in music, from there on: `#set notes(color: blue)`."
    stem: String = s("auto"); "Stem direction: `up`, `down` or `auto` (away from the middle line: down from it, up below it). In a bar that two voices of `#voices` share, the upper one's stems go up and the lower one's down. Also set in music, from there on to the end of the block it is in: `#set note(stem: up)`; written inside a voice, it wins over the voice's own direction. Tab staves have a setting of their own, `tab.stem-direction`."
});
style_group!(NoteheadStyle, "noteheads", "Noteheads", "The shape and colour of noteheads, shape notes and note names in noteheads. Each setting can also be set in music, from there on to the end of the block it is in (`#set noteheads(shape: diamond)`), and `#notehead(…)` changes one note or a passage. Percussion staves keep their instruments' noteheads." {
    shape: String = s("normal"); "The shape of every notehead: `normal`, `x` (also `cross`), `circle-x`, `diamond` (also `harmonic`), `triangle`, `triangle-down`, `slash`, `square`, `plus` or `circled`. Wins over `shape-notes` and `names`."
    shape_notes: String = s("none"); "Shape notes, chosen by the note's degree in the key, with do the tonic of the key signature's major key (so a minor key's tonic is la): `none`, `four` (four shapes: fa sol la fa sol la mi, as in the Sacred Harp; also `4`), `aikin` (seven shapes, as in the Christian Harmony; also `7`), `funk` or `walker` (other seven-shape systems)."
    names: String = s("none"); "The note's name inside its notehead: `none`, `letters` (C, D, E, with ♯ and ♭), `german` (H for B, B for B♭), `solfege` (movable do: do is the tonic of the key signature's major key) or `fixed-do` (do is C, with si). Wins over `shape-notes`."
    color: String = s("auto"); "Colour of noteheads; `auto` follows the note (`notes.color`)."
});


style_group!(AccidentalStyle, "accidentals", "Accidentals", "Which accidentals are printed: how long an accidental lasts, how double accidentals are cancelled, trill intervals and altered unisons. Cautionary accidentals have their own groups: `cautionary` (common practice), `modernist` and `second-viennese`." {
    duration: String = s("common-practice"); "How long an accidental lasts. `common-practice`: until the end of the bar, at that staff position only (one octave), for every voice on the staff (or every staff of the instrument, with `scope: instrument`); key-signature notes need no accidental. `second-viennese`: one note only, and every note shows an accidental, naturals and key-signature notes included (see `second-viennese`). `modernist`: one note only; every note that differs from the key signature shows an accidental, and naturals that only cancel an earlier accidental are left out (see `modernist`)."
    scope: String = s("staff"); "Which notes share accidentals. `staff`: each staff keeps its own, as engravers usually do: an F♯ in a piano's right hand does not affect an F in the left hand. `instrument`: the staves of one instrument share them, so the F in the left hand gets ♮, and the reminders of the `cautionary` group look across the staves too. A note on another staff that repeats an accidental still shows it again."
    double_cancellation: String = s("modern"); "A single sharp or flat after a double one at the same position: `modern` prints just the new accidental (♯ after 𝄪); `archaic` puts a natural in front of it (♮♯ after 𝄪)."
    trill_key_interval: bool = false; "Print the accidental of a trill's upper note above the trill sign even when the key signature already alters that note (the upper note of a trill on F♯ in E major is G♯)."
    altered_unisons: String = s("split-stem"); "A chord with the same note at two alterations (A♮ and A♯): `split-stem` puts the second note beside the first, with its accidental between them, on a short branch of the stem; `single-stem` puts both noteheads on one stem, side by side, with both accidentals in front."
    altered_unison_chords: String = s("one-side"); "A chord with more than one altered unison: `one-side` puts every second note on the same side of the stem; `alternate` places them on alternate sides."
    color: String = s("auto"); "Colour of accidentals; `auto` follows the note (`notes.color`)."
});

style_group!(CautionaryStyle, "cautionary", "Cautionary accidentals", "Cautionary (courtesy) accidentals under the `common-practice` duration rule. Each `none | show | parentheses` setting decides whether the reminder is left out, printed like any accidental, or printed in parentheses. A note that needs a real accidental always gets it; these settings only add reminders on notes that need none. `?` after a note always asks for a cautionary in parentheses, and `!` for a plain accidental." {
    other_octave: String = s("show"); "A note in another octave than an accidental earlier in the bar (F♯4 then F5 gets ♮): `none`, `show` or `parentheses`."
    next_bar: String = s("show"); "A note in the bar after an accidental, at the same octave (F♯4, then F4 in the next bar gets ♮)."
    next_bar_other_octave: String = s("show"); "A note in the bar after an accidental, in another octave."
    next_bar_first: String = s("none"); "Only the first note of that letter name in the next bar, in any octave, gets the reminder. `none` turns this off (the two `next-bar` settings apply); `show` or `parentheses` takes precedence over them and leaves out later reminders on that letter in the bar."
    restate: bool = false; "Repeat a cautionary on later notes at the same position in the bar. Normally a note gets a reminder only the first time."
    after_grace: String = s("none"); "A note after a grace note that introduced an accidental, at the grace note's pitch."
    after_trill: String = s("show"); "A note after a trill whose interval introduced an accidental, at the trill's upper note."
    after_cue: String = s("show"); "A note of the part's own after a cue that introduced an accidental."
    written: String = s("show"); "A note written in the markup with the accidental the key signature already gives it (`fs` in D major, `bn` in C major), where no accidental is needed: writing it asks for a reminder. Applies under every duration rule."
    tied: String = s("none"); "An altered note tied over a barline, on its first note in the new bar. The tie carries the accidental, so none is repeated by default. In parentheses it is for the tied note alone: a later note at that pitch in the bar shows its own. Applies under every duration rule."
    key_change: String = s("none"); "Notes in the bar after a change of key signature whose letter changed alteration (B♭ in E♭ major, then B in D major gets ♮)."
    mid_bar_key_change: String = s("none"); "Notes after a key change in the middle of a bar, to the end of the bar: on letters whose alteration the change altered, and on letters given another alteration by an accidental before the change (a key signature in the bar replaces the accidentals before it). Changes at a barline follow `cautionary.key-change`."
    restate_after_cancellation: bool = false; "When a key change prints cancellation naturals (to C major or an open key), also give the following notes of those letters a cautionary: in the style of `cautionary.key-change`, or in parentheses when that is `none`."
    after_enharmonic: bool = true; "Keep a reminder on a note even when an enharmonic equivalent of the earlier accidental has been played since (B♭, then A♯, then B still gets ♮). `false` drops it."
    augmented_diminished: String = s("none"); "A note without an accidental that forms an augmented or diminished interval with a note that has one: sounding with it on the staff, or just before it in any voice on the staff (melodic tritones excepted)."
    augmented_diminished_across_bars: bool = false; "Let `cautionary.augmented-diminished` look back over the barline: the first note of a bar in its voice is also compared with the last note of the bar before (A♯, then D in the next bar gets ♮). `false` compares notes of the same bar only. A reminder the note already gets from `cautionary.next-bar` stays as it is."
    suppress_other_voices: bool = true; "Leave out reminders on a note that repeats the pitch and octave of an accidental in another voice of the staff. A note on another staff of the instrument always shows it again (`accidentals.scope: instrument`). `false` gives such notes a cautionary, which helps in complex music for one player across voices."
});

style_group!(ModernistStyle, "modernist", "Modernist accidentals", "Options for the `modernist` duration rule (`accidentals.duration: modernist`)." {
    persist: String = s("note"); "`note`: an accidental applies to one note only; `bar`: it lasts to the end of the bar, at that position, like common practice."
    immediate_repeats: String = s("always"); "A note repeated straight away in the same voice: `always` restates its accidental; `after-change` restates it only after a different pitch. Only with `persist: note`."
    beamed_repeats: String = s("always"); "Repeated notes within a beamed group: `always` restates the accidental; `once` prints it on the first note of the group only. Only with `persist: note`."
    cancel_conflicting: bool = false; "Print a natural on a note right after a note of the same letter with a different accidental (C♯ then C gets ♮). Only with `persist: note`."
    same_octave: String = s("none"); "Cautionary on a note at the same position as an earlier accidental in the bar: `none`, `show` or `parentheses`."
    other_octave: String = s("none"); "Cautionary on a note in another octave than an earlier accidental in the bar."
    next_bar: String = s("none"); "Cautionary on a note in the bar after an accidental, at the same octave."
    next_bar_other_octave: String = s("none"); "Cautionary on a note in the bar after an accidental, in another octave."
});

style_group!(SecondVienneseStyle, "second-viennese", "Second Viennese School accidentals", "Options for the `second-viennese` duration rule (`accidentals.duration: second-viennese`), where every note shows an accidental." {
    bar_repeats: String = s("always"); "A note that repeats a pitch from earlier in the bar: `always` restates the accidental; `once` prints it the first time in the bar only."
    immediate_repeats: String = s("always"); "A note repeated straight away in the same voice: `always` or `after-change` (only after a different pitch). Only with `bar-repeats: always`."
    beamed_repeats: String = s("always"); "Repeated notes within a beamed group: `always` or `once` (first note of the group only). Only with `bar-repeats: always`."
});

style_group!(TranspositionStyle, "transposition", "Transposition", "Spelling of transposing instruments' written parts." {
    fewer_key_accidentals: bool = true; "Use the enharmonic key signature with fewer accidentals (D♭ major rather than C♯ major). Notes are respelled to match. Ties (F♯ and G♭ major) keep the plain transposition. `false` respells only keys beyond seven sharps or flats."
    simpler_accidentals: bool = true; "Respell written notes that come out with a double sharp or double flat after transposition (F𝄪 becomes G) when the concert pitch had none."
});

style_group!(BeamStyle, "beams", "Beams", "Automatic and manual beaming, and beam geometry." {
    auto: bool = true; "Beam notes automatically by beat. Use `#autobeam(off)`, `[ ]` and `#nobeam` to control individual passages."
    thickness: f64 = 0.5; "Beam thickness."
    spacing: f64 = 0.25; "Gap between stacked beams (16ths, 32nds)."
    max_slope: f64 = 1.0; "Largest vertical rise of a beam over its whole length."
    min_stem: f64 = 3.0; "Shortest stem allowed under a beam."
    join_tuplets: bool = false; "Allow automatic beams to continue from one tuplet into the next (normally each tuplet gets its own beam)."
    sixteenths_by_beat: bool = true; "In 4/4 and 2/2, split beams of 16ths and shorter at each quarter-note beat."
    grace_beams: bool = true; "Beam consecutive grace notes (eighths and shorter) together."
    beam_over_rests: bool = false; "Continue automatic beams across rests inside a beat."
    color: String = s("auto"); "Colour of beams; `auto` follows the notes when they share one colour, else black."
});

style_group!(SlurStyle, "slurs", "Slurs and ties", "Shape and thickness of slurs and ties." {
    midpoint_thickness: f64 = 0.22; "Slur thickness in the middle."
    endpoint_thickness: f64 = 0.07; "Slur thickness at the ends."
    min_height: f64 = 0.9; "Lowest slur arch."
    max_height: f64 = 2.8; "Highest slur arch before obstacles are taken into account."
    height_ratio: f64 = 0.12; "Arch height as a proportion of the slur's length."
    clearance: f64 = 0.5; "Space kept between a slur and the notes, stems and beams under it."
    nested_gap: f64 = 1.0; "Extra distance for each slur nested inside another."
    tie_midpoint_thickness: f64 = 0.22; "Tie thickness in the middle."
    tie_endpoint_thickness: f64 = 0.07; "Tie thickness at the ends."
    tie_gap: f64 = 0.15; "Gap between a tie's end and the notehead."
    color: String = s("auto"); "Colour of slurs and ties; `auto` is black."
});

style_group!(ArticulationStyle, "articulations", "Articulations", "Articulations, ornaments and fermatas." {
    scale: f64 = 1.25; "Size of articulation and ornament glyphs."
    gap: f64 = 0.55; "Distance from the notehead (or stem end) to the nearest articulation."
    stack_gap: f64 = 0.35; "Gap between stacked articulations."
    staff_padding: f64 = 1.0; "Minimum distance of ornaments and fermatas from the staff."
    color: String = s("auto"); "Colour of articulations, ornaments and fermatas; `auto` follows the note."
});

style_group!(ChordStyle, "chords", "Chord symbols", "Chord symbols from `#chords[ … ]` lines: how they are spelled and drawn, and where they go. `preset` sets every setting of how they look at once, in one of nine conventions; settings written with it, or after it, change it. Their font and size are `text.chord-font` and `text.chord-size`; distances are in staff spaces." {
    preset: String = s("default"); "A set of appearance settings at once: `default`, `boston`, `brandt-roemer`, `indiana`, `new-york`, `nashville`, `jazz-standards`, `ross` or `japanese` (see the chord symbols chapter). Settings written in the same rule, or later, win over it."
    system: String = s("groups"); "Staves that show the system-wide `#chords[ … ]` line, written at the top level: `groups` (above the top staff of each bracketed group, and of each part outside a group), `top` (above the top staff of each system), `parts` (above the top staff of every part), `none`, or the labels of the parts that show it, above the top staff of each: `@guitar` or `(@guitar, @piano)`. Hidden empty staves are skipped: the symbols go on the highest staff of the group, or of the part, that is shown. Part scores follow it too, unless `chords.part-scores` says otherwise."
    part_scores: String = s("auto"); "Part scores that show the system-wide `#chords[ … ]` line: `auto` (as `chords.system` says: those of the parts it names, or else all of them, or with `none` none), `all`, `none`, or the labels of the parts whose part scores show it: `@guitar` or `(@guitar, @piano)`."
    place: String = s("above"); "Side of the staff for a `#chords[ … ]` line written in music without `place`: `above` or `below`."
    root: String = s("letters"); "How roots are named: `letters` (C♯), `solfege` (Do♯) or `nashville` (scale degrees of the key: ♭3)."
    root_accidental: String = s("baseline"); "Position of the root's accidental: `baseline`, `superscript` or `subscript`."
    accidentals: String = s("symbols"); "Accidentals of letter roots: `symbols` (C♯) or `german` (Cis, Es)."
    b_names: String = s("b"); "Names of B and B flat: `b` (B, B♭), `h` (H, B♭), `h-b` (H, B) or `natural` (B♮, B♭)."
    solfege_c: String = s("do"); "Solfège name of C: `do` or `ut`."
    solfege_d: String = s("re"); "Solfège name of D: `re` (Re) or `re-acute` (Ré)."
    solfege_g: String = s("so"); "Solfège name of G: `so` or `sol`."
    solfege_b: String = s("ti"); "Solfège name of B: `ti` or `si`."
    nashville_accidental: String = s("before"); "Nashville numbers: the accidental `before` (♭6) or `after` (6♭) the scale degree."
    nashville_accidentals: String = s("symbols"); "Nashville numbers: accidentals as `symbols` (♭6 ♯3) or `plus-minus` (−6 +3)."
    pedal_text: String = s("ped."); "Word after a pedal note (`\"F ped\"`): `ped.`, `ped` or `pedal`, or any other text."
    root_only_text: String = s("bass"); "Word after a root without a chord (`\"G bass\"`): `bass`, `only` or any other text."
    major: String = s("none"); "Major triads: `none` (B♭), `triangle` (B♭△), `M` (B♭M), `ma` or `maj`."
    minor: String = s("m"); "Minor chords: `m` (Fm), `min`, `mi`, `minus` (F−) or `MI` (small capitals)."
    quality_position: String = s("baseline"); "Position of the major and minor qualities: `baseline`, `superscript` or `subscript`."
    diminished: String = s("m-flat-5"); "Diminished triads: `m-flat-5` (A♭m♭5), `dim`, `dim-dot` (dim.) or `circle` (A♭°)."
    diminished_seventh: String = s("dim7"); "Diminished seventh chords: `dim7`, `dim`, `dim-dot`, `circle` (A♭°) or `circle-7` (A♭°7)."
    diminished_position: String = s("baseline"); "Position of `dim` as text: `baseline`, `superscript` or `subscript`."
    circle_position: String = s("superscript"); "Position of the diminished circle: `baseline`, `superscript` or `subscript`."
    half_diminished: String = s("m7-flat-5"); "Half-diminished chords: `m7-flat-5` (A♭m7♭5), `slashed-circle` (A♭ø) or `slashed-circle-7` (A♭ø7)."
    half_diminished_position: String = s("superscript"); "Position of the slashed circle: `baseline`, `superscript` or `subscript`."
    augmented: String = s("aug"); "Augmented chords: `aug`, `plus` (D♭+), `plus-5` (D♭+5) or `sharp-5` (D♭(♯5))."
    augmented_position: String = s("baseline"); "Position of the augmented quality: `baseline`, `superscript` or `subscript`."
    augmented_order: String = s("before"); "The augmented quality `before` (Caug7) or `after` (C7aug) the interval."
    sus4: String = s("sus4"); "Suspended fourths: `sus4`, `sus` or `4`."
    sus2: String = s("sus2"); "Suspended seconds: `sus2`, `sus` or `2`."
    sus_position: String = s("baseline"); "Position of suspensions: `baseline`, `superscript` or `subscript`."
    sus_case: String = s("lower"); "Case of `sus` and `aug`: `lower` or `upper` (small capitals)."
    interval_position: String = s("baseline"); "Position of intervals (the 7 of G7): `baseline`, `superscript` or `subscript`."
    interval_number: String = s("inline"); "The number after `maj` on the baseline: `inline` (Fmaj7) or `superscript` (Fmaj⁷)."
    interval_number_subscript: String = s("inline"); "The number after `maj` in a subscript: `inline` (in the subscript) or `superscript`."
    open_fifth: String = s("omit3"); "Root and fifth (`C5`): `omit3` (Comit3) or `5` (C5)."
    six_nine: String = s("add"); "6/9 chords: `add` (C6add9), `linear` (C6/9), `diagonal`, `six-over-nine-line`, `six-over-nine`, `nine-over-six-line` or `nine-over-six`."
    six_nine_altered: bool = true; "Use the 6/9 appearance also when the chord has other alterations."
    major_seventh: String = s("maj7"); "Major sevenths: `maj7`, `Maj7`, `MA7`, `triangle` (F△7), `sharp-7` (F(♯7)) or `M7` (small capital M)."
    major_seventh_position: String = s("baseline"); "Position of the major seventh: `baseline`, `superscript` or `subscript`."
    triangle_seven: bool = true; "With `major-seventh: triangle`, write the 7 after the triangle (F△7, not F△)."
    major_extended: String = s("implicit"); "Major seventh chords with a ninth and more: `implicit` (Cmaj9) or `explicit` (C9maj7)."
    minor_major: String = s("maj7"); "The major seventh of minor and augmented chords: `maj7`, `Maj7`, `MA7`, `triangle`, `sharp-7` or `M7`."
    minor_major_position: String = s("baseline"); "Its position: `baseline`, `superscript` or `subscript`."
    minor_triangle_seven: bool = true; "With `minor-major: triangle`, write the 7 after the triangle."
    minor_major_extended: String = s("implicit"); "Minor-major chords with a ninth and more: `implicit` (Cm(maj9)) or `explicit` (Cm9(maj7))."
    minor_major_parentheses: bool = true; "Put the major seventh of minor and augmented chords in parentheses: Cm(maj7)."
    alterations_position: String = s("superscript"); "Position of alterations and added notes in a row: `baseline`, `superscript` or `subscript`."
    alterations: String = s("stacked"); "Two or more alterations: `stacked` (one above the other) or `linear` (in a row)."
    alteration_accidental: String = s("before"); "The accidental of an alteration `before` (♭9) or `after` (9♭) its number."
    alterations_stack: String = s("center"); "Stacked alterations: `center` (centred on the root) or `bottom` (on the root's baseline)."
    alterations_align: String = s("left"); "Stacked alterations: `left` aligned or `center` aligned."
    alteration_accidentals: String = s("symbols"); "Accidentals of alterations: `symbols` (♭5 ♯9), `plus-minus` (−5 +9) or `plus-flat` (♭5 +9)."
    alteration_parentheses: String = s("always"); "Parentheses round alterations: `always`, `multiple` (for two or more) or `never`."
    omit_text: String = s("omit"); "Word for omitted notes: `omit` (Comit3), `no` (Cno3) or any other text."
    add_case: String = s("lower"); "Case of `add` and `omit`: `lower` or `upper` (small capitals)."
    add: String = s("always"); "The word `add` before added notes: `always`, `implicit` (left out in chords with a sixth or seventh) or `never`."
    alteration_separator: String = s("space"); "Between alterations in a row: `space`, `comma-unaltered` (a comma when an unaltered note is added), `comma-additions` (a comma when any note is added) or `comma`."
    alt: String = s("double-both"); "Dominant chords written `alt` instead of their alterations: `double-both` (both fifths and both ninths altered), `double-either` (both fifths or both ninths, and the other altered), `single-both` (an altered fifth and an altered ninth) or `never`. A symbol written with `alt` is always shown so."
    alt_text: String = s("Alt."); "Text of altered chords: `Alt.`, `Alt`, `alt`, `alt.`, `ALT` or any other text."
    alt_position: String = s("baseline"); "Position of `alt`: `baseline`, `superscript` or `subscript`."
    alt_parentheses: bool = false; "Put `alt` in parentheses: A♭7(alt.)."
    bass_separator: String = s("slash"); "Between a chord and its bass note: `slash` (C/E) or `text` (C on E; see `bass-text`)."
    bass_text: String = s("on"); "Word between a chord and its bass note with `bass-separator: text`."
    bass_arrangement: String = s("linear"); "Bass notes: `linear` (C/E), `stacked` (over a line) or `diagonal`."
    repeated_bass: String = s("bass-only"); "The same chord again over a new bass: `bass-only` (/B) or `full` (C/B)."
    repeated_bass_within: f64 = 1.0; "With `repeated-bass: bass-only`, how close the chord before must be, in `repeated-bass-unit`s."
    repeated_bass_unit: String = s("bars"); "Unit of `repeated-bass-within`: `bars` or `beats`."
    polychords: String = s("stacked"); "Polychords (`\"D|C\"`): `stacked`, `diagonal` or `linear` (D/C)."
    transposed_roots: String = s("all"); "Roots and bass notes at written pitch and in capo chords: `all` (the root for the key, whatever its accidentals), `no-double` (no double sharps or flats) or `no-double-uncommon` (no B♯, C♭, E♯ or F♭ either)."
    bass_interval: String = s("simpler"); "When respelling makes the interval from root to bass complex (D♯/G): `simpler` (respell the root: E♭/G) or `complex` (keep it)."
    mode_case: String = s("modes-title"); "Case of mode names (`\"C dorian\"`): `modes-title` (Phryg., mel. min.), `title` (Phryg., Mel. Min.) or `lower`."
    mode_period: bool = true; "End abbreviated mode names with a period: Mixo."
    mode_position: String = s("superscript"); "Position of mode names: `baseline`, `superscript` or `subscript`."
    mode_gap: f64 = 0.25; "Gap between a root and its mode name."
    capo_chords: String = s("both"); "Chord symbols of a part with a capo: `both` (the sounding chord, with the chord shape above it), `sounding` or `capo` (the shapes only)."
    capo_style: String = s("italic"); "Capo chord symbols: `italic`, `normal` or `parentheses`."
    capo_scale: f64 = 1.0; "Size of capo chord symbols, relative to the others."
    capo_align: String = s("center"); "A capo chord symbol `center`ed above its chord, or `left` aligned with it."
    capo_distance: f64 = 1.0; "Gap between capo chord symbols and the chord symbols under them."
    paren_gap: f64 = 0.125; "Gap between a parenthesised chord symbol (`\"(C7)\"`) and its parentheses."
    paren_height: f64 = 1.15; "Height of a chord symbol's parentheses relative to the symbol's height."
    paren_scale_linear: bool = true; "Make a symbol's parentheses as tall as the whole symbol (its slash and raised parts), not only its root."
    paren_suppress: String = s("final"); "In a parenthesised chord symbol, leave out the parentheses round its alterations: `final` (of the last chord), `final-closing` (of the last chord when nothing follows them), `all`, `all-closing` or `never`."
    paren_bass_alterations: bool = true; "Keep the parentheses round alterations when a bass note follows them, whatever `paren-suppress` says."
    align: String = s("left"); "A chord symbol's place at its note: `left` (its root starts at the notehead), `center` or `right`."
    offset: f64 = 0.0; "Extra horizontal offset of left-aligned chord symbols."
    align_system: bool = true; "Put all chord symbols of a staff in a system on one line; otherwise each goes as close to the staff as it can."
    stacked_align: String = s("bottom"); "Stacked bass notes and polychords against the other symbols on the line: `bottom`, `middle` or `top`."
    staff_distance: f64 = 2.0; "Ideal distance between the outer staff line and the chord symbols."
    protrusion_distance: f64 = 0.75; "Distance from notes, stems and other things that reach out of the staff."
    line_gap: f64 = 1.0; "Distance between two lines of chord symbols on the same side of a staff (the staff's own line and the system-wide line)."
    avoid_collisions: bool = true; "Move chord symbols out from the staff clear of what sticks out of it. Off: they keep `staff-distance`, wherever the notes are."
    superscript_offset: f64 = 0.625; "How far superscripts are raised."
    subscript_offset: f64 = 0.25; "How far subscripts are lowered."
    script_scale: f64 = 0.65; "Size of superscripts and subscripts, relative to the root."
    stack_scale: f64 = 0.65; "Size of stacked alterations, relative to the root."
    stack_gap: f64 = 0.25; "Vertical gap between stacked alterations."
    alteration_gap: f64 = 0.5; "Horizontal gap between alterations in a row."
    separator_gap: f64 = 0.5; "Gap after a comma between alterations."
    alteration_paren_gap: f64 = 0.125; "Gap between alterations and their parentheses."
    alteration_before_gap: f64 = 0.167; "Gap before the alterations."
    separator_thickness: f64 = 0.1; "Thickness of the line of stacked bass notes and polychords."
    separator_padding: f64 = 0.2; "Gap between that line and the chord symbols above and below it."
});

style_group!(NumeralStyle, "numerals", "Roman numerals", "Roman numeral analysis from `#numerals[ … ]` lines and `#numeral[…]` on notes: how it is drawn and where it goes. Its font and size are `text.numeral-font` and `text.numeral-size`; distances are in staff spaces." {
    system: String = s("bottom"); "Staves that show the system-wide `#numerals[ … ]` line, written at the top level: `bottom` (below the bottom staff of each system), `groups` (below the bottom staff of each bracketed group, and of each part outside a group), `parts` (below the bottom staff of every part), `top` (above the top staff of each system), `none`, or the labels of the parts that show it, below the bottom staff of each: `@cello` or `(@piano, @cello)`. Hidden empty staves are skipped."
    part_scores: String = s("auto"); "Part scores that show the system-wide `#numerals[ … ]` line: `auto` (as `numerals.system` says), `all`, `none`, or the labels of the parts whose part scores show it."
    place: String = s("below"); "Side of the staff for a `#numerals[ … ]` line without `place`, and for `#numeral[…]` on notes: `above` or `below`."
    case: String = s("written"); "`written` (upper case for major and lower case for minor chords, as you write them) or `upper` (every numeral in capitals)."
    align: String = s("left"); "A numeral's place at its note: `left` (it starts at the notehead), `center` or `right`. A key before it (`G: V`) always hangs to the left."
    align_system: bool = true; "Put all numerals of a staff in a system on one line; otherwise each goes as close to the staff as it can."
    staff_distance: f64 = 2.5; "Ideal distance between the outer staff line and the numerals."
    protrusion_distance: f64 = 0.75; "Distance from notes, stems, dynamics, lyrics and other things between the staff and the numerals."
    line_gap: f64 = 1.0; "Distance from another line of symbols on the same side of the staff."
    avoid_collisions: bool = true; "Move numerals out from the staff clear of what sticks out of it."
    superscript_offset: f64 = 0.95; "How far a single figure, `°`, `ø` and `+` are raised."
    script_scale: f64 = 0.62; "Size of the figures, relative to the numeral."
    figure_gap: f64 = 0.25; "Vertical gap between stacked figures."
    key_gap: f64 = 0.6; "Gap between a key and its numeral."
    reading_gap: f64 = 1.6; "Vertical gap between the two readings of a pivot chord (`vi|G: ii`)."
});

style_group!(FiguredBassStyle, "figured-bass", "Figured bass", "Figured bass from `#figured-bass[ … ]` lines and `#figures[…]` on notes: how it is drawn and where it goes. The figures are glyphs of the music font; distances are in staff spaces." {
    system: String = s("bottom"); "Staves that show the system-wide `#figured-bass[ … ]` line, written at the top level: `bottom` (below the bottom staff of each system), `groups` (below the bottom staff of each bracketed group, and of each part outside a group), `parts` (below the bottom staff of every part), `top` (above the top staff of each system), `none`, or the labels of the parts that show it, below the bottom staff of each: `@continuo` or `(@cello, @organ)`. Hidden empty staves are skipped."
    part_scores: String = s("auto"); "Part scores that show the system-wide `#figured-bass[ … ]` line: `auto` (as `figured-bass.system` says), `all`, `none`, or the labels of the parts whose part scores show it."
    place: String = s("below"); "Side of the staff for a `#figured-bass[ … ]` line without `place`, and for `#figures[…]` on notes: `below` or `above`."
    scale: f64 = 1.35; "Size of the figures. At 1 they are as tall as a staff space."
    align: String = s("center"); "The figures' place at their note: `center` (under the notehead), `left` or `right`. Accidentals before a figure hang to the left."
    align_system: bool = true; "Line up the figures nearest the staff along the system; otherwise each column goes as close to the staff as it can."
    staff_distance: f64 = 1.5; "Ideal distance between the outer staff line and the figures."
    protrusion_distance: f64 = 0.75; "Distance from notes, stems and other things that reach out of the staff."
    line_gap: f64 = 1.0; "Distance from another line of symbols on the same side of the staff."
    avoid_collisions: bool = true; "Move figures out from the staff clear of what sticks out of it."
    row_gap: f64 = 0.45; "Vertical gap between the figures of a column."
    accidental_gap: f64 = 0.08; "Gap between a figure and its accidental or bracket."
    line_thickness: f64 = 0.16; "Thickness of the lines that hold a figure (`<->`)."
    line_padding: f64 = 0.3; "Gap between a figure and its line."
});

style_group!(DynamicStyle, "dynamics", "Dynamics and hairpins", "Dynamics, hairpins and pedal marks." {
    scale: f64 = 1.0; "Size of dynamic glyphs."
    staff_distance: f64 = 3.0; "Distance from the middle of the staff to the dynamics line (beyond the outer staff line)."
    note_clearance: f64 = 1.9; "Minimum distance between the dynamics line and the notes."
    vocal_above: bool = true; "Place dynamics above vocal staves, where they cannot clash with lyrics."
    hairpin_thickness: f64 = 0.16; "Hairpin line thickness."
    hairpin_opening: f64 = 1.1; "Height of a hairpin's open end."
    hairpin_gap: f64 = 0.9; "Gap between two hairpins that meet on the same note, and between a hairpin and a dynamic."
    hairpin_lane_gap: f64 = 1.6; "Vertical distance between overlapping (named) hairpins."
    hairpin_text: String = s("outside"); "Where the texts along a hairpin go: `outside`, beyond it from the staff, or `inline`, in a gap in the hairpin."
    text_gap: f64 = 0.4; "Gap between a dynamic or hairpin and the texts beside it."
    color: String = s("auto"); "Colour of dynamics and hairpins; `auto` is black. The texts beside them are coloured by `#show dynamics: set text(fill: …)`."
});

style_group!(BarlineStyle, "barlines", "Barlines", "Barline thickness and how barlines connect staves." {
    thin_thickness: f64 = 0.16; "Normal barline thickness."
    thick_thickness: f64 = 0.5; "Thick (final, repeat) barline thickness."
    separation: f64 = 0.4; "Gap between the two lines of a double barline."
    repeat_dot_separation: f64 = 0.16; "Gap between repeat dots and the barline."
    connect: String = s("groups"); "Barlines through staves: `groups` (through bracketed families and multi-staff instruments), `all` (through the whole system), `parts` (through each instrument's staves only) or `none`. With `groups` and `parts`, an organ's pedal staff has its own barlines."
    double_before_key_change: bool = true; "Draw a double barline before a key change."
    double_before_mid_bar_key_change: bool = true; "Draw a double barline before a key change in the middle of a bar. It does not start a new bar: bar numbers are unchanged."
    padding: f64 = 1.1; "Space between a barline and the first note after it."
    split_bar_mark: String = s("auto"); "Where a bar is divided between systems (`#break` inside a bar), its first system ends without a barline. Mark that end with two short diagonal strokes on the middle line: `auto` (in part scores, as Gould advises), `always` or `never`."
    color: String = s("auto"); "Colour of barlines and repeat dots; `auto` is black."
});

style_group!(BracketStyle, "brackets", "Brackets and braces", "Brackets for instrument families and braces for multi-staff instruments." {
    show: bool = true; "Draw brackets around families (woodwinds, brass, strings, voices…)."
    thickness: f64 = 0.6; "Bracket thickness."
    brace_width: f64 = 1.0; "Width of the brace of a grand staff."
    by_family: bool = true; "Group consecutive parts of the same family under one bracket."
});

style_group!(BarNumberStyle, "bar-numbers", "Bar numbers", "Which bar numbers are shown and how." {
    show: String = s("system"); "`system` (at the start of each system except the first), `interval` (every `bar-numbers.interval` bars), `all` (every bar) or `none`."
    interval: u32 = 5; "Interval for `show: interval`."
    size: f64 = 2.0; "Text size."
    style: String = s("italic"); "`normal`, `italic`, `bold` or `bold-italic`."
    enclosure: String = s("none"); "`none`, `box` or `circle`."
    staves: String = s("top"); "`top` (above the top staff) or `all` (above every staff)."
    split_bars: String = s("parentheses"); "The number of a bar that goes on at the start of a system, divided by `#break` inside it: `parentheses` (*(12)*, as Gould and Dorico show it), `plain` or `none`."
    restart: String = s("movement"); "In a work with movements: `movement` (each movement starts again from bar 1) or `never` (bar numbers run on through the work)."
});

style_group!(NameStyle, "names", "Instrument names", "Instrument names at the start of systems." {
    show: String = s("full-then-short"); "`full-then-short`, `full`, `short`, `staves` (only the staves of a player who has one for each instrument, `#instrument-change(…, staff: new)`; what one player's part score uses) or `none`."
    single_part: bool = true; "Show the name when the score has only one part."
});

style_group!(TupletStyle, "tuplets", "Tuplets", "Tuplet brackets and numbers." {
    bracket: String = s("auto"); "`auto` (only when the tuplet is not exactly one beam), `always` or `never`."
    number: String = s("number"); "`number` (3), `ratio` (3:2) or `none`."
    rests: String = s("collapse"); "A tuplet that holds only rests: `collapse` (the rests it lasts, without the tuplet: a full-bar rest where it fills a bar) or `written` (its own rests, with the bracket and number)."
    number_font: String = s("text"); "`text` (italic digits of the text font, which `#show tuplets: set text(…)` restyles) or `music` (the music font's own tuplet digits, bold italic in Bravura)."
    size: f64 = 2.1; "Text size of the numbers. The default makes the digits 1.5 spaces high (*Behind Bars*, p. 193)."
    bracket_thickness: f64 = 0.16; "Bracket line thickness."
});

style_group!(RestStyle, "rests", "Rests", "Full-bar and multi-bar rests, and rests of several voices on a staff." {
    multi_rests: String = s("auto"); "Combine consecutive empty bars into multi-bar rests: `auto` (in single-part scores and extracted parts), `on` or `off`."
    multi_rest_style: String = s("h-bar"); "How a multi-bar rest is drawn: `h-bar` (a thick horizontal beam with a stroke at each end) or `old-style` (the traditional symbols, which add up to the number of bars: a longa rest for four, a breve rest for two and a whole rest for one; *Behind Bars*, p. 564). Tab staves, and staves of one, two or four lines, such as percussion on a single line, keep the H-bar."
    old_style_limit: u32 = 9; "With `rests.multi-rest-style: \"old-style\"`: the most bars drawn with the traditional symbols. Longer rests get the H-bar. `2` uses a breve rest for two bars and the H-bar for the rest, as many editions do."
    multi_rest_width: f64 = 14.0; "Width of a multi-bar rest: the least, where old-style symbols or an instrument-change warning need more."
    number_gap: f64 = 0.6; "Gap between the staff and the number above a multi-bar rest. On a staff lower than the H-bar, such as a single line, it is measured from the H-bar."
    pickup: String = s("duration"); "A rest that fills a pickup bar (`#partial`), `R` or a single written rest: `duration` (rests of the pickup's own length), `whole` (a centred whole rest, as in any other bar) or `hidden` (nothing)."
    voice_bar_rests: bool = false; "Show a voice's full-bar rest in a bar that other voices on the staff fill. Normally it is left out, and the other voices take the stems of a staff without it; strict counterpoint shows it for every voice (*Behind Bars*, pp. 312–313)."
    share: bool = true; "Draw one rest where voices on the same staff rest together for the same value. `false` gives each voice its own, as in strict counterpoint (*Behind Bars*, pp. 37 and 528)."
});

style_group!(BarRepeatStyle, "bar-repeats", "Bar repeats", "Bar repeat signs (`#bar-repeat`)." {
    number: bool = true; "Print the number of bars above a sign that repeats two or more bars."
    number_size: f64 = 1.0; "Size of the numbers above the sign, as a share of a time signature's digits."
    number_gap: f64 = 0.8; "Gap between the top of the staff and the numbers above the sign."
});

style_group!(CountStyle, "count", "Bar counts", "Bars counted over a stretch of music (`#count[ … ]`)." {
    every: u32 = 4; "Print every `every`th number of a count."
    parentheses: bool = true; "Print the numbers in parentheses: (4)."
    size: f64 = 2.2; "Text size of the numbers, in staff spaces."
    gap: f64 = 0.8; "Gap between the numbers and what is drawn under them."
});

style_group!(SpacingStyle, "spacing", "Horizontal spacing", "Note spacing, justification and line breaking." {
    factor: f64 = 1.0; "Overall spacing multiplier (larger is looser)."
    quarter: f64 = 4.0; "Space after a quarter note before justification."
    ratio: f64 = 1.38; "How much more space a note gets than one of half its value."
    even_rhythms: bool = true; "Give notes of the same value the same room within a measure, even when another staff subdivides some of them."
    min_gap: f64 = 0.45; "Minimum gap between the ink of neighbouring notes."
    after_barline: f64 = 0.15; "Room after a barline beyond `barlines.padding`, as a share of the first note's space, so it stays in proportion to the spacing of the measure."
    max_stretch: f64 = 2.0; "When lyrics, chord symbols or wide notes need more room, the duration-based spacing of the whole system is widened evenly, up to this factor, so equal note values stay equally spaced; beyond it the room is added locally. `1` adds it only locally."
    min_stretch: f64 = 0.9; "How tight the duration-based spacing may get, as a share of the normal spacing, to put more bars on a system. Used only where the systems would else be sparse, such as one bar stretched over each; `1` never goes below the normal spacing."
    justify: String = s("auto"); "`auto` (justify all systems; the last only when it is at least `spacing.last-system-fill` full), `all`, `ragged` (never stretch) or `ragged-last`."
    odd_bars_penalty: f64 = 0.2; "Tie-breaker in line breaking against systems with an odd number of bars (`0` ignores it). Each system costs 1 plus 10 × its unused width squared, so small values only decide between layouts that are about as evenly full."
    last_system_fill: f64 = 0.65; "In `auto` mode, how full the last system must be to be stretched."
});

style_group!(MarkStyle, "marks", "Tempo and rehearsal marks", "Tempo marks, rehearsal marks, segno and coda." {
    metronome_scale: f64 = 0.85; "Size of the note in metronome marks."
    rehearsal_enclosure: String = s("box"); "`box`, `circle` or `none`."
    rehearsal_sequence: String = s("letters"); "Automatic `#mark` labels: `letters` (A, B, … skipping I), `numbers` or `bar-numbers`."
    rehearsal_skip_i: bool = true; "Skip the letter I in automatic rehearsal letters."
    rehearsal_restart: String = s("movement"); "In a work with movements: `movement` (automatic rehearsal marks start again from A in each movement) or `never` (they run on through the work)."
    rehearsal_align: String = s("barline"); "Where a rehearsal mark at the start of a bar goes: `barline` (centred on the barline; at the start of a system, at the start of the staff) or `note` (starting at the bar's first note)."
    staff_distance: f64 = 1.0; "Least distance between the top staff line and tempo marks, rehearsal marks, segno, coda and system text. They sit as close to the staff as this and the music, chord symbols and other text under them allow."
    padding: f64 = 0.4; "Least distance between these marks and anything drawn under or beside them."
});

style_group!(LyricStyle, "lyrics", "Lyrics", "Placement of lyrics." {
    distance: f64 = 2.6; "Distance from the lowest notation to the first line of lyrics."
    line_height: f64 = 1.25; "Distance between verses, relative to the lyric size."
    hyphen_width: f64 = 0.6; "Length of hyphens between syllables."
    hyphen_gap: f64 = 0.6; "Room kept on each side of a hyphen: the notes are spaced so that the hyphen and this room fit between its syllables, also across a barline. In a system too full for that, the room closes up first, then the hyphen shortens to half its length, and one that still has no room is left out."
    extender_thickness: f64 = 0.16; "Thickness of melisma extender lines."
    melisma_left: bool = true; "Align a syllable that starts a melisma (one with an extender line) with the left edge of its note, as is usual in vocal music; `false` centres it like the others."
    verse_gap: f64 = 0.8; "Gap between a verse label (`#lyrics(verse: \"2.\")`) and the first syllable."
});

style_group!(PolymeterStyle, "polymeter", "Polymeter", "How parts in different meters line up. The top part sets the pulse: another part's bars are stretched or compressed to fit the top part's bars when the setting allows it, so its notes are spaced against the top part as if they were tuplets (without brackets)." {
    align: String = s("beats"); "`beats`: bars with the same number of evenly spaced main beats line up, whatever the subdivision (3/4 with 9/8, 4/4 with 12/8, 2/4 with 6/8); `bars`: every bar lines up with the top part's bar, whatever its meter (3/4 against 4/4 becomes three against four); `none`: note values keep their length in every part, and barlines line up only where the bars really coincide."
});

style_group!(FreeMeterStyle, "free-meter", "Free meter", "Music without a meter (`#meter(none)`) and cadenzas (`#cadenza[ … ]`), as Gould notates them (*Behind Bars*, pp. 87 and 610–12)." {
    signature: String = s("auto"); "What stands for the time signature of `#meter(none)`: `auto` draws an X where it cancels a time signature, `always` also draws it at the start of the music, `never` draws nothing."
    double_barlines: bool = true; "Draw a double barline between bars with a meter and bars without one (`#meter(none)`)."
    accidentals: String = s("each-note"); "How long an accidental lasts in bars without a meter and in cadenzas, which have few barlines to cancel it, under the `common-practice` rule: `each-note` (that note, the same note repeated straight after it, and its beamed group) or `bar` (to the next barline, as in other bars)."
});

style_group!(CondenseStyle, "condense", "Condensing", "Condensed scores: several players of the same instrument share a staff while they are on it, and staves that are empty in a system are hidden. Follows common practice: pairs of like instruments are combined; identical lines become one line; when only one player plays it is labelled `1.` or `2.`; lines with the same rhythm become chords; independent lines become two voices (player 1 stems up, player 2 stems down)." {
    enabled: bool = false; "Turn condensing on."
    pair_same_instruments: bool = true; "Automatically condense consecutive parts with the same instrument (two flutes, four horns, …). Players who start on different instruments are paired if they both play some instrument."
    max_players: u32 = 2; "Largest number of players per condensed staff."
    horn_pairing: String = s("1.2,3.4"); "How four horns are paired: `1.2,3.4` or `1.3,2.4` (high and low horns)."
    groups: Vec<Vec<String>> = vec![]; "Explicit groups of parts to condense, by instrument id, name or index, e.g. `[[\"Horn 1\", \"Horn 3\"], [\"Horn 2\", \"Horn 4\"]]`. Parts in an explicit group must be consecutive."
    exclude_families: Vec<String> = vec![s("strings"), s("voice"), s("keyboard"), s("percussion")]; "Families never condensed automatically."
    order: String = s("register"); "Where players of a section who are on different instruments go: `register` (a player on a higher instrument goes above the others: piccolo above flute) or `players` (always in player order)."
    chords: bool = true; "Combine lines with identical rhythm into chords on one stem."
    unison_label: String = s("a2"); "Label for passages where all players play the same notes (`a2`, `a 2`, `unis.`). A final 2 becomes the number of players."
    unison_labels: String = s("auto"); "Label passages where all players play: `auto` (one line straight after a solo is marked `a2`, so that it does not read as the solo going on; otherwise the staff's name says enough), `always` (wherever the players come together or part, `a2` and `1.2.`, as Gould asks for) or `never`."
    player_labels: bool = true; "Label passages played by one player (`1.`, `2.`)."
    hide_empty_staves: bool = true; "Hide staves that are empty in a system (first system excepted, unless `staves.hide-empty-first-system`)."
});

style_group!(DivisiStyle, "divisi", "Divisi", "Divisi (`#divisi[ … ][ … ]`): a section splitting into two or more lines, as Gould (*Behind Bars*) and Dorico notate it. Lines with the same rhythm can share stems as chords; two lines that keep clear of each other can be voices on the section's staff; anything else goes on one staff per division. Separate staves appear only from the start of a system, and the music before and after the divisi in that system is written on every staff." {
    mode: String = s("auto"); "How a divisi is notated unless its `mode:` says otherwise: `auto` (chords when the divisions share a rhythm, two voices when two lines do not cross, else separate staves), `chords`, `voices` or `staves`."
    max_chord_notes: u32 = 3; "Most divisions `auto` writes as chords on one staff; more go on separate staves."
    label: String = s("div."); "Text where the section divides."
    count_label: String = s("div. a {n}"); "Text where the section divides into three or more on one staff; `{n}` is the number of divisions."
    unison_label: String = s("unis."); "Text where the section plays together again."
    solo_label: String = s("solo"); "Label of a solo division, and its staff."
    others_label: String = s("gli altri"); "Label of the section's division beside a solo (`gli altri`, `others`, `tutti`)."
    tutti_label: String = s("tutti"); "Text where the section plays together again after a solo."
    staff_labels: bool = true; "Name each divided staff: the part's name and the division (`Violin I 1`, `Violin I solo`)."
    sub_bracket: bool = true; "Join the divided staves with a thin sub-bracket."
});

style_group!(OssiaStyle, "ossia", "Ossia", "Ossia staves (`#ossia[ … ]`): an alternative to a passage, on a small staff beside the part's for as long as it lasts (Gould, *Behind Bars*, \"The ossia\"). It is joined to the part's staff by a solid barline at the start of a system and by dotted barlines elsewhere; where it starts at a barline, only the dotted line between the staves is drawn there." {
    size: f64 = 0.75; "Size of the ossia staff and its music, against the part's staff."
    place: String = s("above"); "Where an ossia staff goes: `above` or `below` the part's staff."
    label: String = s("ossia"); "The label at the start of an ossia (empty: none)."
    clef: bool = true; "Show a clef where an ossia starts partway through a system."
    barlines: String = s("dotted"); "How barlines join an ossia staff to the part's: `dotted`, `solid` or `none`."
});

style_group!(ClefStyle, "clefs", "Clefs and octave lines", "Choosing clefs and octave lines to fit the music (Gould, *Behind Bars*, pp. 7–8 and 32–34). They are chosen among those the instrument's players read. A `#clef` in the music holds from there on, until `#clef(auto)`; so does an `#ottava`, until `#ottava(auto)`." {
    auto: bool = true; "Choose clefs where the music writes none. When off, a staff stays in its instrument's usual clef until a `#clef`."
    octave_lines: bool = true; "Add 8va, 8vb, 15ma and 15mb lines to very high or low passages where the music writes none, for instruments that use them."
    changes: String = s("anywhere"); "Where a chosen clef may change: `anywhere` (at a barline, or inside the bar where that is easier to read) or `barlines` (at barlines only). A `#clef` you write goes where you put it."
    octave_label_font: String = s("music"); "Labels of octave lines (8va, 15mb): `music` (the music font's glyphs) or `text` (italics of the text font at `text.expression-size`, which `#show ottava: set text(…)` restyles)."
    ledger_lines: u32 = 3; "How many ledger lines are read comfortably. A longer passage past them changes clef or takes an octave line. Instruments that read more before an octave line, such as flutes and strings (four), keep the difference."
});

style_group!(CueStyle, "cues", "Cues", "Cue notes in part scores (`#cue(@oboe)[R*2]`): what they include, how big they are and how they are transposed. Any setting can also be given to one cue as a named argument (`#cue(@oboe, slurs: false)`)." {
    articulations: bool = true; "Include articulations: staccato, tenuto, accents, marcato, breath marks and caesuras."
    ornaments: bool = true; "Include trills, turns and mordents."
    techniques: bool = true; "Include playing techniques that change the sound: harmonics, open and stopped notes, snap pizzicato, and technique words such as *pizz.*, *arco* or *con sord.* even when `text` is off. Bowings are always left out: they only matter to the cued player."
    fermatas: bool = false; "Include fermatas."
    dynamics: bool = false; "Include dynamics and hairpins."
    slurs: bool = true; "Include slurs and phrase marks. Ties are always kept."
    beams: bool = true; "Keep the cued part's manual beams; `false` beams the cue by the meter."
    tuplets: bool = true; "Include tuplet brackets and numbers."
    text: bool = false; "Include staff text (`^\"…\"`, `#markup[…]`)."
    lyrics: bool = true; "Include the lyrics of a sung part."
    chord_symbols: bool = false; "Include chord symbols, at the size of the cue: the cued part's, or else the system-wide line's, wherever they fall. Left out where the part showing the cue has chord symbols of its own."
    grace_notes: bool = true; "Include grace notes."
    lines: bool = false; "Include horizontal lines, such as pedal lines."
    label: String = s("short"); "The name on the cue: `short` (the cued part's short name), `full`, `none`, or any other text."
    label_placement: String = s("stem"); "`stem`: the label goes on the side of the cue's stems, above a cue with stems up and below one with stems down. `above`: always above the staff."
    label_pitch: bool = false; "Keep the instrument's pitch in the label (`B♭ Cl.`, `Horn in F`, or `F Hn.` for a short name without one). Off, the label names the instrument only (`Cl.`, `Hn.`)."
    label_octave: bool = true; "Add `8va` or `8vb` to the label when the cue is drawn an octave away from where it sounds, as a piccolo or contrabassoon cue is."
    label_staff_gap: f64 = 1.0; "Minimum distance from the cue label, the cue's texts and the end label to the outermost staff line, in staff spaces."
    label_gap: f64 = 0.5; "Minimum distance from the cue label, the cue's texts and the end label to notes, stems and other items, in staff spaces."
    end_label: String = s(""); "Text put on the showing part's first note after the cue, such as `Play`. Empty: none."
    size: f64 = 0.75; "Size of cue notes relative to normal notes."
    in_score: bool = false; "Also draw cues in the full score. Normally they appear in part scores only."
    transpose: String = s("auto"); "Pitch of the cue. `auto`: in the transposition of the part showing the cue, except that an instrument that transposes by octaves only (piccolo, double bass) appears as its own part writes it. `host`: always the showing part's transposition. `concert`: sounding pitch. `written`: as the cued part writes it. An interval such as `-P8` or `M2`: concert pitch moved by that interval."
    clef: String = s("source"); "`source`: the cue is drawn in the cued part's clef, with a clef change before and after it. `host`: in the clef of the part showing it, moved by octaves to stay near the staff."
    clef_position: String = s("before"); "Where the clef change goes when a cue starts at a barline: `before` the barline, as is usual, or `after` it, to show that the clef belongs to the cue."
});

style_group!(MovementStyle, "movements", "Movements", "Works in several movements (`#movement(adagio, title: \"Adagio\")[ … ]`): headings, where movements start, which staves the first system shows, and tacet movements in part scores." {
    numbers: String = s("roman"); "Number in the heading: `roman` (I. Allegro), `arabic` (1. Allegro) or `none` (Allegro)."
    start: String = s("auto"); "Where a movement starts: `auto` (a new page in the full score; a new system under the heading in part scores and on a page of `auto` height), `system`, `page` or `odd-page`. `#attacca` keeps the next movement on the same page."
    heading_align: String = s("center"); "Heading alignment: `center` (in the middle of the page, under the title) or `left`."
    heading_size: f64 = 13.0; "Heading text size, in points."
    gap: f64 = 4.0; "Extra space above a heading that starts in the middle of a page, in staff spaces."
    first_system: String = s("playing"); "Staves on a movement's first system: `playing` (every player with music in the movement), `all` (every player in the work, with *tacet* on the staves of those who sit it out) or `sounding` (only staves with notes on that system)."
    tacet_list: bool = false; "Print a line above a movement's first system naming the players who are tacet in it."
    tacet: String = s("line"); "A tacet movement in a part score: `line` (a heading and the word *tacet*) or `omit` (nothing)."
    tacet_text: String = s("tacet"); "The word for a movement a player sits out."
    attacca_text: String = s("attacca"); "Text that `#attacca` prints when given none."
});

style_group!(TabStyle, "tab", "Tablature", "Fretted instruments: which staves they show, how strings and frets are chosen, and how tablature is drawn. Fret numbers use `text.tab-font`." {
    show: String = s("both"); "Staves for fretted parts: `both` (notation with a linked tab staff below), `notation` or `tab`. A part can choose with `#tab(show: …)`."
    rhythms: String = s("auto"); "Rhythms (stems, beams, flags, dots) on the tab staff: `auto` shows them only when tab is shown without notation; `on` or `off`."
    line_spacing: f64 = 1.5; "Distance between the lines (strings) of a tab staff, in staff spaces."
    clef: bool = true; "Draw the TAB clef at the start of every system."
    fret_size: f64 = 1.5; "Size of fret numbers."
    max_span: u64 = 4; "Widest stretch, in frets, the automatic fret choice allows within one chord."
    prefer_open_strings: bool = true; "Prefer open strings to the same note stopped on another string."
    tuning_label: bool = true; "Print a non-standard tuning at the start of the piece (\"6 = D\"), and every tuning change."
    stem_direction: String = s("up"); "Default stem direction on tab staves: `up` or `down`. In a bar that two voices of `#voices` share, the upper one's stems go up and the lower one's down."
    stem_end: String = s("outside-staff"); "Where stems start: `outside-staff` (they stand clear of the staff), `outermost-note` (from the fret number nearest the stem's end) or `innermost-note` (through the chord, from the far note)."
    stem_length: f64 = 3.0; "Minimum distance between the outermost string and the outer end of a stem."
    stem_staff_gap: f64 = 0.5; "Gap between the outermost string and the inner end of a stem, for `outside-staff`."
    stem_fret_gap: f64 = 0.125; "Gap between the outside of a fret number and the inner end of a stem, for `outermost-note` and `innermost-note`."
    stem_enclosure_align: String = s("edge"); "Horizontal alignment of stems on enclosed fret numbers: `edge` (at the right edge of the fret number for a stem up, the left for a stem down) or `centered`."
    slash_stem_align: String = s("edge"); "Horizontal alignment of stems on rhythmic slashes (notes with slash noteheads): `edge` (at the upper right corner of the slash for a stem up, the lower left for a stem down, as on a notation staff) or `centered`."
    slash_stem_gap: f64 = 0.0; "Gap between a rhythmic slash and the inner end of its stem. `0`: they join. Negative: the stem runs on past the join."
    grace_stems: bool = true; "Draw stems on grace notes when the tab staff has rhythms."
    grace_scale: f64 = 0.8; "Size of grace-note fret numbers."
    dots: String = s("outside-staff"); "Rhythm dots: `outside-staff` (beside the stem) or `next-to-notes` (beside the fret numbers)."
    enclosures: String = s("none"); "Enclosures round notes and chords longer than a quarter note: `none`, `ellipse` or `rounded-rectangle`."
    single_enclosure: String = s("ellipse"); "Enclosure shape for a single note: `circle` (always round) or `ellipse` (may be wider than tall)."
    erase_background: bool = true; "Erase the staff lines behind fret numbers."
    enclosure_thickness: f64 = 0.2; "Thickness of enclosures."
    ellipse_padding: f64 = 0.0; "Extra padding inside ellipse and circle enclosures."
    rectangle_padding_x: f64 = 0.3; "Extra horizontal padding inside rounded-rectangle enclosures."
    rectangle_padding_y: f64 = 0.0; "Extra vertical padding inside rounded-rectangle enclosures."
    ties: String = s("hide-except-bar-start"); "Tied notes: `show` (fret numbers with ties), `parentheses-with-ties`, `parentheses` (no ties), `hide-except-bar-start` (hidden, but shown in parentheses at the start of a bar), `hide` (fret numbers and ties hidden), `brackets` (hidden, with square brackets round each number that is shown) or `brackets-grouped` (the same, with one pair of brackets round numbers on neighbouring strings). A hidden number is still shown when a slide, bend, open tie or slur starts from it: in parentheses, or in the brackets of the last two."
    chord_ties: String = s("each"); "Ties in chords: `each` (a tie for every pair of notes) or `single` (one tie for the chord)."
    tie_style: String = s("solid"); "Ties: `solid` or `dashed`."
    bracket_thickness: f64 = 0.1667; "Thickness of the square brackets round tied fret numbers, for `brackets` and `brackets-grouped`."
    bracket_hook: f64 = 0.5; "Length of the hooks of those square brackets, which end where the number begins: longer hooks make wider brackets."
    articulations: String = s("auto"); "Articulations, ornaments and fermatas on the tab staff: `auto` shows them only when tab is shown without notation; `on` or `off`."
    natural_harmonics: String = s("angle-brackets"); "The touched fret of a natural harmonic: in `angle-brackets` (<12>), in `parentheses` or `plain`."
    artificial_harmonics: String = s("parentheses"); "The touched fret of an artificial harmonic, after the stopped one: in `parentheses` (5(17)), in `angle-brackets` or `hide`."
    slur_letters: bool = false; "Print H (hammer-on) or P (pull-off) over each pair of slurred notes on one string."
});

style_group!(TechniqueStyle, "techniques", "Playing techniques", "Slides, string bends, vibrato, palm muting, let ring and harmonics, on notation and tab staves. Their texts are the `slide`, `bend`, `palm-mute`, `let-ring` and `harmonic` elements." {
    staves: String = s("tab"); "Where P.M., *let ring*, vibrato and P.H. go when a part shows notation and tab: over the `tab` staff, over the `notation`, or `both`. Slides, bends and slurs are always on both."
    slide_style: String = s("straight"); "The line of a slide: `straight` or `wavy`."
    slide_text: String = s(""); "Text over a slide to the next note, such as `gliss.`."
    slide_thickness: f64 = 0.16; "Thickness of slide lines."
    slide_length: f64 = 1.6; "Length of a slide into or out of a note."
    bend_thickness: f64 = 0.13; "Thickness of bend lines."
    bend_height: f64 = 1.8; "How far above a tab staff the arrow of a bend reaches."
    bend_full: String = s("full"); "The text for a bend of a whole tone."
    vibrato_height: f64 = 0.5; "Height of the wavy line of vibrato, from crest to trough. Wide vibrato is twice as high."
    palm_mute_text: String = s("P.M."); "The text of palm muting."
    let_ring_text: String = s("let ring"); "The text of `#let-ring[ … ]`."
    pinch_text: String = s("P.H."); "The text of a pinch harmonic."
    touch_text: String = s("T.H."); "The text of a touch harmonic on a fretted instrument."
    harp_text: String = s("H.H."); "The text of a harp harmonic on a fretted instrument."
    natural_harmonics: String = s("auto"); "How natural harmonics are written: `sounding` (the note that sounds, with a circle), `touched` (a diamond where the string is touched, with the string's number) or `auto`: touched on fretted instruments, sounding on others."
    sounding_pitches: String = s("auto"); "Print the pitch a harmonic sounds after it, small and in parentheses: `auto` (where the fingering is not a common one: not an octave, nor a fourth on bowed strings), `always` or `never`."
    check_harmonics: String = s("warn"); "Check that every harmonic can be played on the instrument's strings: `warn` gives a warning for one that cannot; `off` checks nothing."
    hand_reach: String = s("auto"); "How far a player's hand reaches on a string of a bowed instrument, from the finger or thumb that stops an artificial harmonic to the one that touches it: `auto` (as far as is feasible: 125mm on violin and viola, 220mm on cello and 180mm on double bass), `comfortable` (what most hands reach with ease: 90mm, 90mm, 165mm and 135mm) or a length, such as `110mm`."
    size: f64 = 1.4; "Text size of technique texts and bend amounts."
});

impl TechniqueStyle {
    /// The text over a harmonic of this kind.
    pub(crate) fn harmonic_text(&self, kind: &str) -> String {
        match kind {
            "touch" => &self.touch_text,
            "harp" => &self.harp_text,
            _ => &self.pinch_text,
        }
        .clone()
    }
}

style_group!(CapoStyle, "capo", "Capo", "How a capo changes the notation of fretted instruments. Tab frets always count from the capo." {
    notation: String = s("transposed"); "`transposed`: notation is written as if the capo were the nut, so shapes read as usual (a capo on 2 writes concert D as C). `sounding`: notation stays at sounding pitch."
    label: bool = true; "Print the capo (\"Capo II\") at the start and at every change."
    roman: bool = true; "Number capo frets in Roman numerals (Capo II) rather than Arabic (Capo 2)."
});

style_group!(ScordaturaStyle, "scordatura", "Scordatura", "How bowed strings with a `#tuning(…)` of their own are written. The text is the `tuning` element." {
    notation: String = s("auto"); "`auto`: as fingered where every string is moved by the same interval (solo tuning on the double bass), which makes a transposing instrument of it, and otherwise at sounding pitch. `fingered`: always as if the strings had their usual tuning. `sounding`: always as it sounds. A score at concert pitch shows the sounding pitch whatever this says."
    label: String = s("staff"); "How the tuning is announced at the start: `staff` (the open strings on a small staff), `text` (the strings that change, `IV = E♭`) or `none`. A change later in the music is always in words, unless this is `none`."
    text: String = s("auto"); "The words before the open strings: `auto` (Scordatura, Solo tuning or Viennese tuning), or your own. Empty for none."
    strings: String = s("auto"); "Which strings are marked where notes are written as fingered and the strings are not all moved alike: `auto` (a note that is not on the string its notation implies, the highest that has it), `always` or `never`."
    staff_size: f64 = 0.65; "Size of the small staff, relative to the part's."
});

style_group!(PedalStyle, "pedals", "Harp pedals", "How harp pedal settings (`#pedals`) are printed and checked." {
    opening: String = s("diagram"); "A full setting (all seven pedals, as at the start): `diagram` (the pedal diagram) or `names` (D C♯ B♭ E♭ F G A)."
    changes: String = s("names"); "A change of some pedals: `names` (C♯ F♮) or `diagram` (the whole setting again as a diagram)."
    placement: String = s("between"); "`between` the harp's two staves, centred in the gap, `above` or `below` the staff the setting is written in."
    stack: String = s("line"); "Several changes at once: on one `line` in pedal order, or stacked by `feet`, the right foot's (E F G A) above the left foot's (D C B)."
    enclosure: String = s("none"); "A frame round changes: `none`, `box` or `circle`."
    check: String = s("warn"); "Check every harp note against the pedals: `warn` gives a warning for a note they cannot play; `off` checks nothing."
    auto_changes: bool = false; "Add the changes the music needs where none is written, each as late as the player can make it: in the last rest before the note that needs it."
    repeat_after_tacet: u32 = 8; "Print the whole setting again as a diagram at the first note after this many bars without notes. `0`: never."
    scale: f64 = 1.0; "Size of the pedal diagram."
});

style_group!(LeverStyle, "levers", "Harp levers", "How a lever harp is tuned, and how its lever settings (`#levers`) are printed and checked." {
    tuning: String = s("ef"); "The major key the harp is tuned to with every lever down: `c`, `f`, `bf`, `ef`, `af`, `df`, `gf` or `cf` (or `bb`, `eb` and so on). Each lever raises its string by a semitone."
    opening: String = s("names"); "A full setting (every string, as at the start): `names` (C♮ D♮ E♭ F♯ G♮ A♮ B♭) or `none`."
    changes: String = s("diamonds"); "A change of single strings: `diamonds` (a hollow diamond with an accidental, on the staff at the string's pitch), `names` (F♯4) or `none`. A change to every string of a letter is always a name (F♯)."
    placement: String = s("between"); "Where the names go: `between` the harp's two staves, `above` or `below` the staff the setting is written in."
    check: String = s("warn"); "Check every note of a lever harp against its levers: `warn` gives a warning for a note they cannot play; `off` checks nothing."
    scale: f64 = 1.0; "Size of the diamonds."
});

style_group!(RegistrationStyle, "registration", "Organ registration", "How organ registrations (`#registration`) are printed." {
    enclosure: String = s("none"); "A frame round the whole block: `none` or `box`."
    placement: String = s("auto"); "Where the block goes. `auto`: at the start of the music, above the first system at its left, over the tempo, if the organ is at the top of the score; elsewhere above its staff. `staff`: always above its staff. `system`: always above the whole system."
});

style_group!(StopJambStyle, "stop-jamb", "Stop jambs", "How pictures of an organ's drawknobs (`#stop-jamb`) are drawn." {
    left: String = s("ped echo sw"); "The divisions on the left jamb, from the outside in."
    right: String = s("gt pos ch bomb solo"); "The divisions on the right jamb, from the inside out. A division named on neither side goes at the end."
    rows: u32 = 8; "The most knobs in a column; a division with more takes another column."
    frame: bool = true; "Draw a frame round each jamb."
    placement: String = s("auto"); "Where the diagram goes: `auto`, `staff` or `system`, as for `registration.placement`."
    scale: f64 = 1.0; "Size of the diagram and its names."
});

style_group!(DrawbarStyle, "drawbars", "Drawbars", "How drawbar organ settings (`#drawbars`) are printed." {
    show: String = s("diagram"); "`diagram` (nine bars, each pulled out as far as its setting), `numbers` (the registration number, 88 8000 000) or `both`."
    shading: bool = true; "Shade the bars by group, as on the instrument: the brown sub-harmonics (16′, 5⅓′) hatched, the black upper harmonics filled, the white ones outlined. `false`: every bar outlined."
    scale: f64 = 1.0; "Size of the drawbar diagram."
});

style_group!(InstrumentStyle, "instruments", "Instrument changes", "What a part shows where the player changes instrument with `#instrument-change(…)`." {
    change_supplement: String = s("To"); "Typst markup before the new instrument's name in the warning in the rests (the `instrument-change` element's `supplement`): `To`, `Muta in`, `Take`. Empty: the name alone."
    change_short: bool = false; "Name the new instrument in the warning by its short name (`To Picc.`), not its full name (the `instrument-change` element's `short`)."
    staff: String = s("auto"); "What happens to the staff where the new instrument needs another kind of staff (the `instrument-change` element's `staff`; `#instrument-change(…, staff: …)` sets it for one change): `change` changes the staff itself from there on, its lines, clef, strings and number of staves; `new` gives each instrument a staff of its own, shown in the systems where it plays; `auto` is `new` between percussion instruments, whose player attends to several at once, and `change` for everyone else. With `auto`, instruments that use the same kind of staff share it."
    hide_unused: bool = true; "Leave out the staves of a player with several (`staff: new`) in systems where that instrument does not play. `false`: show them all in every system."
});

style_group!(FingeringStyle, "fingering", "Fingering", "Fingerings written with the shorthand (`c4-3`, `<c e g>4-135`) or `#fingering[…]`. What a fingering means depends on the instrument: fingers on keyboards, strings and harp, valve combinations on valved brass, slide positions on trombones, mallets and sticking on percussion. Their text is the `fingering` element." {
    kind: String = s("auto"); "How fingerings are read, checked and placed: `auto` (as the instrument's are), or as those of another kind of instrument, for a sketch staff or an instrument Rastrum has no conventions for: `keyboard`, `bowed`, `fretted`, `harp`, `valves`, `slide`, `woodwind`, `mallets`, `sticking`, `harmonica`, `accordion-bass`, or `any` (printed as written, unchecked). Also set in music, from there on to the end of the block it is in: `#set fingering(kind: keyboard)`."
    placement: String = s("auto"); "Where fingerings go when no `^` or `_` is written: `auto` follows the instrument (above, but below on the lower staff of a keyboard or harp, left of the note on fretted instruments, below for mallets), or `above`, `below`, `left`."
    size: f64 = 1.4; "Text size of fingerings."
    gap: f64 = 0.45; "Distance from the notehead (or stem end, or articulation) to the nearest fingering."
    stack_gap: f64 = 0.15; "Gap between fingerings stacked over a chord."
    substitution: String = s("arc"); "A finger substitution (`c1-4-3`): `arc` (4 and 3 joined by a small arc) or `dash` (4–3)."
    valves: String = s("dash"); "Valve combinations on valved brass (`c4-13`): `dash` (1–3), `inline` (13), `plus` (1+3) or `stacked` (one above the other)."
    editorial: String = s("parens"); "Editorial fingerings (`#fingering(editorial: true)[2]`): in `parens` or `brackets`."
    thumb: String = s("symbol"); "How the thumb of cello and double bass thumb position (`c4-t`) prints: `symbol` (the thumb-position sign, a circle on a stem), `T` or `+`."
    extension: String = s("x"); "What prints before a finger that the hand extends to (`c4-x2`), for example `x`, `×` or `ext.`."
    harmonica: String = s("arrows"); "How the breath of a harmonica's hole prints (`c4-4b`, `d4-4d`): `arrows` (after the number, up for blow and down for draw), `signs` (+4 and −4) or `letters` (4B and 4D)."
    tab: String = s("none"); "Left-hand fingers on a tab staff without notation: `none`, `beside` (small, left of the fret number and above its string), `above` or `below` the staff. Right-hand fingers always print there."
    shift: String = s("auto"); "The line of a shift or guide finger (`c4-/1`): `auto` (from the fingering of the note before where that is near, and otherwise a short line before the finger), `line` (from the fingering before at any distance) or `short` (always a short line)."
    shift_length: f64 = 1.1; "Length of the short line."
    shift_thickness: f64 = 0.13; "Thickness of shift lines."
});

style_group!(FingeringDiagramStyle, "fingering-diagram", "Fingering diagrams", "Woodwind fingering diagrams, `#fingering-diagram(\"123 | 12 Ef\")`: the holes and keys of the instrument, filled where the player holds them down. The names of keys that have no shape are the `fingering-diagram` element." {
    direction: String = s("auto"); "How the holes run: `auto` (along the staff for flutes, one under the other for the rest), `vertical` or `horizontal`."
    placement: String = s("above"); "Where diagrams go when no `^` or `_` is written: `above` or `below` the staff."
    scale: f64 = 1.0; "Size of the diagram."
    gap: f64 = 0.8; "Distance from the staff, or the music beyond it, to the diagram."
});

style_group!(PluckStyle, "pluck", "Right-hand fingering", "Right-hand (plucking) fingers of fretted instruments, written `e4+i` or `e4+2`. Their text is the `pluck` element, italic by default." {
    placement: String = s("auto"); "Where they go: `auto` (above, or below for a lower voice), `above` or `below`."
    style: String = s("as-written"); "`as-written`, `letters` (p i m a c) or `numbers` (1–5, thumb first)."
    pinky: String = s("c"); "The letter for the little finger: `c`, `e`, `x` or `ch`."
});

style_group!(StringNumberStyle, "string-number", "String numbers", "The string a note is played on, written `c4v3`: circled numbers on fretted instruments, Roman numerals on bowed strings. Their text is the `string-number` element." {
    show: String = s("auto"); "`auto` (shown unless a tab staff already shows the string), `always` or `never`."
    style: String = s("auto"); "`auto` (circled on fretted instruments, Roman on bowed strings), `circled`, `roman` or `plain`."
    placement: String = s("auto"); "`auto` (below the note on fretted instruments, above on bowed strings), `above` or `below`."
});

style_group!(PositionStyle, "position", "Positions", "Position marks, `#position(3)`. Their text is the `position` element." {
    style: String = s("roman"); "`roman` (III) or `ordinal` (3rd pos.)."
});

style_group!(ExtensionStyle, "extension", "Double bass extension", "The marks of a double bass's extension, `#extension(d)` and `#extension(auto)`. Their text is the `extension` element." {
    style: String = s("circled"); "`circled` (the note the string is set to, in a circle), `x` (xD) or `open-closed` (xO where the extension is open and xC where it is closed at E, for extensions with a single closer or a machine)."
    rest: f64 = 1.0; "The shortest rest, in quarter notes, that `#extension(auto)` places a change in."
});

style_group!(BarreStyle, "barre", "Barré", "Barré lines, `#barre(5)[ … ]`. Their text is the `barre` element." {
    label: String = s("C"); "The letter before the fret: `C` (ceja), `B` or `CB`."
    line: String = s("dashed"); "The line over the music: `dashed` or `solid`."
});

style_group!(SulStyle, "sul", "Sul (string) lines", "Passages on one string, `#sul(g)[ … ]`. Their text is the `sul` element." {
    style: String = s("text"); "`text` (sul G) or `roman` (IV, counted from the highest string)."
});

style_group!(LineStyle, "lines", "Lines", "Lines over the music (`#line`) and beside chords (`#vline`): the defaults for what a line's arguments leave out, and how lines are drawn. Their text is the `line` element." {
    style: String = s("solid"); "The body of a line: `solid`, `dashed`, `dotted`, `wavy`, `zigzag`, `double` or `none`."
    start: String = s("none"); "The cap at the start of a line: `none`, `arrow`, `open-arrow`, `hook` (bent toward the staff), `hook-up`, `hook-down` or `bar`."
    end: String = s("none"); "The cap at the end of a line, as `lines.start`."
    placement: String = s("above"); "The side of the staff a line goes when its placement is `auto`: `above` or `below`. The lower voice of a staff with several voices puts its lines below."
    thickness: f64 = 0.16; "Line thickness."
    dash_length: f64 = 0.6; "Length of a dash of a dashed line."
    dash_gap: f64 = 0.4; "Gap between the dashes of a dashed line."
    dot_gap: f64 = 0.45; "Distance between the dots of a dotted line, centre to centre."
    wave_length: f64 = 1.0; "Length of one wave of a wavy or zigzag line."
    wave_height: f64 = 0.5; "Height of a wavy or zigzag line, from crest to trough."
    hook_length: f64 = 0.8; "Length of a hook cap."
    arrow_length: f64 = 0.9; "Length of an arrowhead."
    arrow_width: f64 = 0.7; "Width of an arrowhead."
    text_gap: f64 = 0.4; "Gap between a line and its text."
    staff_distance: f64 = 0.6; "Least distance between a line and the music it goes over, and between stacked lines."
    continuation_text: bool = true; "Repeat a line's start text in parentheses where it continues after a system break."
    color: String = s("auto"); "Colour of lines; `auto` is black. Their text is coloured by `#show line: set text(fill: …)`."
});

style_group!(CrescStyle, "cresc", "Crescendo and diminuendo", "Crescendos and diminuendos written out, `#cresc` and `#dim`: the words *cresc.* and *dim.* followed by a line to where they end, or a hairpin. `<` and `>` are always plain hairpins (the `dynamics` group). Their text is the `cresc` element." {
    form: String = s("text"); "How `#cresc` and `#dim` are drawn: `text` (*cresc.* and a line) or `hairpin`."
    style: String = s("dashed"); "The line after the text: `solid`, `dashed`, `dotted`, `wavy`, `zigzag` or `none` (the text alone)."
    hairpin_style: String = s("solid"); "The lines of a `#cresc` or `#dim` drawn as a hairpin: `solid`, `dashed` or `dotted`."
    parentheses: bool = false; "Draw `#cresc` and `#dim` hairpins in parentheses."
    cresc_text: String = s("cresc."); "The text of `#cresc`."
    dim_text: String = s("dim."); "The text of `#dim`. `#decresc` prints *decresc.*."
    poco: String = s("none"); "*poco a poco*: `none`, `start` (after the text: *cresc. poco a poco - - -*), `middle`, `spread` (its words spread over the line: *cresc. - - poco - - a - - poco - -*) or `end` (at the end of the line)."
    poco_text: String = s("poco a poco"); "The words of `poco`."
    middle_at: f64 = 50.0; "Where a middle text goes, in percent of the length."
    thickness: f64 = 0.12; "Thickness of the line."
    dash_length: f64 = 0.5; "Length of a dash of a dashed line or hairpin."
    dash_gap: f64 = 0.6; "Gap between dashes."
    dot_gap: f64 = 0.5; "Distance between dots of a dotted line or hairpin, centre to centre."
    text_gap: f64 = 0.4; "Gap between a text and the line either side of it."
    continuation_text: bool = true; "Repeat the text in parentheses, *(cresc.)*, where a line continues after a system break."
    color: String = s("auto"); "Colour of the lines and hairpins; `auto`: `dynamics.color`. Their text is coloured by `#show cresc: set text(fill: …)`."
});

style_group!(HandStyle, "hand", "Hand marks", "Hand marks, `rh` and `lh`. Their text is the `hand` element." {
    labels: String = s("english"); "`english` (r.h., l.h.), `italian` (m.d., m.s.), `french` (m.d., m.g.), `german` (r.H., l.H.) or `bracket` (an open bracket left of the notes the hand takes: from the lowest of them up for the right hand, and from the highest down for the left)."
    bracket_length: f64 = 2.0; "The shortest a bracket is, round one note or a close chord."
    bracket_hook: f64 = 0.6; "Length of a bracket's hook."
    bracket_thickness: f64 = 0.16; "Thickness of a bracket."
});

/// True if `v` is a valid `cues.transpose` value.
pub fn cue_transpose_valid(v: &str) -> bool {
    matches!(v, "auto" | "host" | "concert" | "written") || crate::pitch::Interval::parse(v).is_some()
}

/// The complete style.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Style {
    pub page: PageStyle,
    pub layout: LayoutStyle,
    pub text: TextStyle,
    pub music: MusicStyle,
    pub staves: StaffStyle,
    pub system_dividers: SystemDividerStyle,
    pub notes: NoteStyle,
    pub noteheads: NoteheadStyle,
    pub accidentals: AccidentalStyle,
    pub cautionary: CautionaryStyle,
    pub modernist: ModernistStyle,
    pub second_viennese: SecondVienneseStyle,
    pub transposition: TranspositionStyle,
    pub beams: BeamStyle,
    pub slurs: SlurStyle,
    pub articulations: ArticulationStyle,
    pub dynamics: DynamicStyle,
    pub chords: ChordStyle,
    pub numerals: NumeralStyle,
    pub figured_bass: FiguredBassStyle,
    pub barlines: BarlineStyle,
    pub brackets: BracketStyle,
    pub bar_numbers: BarNumberStyle,
    pub names: NameStyle,
    pub tuplets: TupletStyle,
    pub rests: RestStyle,
    pub bar_repeats: BarRepeatStyle,
    pub count: CountStyle,
    pub spacing: SpacingStyle,
    pub marks: MarkStyle,
    pub lyrics: LyricStyle,
    pub polymeter: PolymeterStyle,
    pub free_meter: FreeMeterStyle,
    pub condense: CondenseStyle,
    pub divisi: DivisiStyle,
    pub ossia: OssiaStyle,
    pub clefs: ClefStyle,
    pub cues: CueStyle,
    pub tab: TabStyle,
    pub techniques: TechniqueStyle,
    pub capo: CapoStyle,
    pub scordatura: ScordaturaStyle,
    pub pedals: PedalStyle,
    pub levers: LeverStyle,
    pub registration: RegistrationStyle,
    pub stop_jamb: StopJambStyle,
    pub drawbars: DrawbarStyle,
    pub instruments: InstrumentStyle,
    pub movements: MovementStyle,
    pub fingering: FingeringStyle,
    pub fingering_diagram: FingeringDiagramStyle,
    pub pluck: PluckStyle,
    pub string_number: StringNumberStyle,
    pub position: PositionStyle,
    pub extension: ExtensionStyle,
    pub barre: BarreStyle,
    pub sul: SulStyle,
    pub hand: HandStyle,
    pub lines: LineStyle,
    pub cresc: CrescStyle,
}

impl Style {
    /// Documentation of every setting, grouped.
    pub fn docs() -> Vec<GroupDoc> {
        vec![
            PageStyle::group_doc(),
            LayoutStyle::group_doc(),
            TextStyle::group_doc(),
            MusicStyle::group_doc(),
            StaffStyle::group_doc(),
            SystemDividerStyle::group_doc(),
            NoteStyle::group_doc(),
            NoteheadStyle::group_doc(),
            AccidentalStyle::group_doc(),
            CautionaryStyle::group_doc(),
            ModernistStyle::group_doc(),
            SecondVienneseStyle::group_doc(),
            TranspositionStyle::group_doc(),
            BeamStyle::group_doc(),
            SlurStyle::group_doc(),
            ArticulationStyle::group_doc(),
            DynamicStyle::group_doc(),
            ChordStyle::group_doc(),
            NumeralStyle::group_doc(),
            FiguredBassStyle::group_doc(),
            BarlineStyle::group_doc(),
            BracketStyle::group_doc(),
            BarNumberStyle::group_doc(),
            NameStyle::group_doc(),
            TupletStyle::group_doc(),
            RestStyle::group_doc(),
            BarRepeatStyle::group_doc(),
            CountStyle::group_doc(),
            SpacingStyle::group_doc(),
            MarkStyle::group_doc(),
            LyricStyle::group_doc(),
            PolymeterStyle::group_doc(),
            FreeMeterStyle::group_doc(),
            CondenseStyle::group_doc(),
            DivisiStyle::group_doc(),
            OssiaStyle::group_doc(),
            ClefStyle::group_doc(),
            CueStyle::group_doc(),
            TabStyle::group_doc(),
            TechniqueStyle::group_doc(),
            CapoStyle::group_doc(),
            ScordaturaStyle::group_doc(),
            PedalStyle::group_doc(),
            LeverStyle::group_doc(),
            RegistrationStyle::group_doc(),
            StopJambStyle::group_doc(),
            DrawbarStyle::group_doc(),
            InstrumentStyle::group_doc(),
            MovementStyle::group_doc(),
            FingeringStyle::group_doc(),
            FingeringDiagramStyle::group_doc(),
            PluckStyle::group_doc(),
            StringNumberStyle::group_doc(),
            PositionStyle::group_doc(),
            ExtensionStyle::group_doc(),
            BarreStyle::group_doc(),
            SulStyle::group_doc(),
            HandStyle::group_doc(),
            LineStyle::group_doc(),
            CrescStyle::group_doc(),
        ]
    }

    /// All valid dotted keys.
    pub fn keys() -> Vec<String> {
        Self::docs().into_iter().flat_map(|g| g.settings.into_iter().map(|s| s.key)).collect()
    }

    /// Build a style from defaults plus layers of overrides. Each layer is a
    /// JSON object, either nested (`{"beams": {"thickness": 0.6}}`) or with
    /// dotted keys (`{"beams.thickness": 0.6}`). Returns the style and a list of
    /// problems (unknown keys, wrong types).
    pub fn resolve(layers: &[&Value]) -> (Style, Vec<String>) {
        let mut problems = vec![];
        let mut merged = serde_json::to_value(Style::default()).unwrap();
        let known = Self::keys();
        for layer in layers {
            let Some(obj) = layer.as_object() else {
                if !layer.is_null() {
                    problems.push("style overrides must be a dictionary".into());
                }
                continue;
            };
            // A chord symbol preset first: the layer's other settings win.
            let mut entries = flatten(obj);
            entries.sort_by_key(|(k, _)| !k.ends_with("chords.preset"));
            let mut expanded = vec![];
            for (k, v) in entries {
                if k.ends_with("chords.preset") {
                    if let Some(p) = v.as_str().and_then(crate::chord_symbols::preset) {
                        expanded.extend(p);
                    }
                }
                expanded.push((k, v));
            }
            for (k, v) in expanded {
                let k = strip_category(k, &mut problems);
                if !known.contains(&k) {
                    problems.push(unknown_key_message(&k, &known));
                    continue;
                }
                let (group, field) = k.split_once('.').unwrap();
                let slot = &mut merged[group][field];
                *slot = coerce(v, slot);
            }
        }
        check_choices(&mut merged, &mut problems);
        check_colors(&mut merged, &mut problems);
        let bars = &mut merged["layout"]["bars-per-system"];
        let shown = shown_list(bars);
        let count = |w: &str| w.parse::<f64>().ok().filter(|n| *n >= 1.0 && n.fract() == 0.0).map(|n| format!("{}", n as usize));
        let words: Vec<&str> = shown.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
        let last = words.len().saturating_sub(1);
        let counts: Option<Vec<String>> = words.iter().enumerate().map(|(i, w)| count(w).or_else(|| (*w == "auto" && i == last).then(|| "auto".into()))).collect();
        *bars = Value::String(match counts.filter(|c| !c.is_empty()) {
            Some(c) => c.join(", "),
            None => {
                problems.push(format!("unknown value `{shown}` for `layout.bars-per-system`; using auto (expected `auto`, a number of bars, such as `4`, or a list of them, such as `(4, 4, 3)`, which may end in `auto`)"));
                "auto".into()
            }
        });
        let systems = &mut merged["layout"]["systems-per-page"];
        let shown = shown_list(systems);
        *systems = Value::String(if shown == "auto" {
            shown
        } else {
            count(&shown).unwrap_or_else(|| {
                problems.push(format!("unknown value `{shown}` for `layout.systems-per-page`; using auto (expected `auto` or a number of systems, such as `8`)"));
                "auto".into()
            })
        });
        for (key, default) in [("first-indent", "auto"), ("indent", "0")] {
            let indent = &mut merged["layout"][key];
            let shown = shown_list(indent);
            let length = parse_length_mm(&shown).is_some_and(|n| n.is_finite() && n >= 0.0);
            *indent = Value::String(if length || shown == default {
                shown
            } else {
                let auto = if default == "auto" { "`auto`, " } else { "" };
                problems.push(format!("unknown value `{shown}` for `layout.{key}`; using {default} (expected {auto}a number of staff spaces, such as `6`, or a length, such as `12mm`)"));
                default.into()
            });
        }
        let reach = &mut merged["techniques"]["hand-reach"];
        let shown = reach.as_str().map(str::to_string).unwrap_or_else(|| reach.to_string());
        if matches!(shown.trim(), "auto" | "comfortable") || parse_length_mm(&shown).is_some_and(|n| n.is_finite() && n > 0.0) {
            *reach = Value::String(shown.trim().into());
        } else {
            problems.push(format!("unknown value `{shown}` for `techniques.hand-reach`; using auto (expected `auto`, `comfortable` or a length, such as `110mm`)"));
            *reach = Value::String("auto".into());
        }
        match serde_json::from_value::<Style>(merged) {
            Ok(st) => (st, problems),
            Err(e) => {
                problems.push(format!("invalid style value: {e}"));
                (Style::default(), problems)
            }
        }
    }

    /// Staff space in mm, if fixed (`page.staff-space` not `auto`).
    pub fn staff_space_mm(&self) -> Option<f64> {
        parse_length_mm(&self.page.staff_space)
    }

    /// Page size in mm (width, height); `None` means auto.
    pub fn page_size_mm(&self) -> (Option<f64>, Option<f64>) {
        let (mut w, mut h) = paper_size_mm(&self.page.size).unwrap_or((Some(210.0), Some(297.0)));
        if self.page.orientation == "landscape" {
            std::mem::swap(&mut w, &mut h);
        }
        if !self.page.width.is_empty() {
            w = parse_length_mm(&self.page.width);
        }
        if !self.page.height.is_empty() {
            h = parse_length_mm(&self.page.height);
        }
        (w, h)
    }

    /// `layout.bars-per-system` for each system of a movement in turn; the
    /// last goes on for the rest of them. `None` is `auto`.
    pub fn bars_per_system(&self) -> Vec<Option<usize>> {
        self.layout.bars_per_system.split(',').map(|w| w.trim().parse().ok().filter(|n| *n > 0)).collect()
    }

    /// `layout.first-indent` in staff spaces of `staff_space_mm`; `None` for `auto`.
    pub fn first_indent(&self, staff_space_mm: f64) -> Option<f64> {
        spaces(&self.layout.first_indent, staff_space_mm)
    }

    /// `layout.indent` in staff spaces of `staff_space_mm`.
    pub fn later_indent(&self, staff_space_mm: f64) -> f64 {
        spaces(&self.layout.indent, staff_space_mm).unwrap_or(0.0)
    }

    /// Whether the page shrinks to fit the music: the width and the height
    /// are both `auto`, or `page.size` is and at most one of them is set.
    pub fn page_fits_music(&self) -> bool {
        match self.page_size_mm() {
            (None, None) => true,
            (Some(_), Some(_)) => false,
            _ => self.page.size.trim().eq_ignore_ascii_case("auto"),
        }
    }

    /// Page settings that need a sheet of paper, on a page sized to fit the
    /// music: they do nothing useful there, so the host warns about them.
    pub fn settings_without_paper(&self) -> Vec<String> {
        let (w, h) = self.page_size_mm();
        let mut v = Vec::new();
        let mut warn = |key: &str, what: &str| v.push(format!("`{key}` {what}, but the page is sized to fit the music; name a paper size, such as `#set page(paper: \"a4\")`"));
        if self.page.orientation == "landscape" && w.is_none() && h.is_none() {
            warn("page.orientation", "turns the paper");
        }
        if h.is_none() && self.layout.systems_per_page != "auto" {
            warn("layout.systems-per-page", "divides the music into pages");
        }
        if h.is_none() && self.layout.page_turns == "rests" {
            warn("layout.page-turns", "divides the music into pages");
        }
        if self.page.binding != "none" && (w.is_none() || h.is_none()) {
            warn("page.binding", "binds sheets of one size");
        }
        if self.layout.template == "blank" && self.layout.blank_pages > 1 && self.layout.blank_systems.trim() == "auto" && h.is_none() {
            warn("layout.blank-pages", "fills pages with staves");
        }
        v
    }

    /// The margins in mm: top, right, bottom, left. An `auto` margin is
    /// narrow on a page that fits the music (see [`Style::page_fits_music`]).
    pub fn margins_mm(&self) -> (f64, f64, f64, f64) {
        let fits = self.page_fits_music();
        let p = |s: &str, paper: f64| parse_length_mm(s).unwrap_or(if fits { SNIPPET_MARGIN_MM } else { paper });
        (p(&self.page.margin_top, 15.0), p(&self.page.margin_right, 15.0), p(&self.page.margin_bottom, 18.0), p(&self.page.margin_left, 15.0))
    }

    /// The extra margin on the bound edge: `page.gutter`, with a binding.
    pub fn gutter_mm(&self) -> f64 {
        if self.page.binding == "none" { 0.0 } else { parse_length_mm(&self.page.gutter).unwrap_or(0.0).max(0.0) }
    }
}

/// Which of the three kinds of option a setting is, as in Dorico: `layout`
/// (one output's page, staves, systems and spacing), `notation` (what the
/// music says and the conventions it follows) or `engraving` (how it is
/// drawn: sizes, thicknesses, distances, fonts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Layout,
    Notation,
    Engraving,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Layout, Category::Notation, Category::Engraving];

    /// The set rule that takes these settings: `layout`, `notation`, `engraving`.
    pub fn name(self) -> &'static str {
        match self {
            Category::Layout => "layout",
            Category::Notation => "notation",
            Category::Engraving => "engraving",
        }
    }

    pub fn from_name(n: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.name() == n)
    }
}

/// The category of every setting of a group, unless [`CATEGORY_OF_KEY`] says otherwise.
const CATEGORY_OF_GROUP: &[(&str, Category)] = {
    use Category::*;
    &[
        ("page", Layout),
        ("layout", Layout),
        ("text", Engraving),
        ("music", Engraving),
        ("staves", Engraving),
        ("system-dividers", Layout),
        ("notes", Engraving),
        ("noteheads", Notation),
        ("accidentals", Notation),
        ("cautionary", Notation),
        ("modernist", Notation),
        ("second-viennese", Notation),
        ("transposition", Notation),
        ("beams", Notation),
        ("slurs", Engraving),
        ("articulations", Engraving),
        ("dynamics", Engraving),
        ("chords", Engraving),
        ("numerals", Engraving),
        ("figured-bass", Engraving),
        ("barlines", Engraving),
        ("brackets", Engraving),
        ("bar-numbers", Layout),
        ("names", Layout),
        ("tuplets", Notation),
        ("rests", Layout),
        ("bar-repeats", Notation),
        ("count", Notation),
        ("spacing", Layout),
        ("marks", Notation),
        ("lyrics", Engraving),
        ("polymeter", Notation),
        ("free-meter", Notation),
        ("condense", Layout),
        ("divisi", Notation),
        ("ossia", Engraving),
        ("clefs", Notation),
        ("cues", Notation),
        ("tab", Engraving),
        ("techniques", Engraving),
        ("capo", Notation),
        ("scordatura", Notation),
        ("pedals", Notation),
        ("levers", Notation),
        ("registration", Engraving),
        ("stop-jamb", Engraving),
        ("drawbars", Notation),
        ("instruments", Notation),
        ("movements", Layout),
        ("fingering", Notation),
        ("fingering-diagram", Engraving),
        ("pluck", Notation),
        ("string-number", Notation),
        ("position", Notation),
        ("extension", Notation),
        ("barre", Notation),
        ("sul", Notation),
        ("hand", Notation),
        ("lines", Engraving),
        ("cresc", Engraving),
    ]
};

/// Settings whose category is not their group's.
const CATEGORY_OF_KEY: &[(&str, Category)] = {
    use Category::*;
    &[
        // Which staves a layout shows, and how far apart.
        ("staves.gap", Layout),
        ("staves.gap-within-part", Layout),
        ("staves.clearance", Layout),
        ("staves.hide-empty", Layout),
        ("staves.hide-empty-first-system", Layout),
        // Beam grouping is notation; the beams' shape is engraving.
        ("beams.thickness", Engraving),
        ("beams.spacing", Engraving),
        ("beams.max-slope", Engraving),
        ("beams.min-stem", Engraving),
        ("chords.system", Layout),
        ("chords.part-scores", Layout),
        ("numerals.system", Layout),
        ("numerals.part-scores", Layout),
        ("figured-bass.system", Layout),
        ("figured-bass.part-scores", Layout),
        ("barlines.connect", Layout),
        ("barlines.double-before-key-change", Notation),
        ("barlines.double-before-mid-bar-key-change", Notation),
        ("barlines.split-bar-mark", Notation),
        ("brackets.show", Layout),
        ("brackets.by-family", Layout),
        // How often bar numbers appear is layout; how they look is engraving.
        ("bar-numbers.size", Engraving),
        ("bar-numbers.style", Engraving),
        ("bar-numbers.enclosure", Engraving),
        ("bar-numbers.restart", Notation),
        ("bar-numbers.split-bars", Notation),
        ("tuplets.number-font", Engraving),
        ("clefs.octave-label-font", Engraving),
        ("tuplets.size", Engraving),
        ("tuplets.bracket-thickness", Engraving),
        ("rests.multi-rest-width", Engraving),
        ("rests.multi-rest-style", Engraving),
        ("rests.old-style-limit", Engraving),
        ("rests.number-gap", Engraving),
        ("rests.voice-bar-rests", Notation),
        ("rests.share", Notation),
        ("rests.pickup", Notation),
        ("bar-repeats.number-size", Engraving),
        ("bar-repeats.number-gap", Engraving),
        ("count.size", Engraving),
        ("count.gap", Engraving),
        ("count.parentheses", Engraving),
        ("marks.metronome-scale", Engraving),
        ("marks.rehearsal-enclosure", Engraving),
        ("marks.rehearsal-align", Engraving),
        ("marks.staff-distance", Engraving),
        ("marks.padding", Engraving),
        ("cues.size", Engraving),
        ("cues.label-staff-gap", Engraving),
        ("cues.label-gap", Engraving),
        ("cues.in-score", Layout),
        ("tab.show", Layout),
        ("tab.rhythms", Layout),
        ("tab.max-span", Notation),
        ("tab.prefer-open-strings", Notation),
        ("tab.tuning-label", Notation),
        ("tab.slur-letters", Notation),
        ("techniques.staves", Notation),
        ("techniques.slide-text", Notation),
        ("techniques.bend-full", Notation),
        ("techniques.palm-mute-text", Notation),
        ("techniques.let-ring-text", Notation),
        ("techniques.pinch-text", Notation),
        ("capo.roman", Engraving),
        ("scordatura.label", Engraving),
        ("scordatura.staff-size", Engraving),
        ("pedals.placement", Engraving),
        ("pedals.stack", Engraving),
        ("pedals.enclosure", Engraving),
        ("pedals.scale", Engraving),
        ("levers.placement", Engraving),
        ("levers.scale", Engraving),
        ("drawbars.shading", Engraving),
        ("drawbars.scale", Engraving),
        ("movements.numbers", Engraving),
        ("movements.heading-align", Engraving),
        ("movements.heading-size", Engraving),
        ("movements.tacet-text", Notation),
        ("movements.attacca-text", Notation),
        ("fingering.placement", Engraving),
        ("fingering.size", Engraving),
        ("fingering.gap", Engraving),
        ("fingering.stack-gap", Engraving),
        ("pluck.placement", Engraving),
        ("string-number.placement", Engraving),
        ("barre.line", Engraving),
        ("lines.placement", Notation),
        ("lines.continuation-text", Notation),
        ("dynamics.hairpin-text", Notation),
        ("cresc.form", Notation),
        ("cresc.cresc-text", Notation),
        ("cresc.dim-text", Notation),
        ("cresc.poco", Notation),
        ("cresc.poco-text", Notation),
        ("cresc.continuation-text", Notation),
        // Colours are engraving, whatever their group.
        ("noteheads.color", Engraving),
        ("accidentals.color", Engraving),
        ("beams.color", Engraving),
    ]
};

/// The category of a dotted setting key (`beams.thickness` is engraving).
pub fn category(key: &str) -> Category {
    if let Some((_, c)) = CATEGORY_OF_KEY.iter().find(|(k, _)| *k == key) {
        return *c;
    }
    let group = key.split_once('.').map_or(key, |(g, _)| g);
    CATEGORY_OF_GROUP.iter().find(|(g, _)| *g == group).map_or(Category::Engraving, |(_, c)| *c)
}

/// The templates a file is engraved with (`layout.template`, `--template`).
pub const TEMPLATES: &[&str] = &["score", "parts", "lead-sheet", "blank"];

const CAUTION: &[&str] = &["none", "show", "parentheses"];
const POSITIONS: &[&str] = &["baseline", "superscript", "subscript"];
const SEVENTHS: &[&str] = &["maj7", "Maj7", "MA7", "triangle", "sharp-7", "M7"];

/// Settings that take one of a fixed set of words, with the accepted words.
pub const CHOICES: &[(&str, &[&str])] = &[
    ("layout.template", TEMPLATES),
    ("layout.melody", &["all"]),
    ("barlines.split-bar-mark", &["auto", "always", "never"]),
    ("free-meter.signature", &["auto", "always", "never"]),
    ("free-meter.accidentals", &["each-note", "bar"]),
    ("bar-numbers.split-bars", &["parentheses", "plain", "none"]),
    ("page.number-position", &["auto", "top", "bottom"]),
    ("page.running-header", &["auto", "on", "off"]),
    ("page.justify", &["auto", "all", "none"]),
    ("layout.page-turns", &["auto", "rests", "none"]),
    ("page.first-side", &["auto", "right", "left"]),
    ("page.binding", &["none", "duplex", "booklet"]),
    ("page.title-page", &["auto", "on", "off"]),
    ("accidentals.duration", &["common-practice", "second-viennese", "modernist"]),
    ("condense.order", &["register", "players"]),
    ("tab.show", &["both", "notation", "tab"]),
    ("tuplets.number-font", &["text", "music"]),
    ("tuplets.rests", &["collapse", "written"]),
    ("rests.multi-rest-style", &["h-bar", "old-style"]),
    ("rests.pickup", &["duration", "whole", "hidden"]),
    ("clefs.changes", &["anywhere", "barlines"]),
    ("clefs.octave-label-font", &["music", "text"]),
    ("fingering.kind", &["auto", "keyboard", "accordion-bass", "harmonica", "bowed", "fretted", "harp", "valves", "slide", "woodwind", "mallets", "sticking", "any"]),
    ("fingering.placement", &["auto", "above", "below", "left"]),
    ("fingering.substitution", &["arc", "dash"]),
    ("fingering.valves", &["dash", "inline", "plus", "stacked"]),
    ("fingering.editorial", &["parens", "brackets"]),
    ("fingering.harmonica", &["arrows", "signs", "letters"]),
    ("fingering.tab", &["none", "beside", "above", "below"]),
    ("fingering.thumb", &["symbol", "T", "+"]),
    ("fingering.shift", &["auto", "line", "short"]),
    ("fingering-diagram.direction", &["auto", "vertical", "horizontal"]),
    ("fingering-diagram.placement", &["above", "below"]),
    ("pluck.placement", &["auto", "above", "below"]),
    ("pluck.style", &["as-written", "letters", "numbers"]),
    ("pluck.pinky", &["c", "e", "x", "ch"]),
    ("string-number.show", &["auto", "always", "never"]),
    ("string-number.style", &["auto", "circled", "roman", "plain"]),
    ("string-number.placement", &["auto", "above", "below"]),
    ("position.style", &["roman", "ordinal"]),
    ("extension.style", &["circled", "x", "open-closed"]),
    ("barre.label", &["C", "B", "CB"]),
    ("barre.line", &["dashed", "solid"]),
    ("sul.style", &["text", "roman"]),
    ("lines.style", crate::parser::LINE_STYLES),
    ("lines.start", crate::parser::LINE_CAPS),
    ("lines.end", crate::parser::LINE_CAPS),
    ("lines.placement", &["above", "below"]),
    ("dynamics.hairpin-text", &["outside", "inline"]),
    ("cresc.form", crate::parser::CRESC_FORMS),
    ("cresc.style", crate::parser::CRESC_STYLES),
    ("cresc.hairpin-style", crate::parser::HAIRPIN_STYLES),
    ("cresc.poco", crate::parser::POCO_PLACES),
    ("hand.labels", &["english", "italian", "french", "german", "bracket"]),
    ("divisi.mode", &["auto", "chords", "voices", "staves"]),
    ("system-dividers.show", &["auto", "all", "none"]),
    ("system-dividers.side", &["left", "right", "both"]),
    ("system-dividers.length", &["normal", "long", "extra-long"]),
    ("instruments.staff", &["auto", "change", "new"]),
    ("ossia.place", &["above", "below"]),
    ("ossia.barlines", &["dotted", "solid", "none"]),
    ("tab.rhythms", &["auto", "on", "off"]),
    ("tab.articulations", &["auto", "on", "off"]),
    ("techniques.natural-harmonics", &["auto", "sounding", "touched"]),
    ("techniques.sounding-pitches", &["auto", "always", "never"]),
    ("techniques.check-harmonics", &["warn", "off"]),
    ("tab.natural-harmonics", &["angle-brackets", "parentheses", "plain"]),
    ("tab.artificial-harmonics", &["parentheses", "angle-brackets", "hide"]),
    ("techniques.staves", &["tab", "notation", "both"]),
    ("techniques.slide-style", &["straight", "wavy"]),
    ("notes.stem", &["auto", "up", "down"]),
    ("tab.stem-direction", &["up", "down"]),
    ("tab.stem-end", &["outside-staff", "outermost-note", "innermost-note"]),
    ("tab.stem-enclosure-align", &["edge", "centered"]),
    ("tab.slash-stem-align", &["edge", "centered"]),
    ("tab.dots", &["outside-staff", "next-to-notes"]),
    ("tab.enclosures", &["none", "ellipse", "rounded-rectangle"]),
    ("tab.single-enclosure", &["circle", "ellipse"]),
    ("tab.ties", &["show", "parentheses-with-ties", "parentheses", "hide-except-bar-start", "hide", "brackets", "brackets-grouped"]),
    ("tab.chord-ties", &["each", "single"]),
    ("numerals.system", &["bottom", "groups", "parts", "top", "none"]),
    ("numerals.part-scores", &["auto", "all", "none"]),
    ("numerals.place", &["below", "above"]),
    ("numerals.case", &["written", "upper"]),
    ("numerals.align", &["left", "center", "right"]),
    ("figured-bass.system", &["bottom", "groups", "parts", "top", "none"]),
    ("figured-bass.part-scores", &["auto", "all", "none"]),
    ("figured-bass.place", &["below", "above"]),
    ("figured-bass.align", &["center", "left", "right"]),
    ("chords.system", &["groups", "top", "parts", "none"]),
    ("chords.part-scores", &["auto", "all", "none"]),
    ("chords.place", &["above", "below"]),
    ("chords.preset", &["default", "boston", "brandt-roemer", "indiana", "new-york", "nashville", "jazz-standards", "ross", "japanese"]),
    ("chords.root", &["letters", "solfege", "nashville"]),
    ("chords.root-accidental", POSITIONS),
    ("chords.accidentals", &["symbols", "german"]),
    ("chords.b-names", &["b", "h", "h-b", "natural"]),
    ("chords.solfege-c", &["do", "ut"]),
    ("chords.solfege-d", &["re", "re-acute"]),
    ("chords.solfege-g", &["so", "sol"]),
    ("chords.solfege-b", &["ti", "si"]),
    ("chords.nashville-accidental", &["before", "after"]),
    ("chords.nashville-accidentals", &["symbols", "plus-minus"]),
    ("chords.major", &["none", "triangle", "M", "ma", "maj"]),
    ("chords.minor", &["m", "min", "mi", "minus", "MI"]),
    ("chords.quality-position", POSITIONS),
    ("chords.diminished", &["m-flat-5", "dim", "dim-dot", "circle"]),
    ("chords.diminished-seventh", &["dim7", "dim", "dim-dot", "circle", "circle-7"]),
    ("chords.diminished-position", POSITIONS),
    ("chords.circle-position", POSITIONS),
    ("chords.half-diminished", &["m7-flat-5", "slashed-circle", "slashed-circle-7"]),
    ("chords.half-diminished-position", POSITIONS),
    ("chords.augmented", &["aug", "plus", "plus-5", "sharp-5"]),
    ("chords.augmented-position", POSITIONS),
    ("chords.augmented-order", &["before", "after"]),
    ("chords.sus4", &["sus4", "sus", "4"]),
    ("chords.sus2", &["sus2", "sus", "2"]),
    ("chords.sus-position", POSITIONS),
    ("chords.sus-case", &["lower", "upper"]),
    ("chords.interval-position", POSITIONS),
    ("chords.interval-number", &["inline", "superscript"]),
    ("chords.interval-number-subscript", &["inline", "superscript"]),
    ("chords.open-fifth", &["omit3", "5"]),
    ("chords.six-nine", &["add", "linear", "diagonal", "six-over-nine-line", "six-over-nine", "nine-over-six-line", "nine-over-six"]),
    ("chords.major-seventh", SEVENTHS),
    ("chords.major-seventh-position", POSITIONS),
    ("chords.major-extended", &["implicit", "explicit"]),
    ("chords.minor-major", SEVENTHS),
    ("chords.minor-major-position", POSITIONS),
    ("chords.minor-major-extended", &["implicit", "explicit"]),
    ("chords.alterations-position", POSITIONS),
    ("chords.alterations", &["stacked", "linear"]),
    ("chords.alteration-accidental", &["before", "after"]),
    ("chords.alterations-stack", &["center", "bottom"]),
    ("chords.alterations-align", &["left", "center"]),
    ("chords.alteration-accidentals", &["symbols", "plus-minus", "plus-flat"]),
    ("chords.alteration-parentheses", &["always", "multiple", "never"]),
    ("chords.add-case", &["lower", "upper"]),
    ("chords.add", &["always", "implicit", "never"]),
    ("chords.alteration-separator", &["space", "comma-unaltered", "comma-additions", "comma"]),
    ("chords.alt", &["double-both", "double-either", "single-both", "never"]),
    ("chords.alt-position", POSITIONS),
    ("chords.bass-separator", &["slash", "text"]),
    ("chords.bass-arrangement", &["linear", "stacked", "diagonal"]),
    ("chords.repeated-bass", &["bass-only", "full"]),
    ("chords.repeated-bass-unit", &["bars", "beats"]),
    ("chords.polychords", &["stacked", "diagonal", "linear"]),
    ("chords.transposed-roots", &["all", "no-double", "no-double-uncommon"]),
    ("chords.bass-interval", &["simpler", "complex"]),
    ("chords.mode-case", &["modes-title", "title", "lower"]),
    ("chords.mode-position", POSITIONS),
    ("chords.capo-chords", &["both", "sounding", "capo"]),
    ("chords.capo-style", &["italic", "normal", "parentheses"]),
    ("chords.capo-align", &["center", "left"]),
    ("chords.paren-suppress", &["final", "final-closing", "all", "all-closing", "never"]),
    ("chords.align", &["left", "center", "right"]),
    ("chords.stacked-align", &["bottom", "middle", "top"]),
    ("tab.tie-style", &["solid", "dashed"]),
    ("capo.notation", &["transposed", "sounding"]),
    ("scordatura.notation", &["auto", "fingered", "sounding"]),
    ("scordatura.label", &["staff", "text", "none"]),
    ("scordatura.strings", &["auto", "always", "never"]),
    ("pedals.opening", &["diagram", "names"]),
    ("pedals.changes", &["names", "diagram"]),
    ("pedals.placement", &["between", "above", "below"]),
    ("pedals.stack", &["line", "feet"]),
    ("pedals.enclosure", &["none", "box", "circle"]),
    ("pedals.check", &["warn", "off"]),
    ("levers.tuning", crate::levers::TUNINGS),
    ("levers.opening", &["names", "none"]),
    ("levers.changes", &["diamonds", "names", "none"]),
    ("levers.placement", &["between", "above", "below"]),
    ("levers.check", &["warn", "off"]),
    ("registration.enclosure", &["none", "box"]),
    ("registration.placement", &["auto", "staff", "system"]),
    ("stop-jamb.placement", &["auto", "staff", "system"]),
    ("drawbars.show", &["diagram", "numbers", "both"]),
    ("accidentals.double-cancellation", &["modern", "archaic"]),
    ("accidentals.altered-unisons", &["split-stem", "single-stem"]),
    ("accidentals.scope", &["staff", "instrument"]),
    ("accidentals.altered-unison-chords", &["one-side", "alternate"]),
    ("cautionary.other-octave", CAUTION),
    ("cautionary.next-bar", CAUTION),
    ("cautionary.next-bar-other-octave", CAUTION),
    ("cautionary.next-bar-first", CAUTION),
    ("cautionary.after-grace", CAUTION),
    ("cautionary.after-trill", CAUTION),
    ("cautionary.after-cue", CAUTION),
    ("cautionary.written", CAUTION),
    ("cautionary.tied", CAUTION),
    ("cautionary.key-change", CAUTION),
    ("cautionary.mid-bar-key-change", CAUTION),
    ("cautionary.augmented-diminished", CAUTION),
    ("modernist.persist", &["note", "bar"]),
    ("modernist.immediate-repeats", &["always", "after-change"]),
    ("modernist.beamed-repeats", &["always", "once"]),
    ("modernist.same-octave", CAUTION),
    ("modernist.other-octave", CAUTION),
    ("modernist.next-bar", CAUTION),
    ("modernist.next-bar-other-octave", CAUTION),
    ("noteheads.shape", &["normal", "x", "cross", "circle-x", "diamond", "harmonic", "triangle", "triangle-down", "slash", "square", "plus", "circled"]),
    ("noteheads.shape-notes", &["none", "four", "4", "aikin", "7", "funk", "walker"]),
    ("noteheads.names", &["none", "letters", "german", "solfege", "fixed-do"]),
    ("second-viennese.bar-repeats", &["always", "once"]),
    ("second-viennese.immediate-repeats", &["always", "after-change"]),
    ("second-viennese.beamed-repeats", &["always", "once"]),
];

/// Settings of [`CHOICES`] that take part labels (`(@guitar, @piano)`) too.
pub const LABEL_SETTINGS: &[&str] = &["layout.melody", "chords.system", "chords.part-scores", "numerals.system", "numerals.part-scores", "figured-bass.system", "figured-bass.part-scores"];

/// The part labels in the value of one of [`LABEL_SETTINGS`], without their
/// `@`: `(@guitar, @piano)`, or as text `@guitar, @piano`. `None` if the
/// value is something else.
pub fn labels_in(v: &Value) -> Option<Vec<String>> {
    let words: Vec<&str> = match v {
        Value::String(s) => s.trim().trim_start_matches('(').trim_end_matches(')').split(',').collect(),
        Value::Array(a) => a.iter().map(|x| x.as_str()).collect::<Option<_>>()?,
        _ => return None,
    };
    let labels: Vec<String> = words.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).map(|w| w.strip_prefix('@').filter(|l| !l.is_empty() && l.chars().all(crate::parser::is_ident_char)).map(str::to_string)).collect::<Option<_>>()?;
    (!labels.is_empty()).then_some(labels)
}

/// Where a system-wide line of chord symbols, numerals or figures goes in
/// one output (see `Style::symbol_staves`). Numerals and figures go below
/// the bottom staff where chord symbols go above the top one.
#[derive(Clone, Debug, PartialEq)]
pub enum ChordStaves {
    Nowhere,
    /// Above the top staff of each bracketed group.
    Groups,
    /// Above the top staff of the system.
    Top,
    /// Below the bottom staff of the system.
    Bottom,
    /// Above the top staff of every part.
    Parts,
    /// Above the top staff of each part with one of these labels.
    Labelled(Vec<String>),
}

impl ChordStyle {
    /// Where the system-wide chord line goes: `chords.system`, and in a part
    /// score `chords.part-scores`.
    pub fn system_staves(&self, part_score: bool) -> ChordStaves {
        system_staves(&self.system, &self.part_scores, part_score)
    }
}

fn system_staves(system: &str, part_scores: &str, part_score: bool) -> ChordStaves {
    let read = |v: &str| match v {
        "none" => ChordStaves::Nowhere,
        "top" => ChordStaves::Top,
        "bottom" => ChordStaves::Bottom,
        "parts" => ChordStaves::Parts,
        v => labels_in(&Value::String(v.into())).map_or(ChordStaves::Groups, ChordStaves::Labelled),
    };
    let system = read(system);
    match part_scores {
        _ if !part_score => system,
        "auto" => system,
        "all" => match system {
            ChordStaves::Nowhere | ChordStaves::Labelled(_) => ChordStaves::Groups,
            s => s,
        },
        v => read(v),
    }
}

/// How a row of chord symbols, numerals or figures is placed at a staff.
pub(crate) struct SymbolRow {
    pub staff_distance: f64,
    pub protrusion_distance: f64,
    pub line_gap: f64,
    pub avoid_collisions: bool,
    pub align_system: bool,
}

impl Style {
    /// Where the system-wide line of `kind` goes.
    pub(crate) fn symbol_staves(&self, kind: SymbolKind, part_score: bool) -> ChordStaves {
        match kind {
            SymbolKind::Chords => self.chords.system_staves(part_score),
            SymbolKind::Numerals => system_staves(&self.numerals.system, &self.numerals.part_scores, part_score),
            SymbolKind::Figures => system_staves(&self.figured_bass.system, &self.figured_bass.part_scores, part_score),
        }
    }

    /// Whether a staff's own symbols of `kind` go above it by default.
    pub(crate) fn symbols_above(&self, kind: SymbolKind) -> bool {
        match kind {
            SymbolKind::Chords => self.chords.place != "below",
            SymbolKind::Numerals => self.numerals.place == "above",
            SymbolKind::Figures => self.figured_bass.place == "above",
        }
    }

    pub(crate) fn symbol_row(&self, kind: SymbolKind) -> SymbolRow {
        macro_rules! row {
            ($g:expr) => {
                SymbolRow { staff_distance: $g.staff_distance, protrusion_distance: $g.protrusion_distance, line_gap: $g.line_gap, avoid_collisions: $g.avoid_collisions, align_system: $g.align_system }
            };
        }
        match kind {
            SymbolKind::Chords => row!(self.chords),
            SymbolKind::Numerals => row!(self.numerals),
            SymbolKind::Figures => row!(self.figured_bass),
        }
    }
}

impl ChordStaves {
    /// Whether the staves of a part may show the line. A staff that players
    /// share shows it for any of them.
    pub fn include(&self, part: &crate::model::Part) -> bool {
        match self {
            ChordStaves::Nowhere => false,
            ChordStaves::Labelled(l) => part.players.iter().any(|p| l.contains(p)),
            _ => true,
        }
    }
}

/// Reset settings with an unknown word to their default, with a warning.
fn check_choices(merged: &mut Value, problems: &mut Vec<String>) {
    let defaults = serde_json::to_value(Style::default()).unwrap();
    for (key, allowed) in CHOICES {
        let (group, field) = key.split_once('.').unwrap();
        let v = &mut merged[group][field];
        let takes_labels = LABEL_SETTINGS.contains(key);
        if let Some(l) = labels_in(v).filter(|_| takes_labels) {
            *v = Value::String(l.iter().map(|l| format!("@{l}")).collect::<Vec<_>>().join(", "));
            continue;
        }
        // `on`/`off` read as booleans; keep them as words where words are expected.
        let b = v.as_bool().or_else(|| match v.as_str() {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        });
        if let Some(b) = b {
            let w = if b { "on" } else { "off" };
            if allowed.contains(&w) {
                *v = Value::String(w.into());
            }
        }
        // Whole numbers are words too (`open-fifth: 5`).
        let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()));
        if let Some(n) = n.filter(|n| n.fract() == 0.0 && allowed.contains(&format!("{}", *n as i64).as_str())) {
            *v = Value::String(format!("{}", n as i64));
        }
        let ok = v.as_str().map_or(false, |s| allowed.contains(&s));
        if !ok {
            let shown = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
            let labels = if takes_labels { ", or part labels such as `(@guitar, @piano)`" } else { "" };
            problems.push(format!("unknown value `{shown}` for `{key}` (expected {}{labels})", allowed.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ")));
            *v = defaults[group][field].clone();
        }
    }
}

/// Reset colour settings that are not colours to `auto`, with a warning.
fn check_colors(merged: &mut Value, problems: &mut Vec<String>) {
    let Some(groups) = merged.as_object_mut() else { return };
    for (g, settings) in groups.iter_mut() {
        let Some(v) = settings.get_mut("color") else { continue };
        let shown = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
        if !crate::color::is_unset(&shown) && crate::color::parse(&shown).is_none() {
            problems.push(format!("unknown colour `{shown}` for `{g}.color` (expected {})", crate::color::EXPECTED));
            *v = Value::String("auto".into());
        }
    }
}

impl Style {
    /// The SVG colour of a colour setting's value, `None` for `auto`.
    pub fn color(value: &str) -> Option<String> {
        if crate::color::is_unset(value) { None } else { crate::color::parse(value) }
    }
}

fn unknown_key_message(k: &str, known: &[String]) -> String {
    let best = known.iter().min_by_key(|c| edit_distance(c, k)).filter(|c| edit_distance(c, k) <= 4);
    match best {
        Some(b) => format!("unknown style setting `{k}` (did you mean `{b}`?)"),
        None => format!("unknown style setting `{k}` (see the style reference for all settings)"),
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let v = (prev[j] + (ca != *cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1);
            cur.push(v);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Flatten nested objects into dotted kebab-case keys (one level of groups).
pub(crate) fn flatten(obj: &Map<String, Value>) -> Vec<(String, Value)> {
    let mut out = vec![];
    for (k, v) in obj {
        let k = k.replace('_', "-");
        match v {
            // Nested to any depth: `{"engraving": {"beams": {"thickness": 0.6}}}`.
            Value::Object(inner) => {
                for (ik, iv) in flatten(inner) {
                    out.push((format!("{k}.{ik}"), iv));
                }
            }
            _ => out.push((k, v.clone())),
        }
    }
    out
}

/// `engraving.beams.thickness` → `beams.thickness`: a key written under its
/// kind, as `#set engraving(beams: (thickness: 0.6))` writes it. A problem if
/// the kind is not the setting's.
fn strip_category(k: String, problems: &mut Vec<String>) -> String {
    let mut parts = k.splitn(2, '.');
    let (Some(first), Some(rest)) = (parts.next(), parts.next()) else { return k };
    let Some(cat) = Category::from_name(first) else { return k };
    if !rest.contains('.') {
        return k;
    }
    let c = category(rest);
    if c != cat {
        let a = |c: Category| if c == Category::Engraving { "an" } else { "a" };
        problems.push(format!("`{rest}` is {} {} setting, not {} {} one; using it anyway (write `{}.{rest}`)", a(c), c.name(), a(cat), cat.name(), c.name()));
    }
    rest.to_string()
}

/// Convert a value written loosely (bare words, numbers as strings, lengths)
/// to the type of the current default.
/// A distance in staff spaces of `staff_space_mm`: a bare number is in staff
/// spaces, one with a unit is a length. `None` for `auto`.
fn spaces(v: &str, staff_space_mm: f64) -> Option<f64> {
    let v = v.trim();
    v.parse::<f64>().ok().or_else(|| parse_length_mm(v).map(|mm| mm / staff_space_mm))
}

/// A setting's value as written, a list (`(4, 4, 3)`) without its parentheses.
fn shown_list(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().trim_start_matches('(').trim_end_matches(')').trim().trim_end_matches(',').to_string(),
        Value::Array(a) => a.iter().map(shown_list).collect::<Vec<_>>().join(", "),
        v => v.to_string(),
    }
}

fn coerce(v: Value, current: &Value) -> Value {
    // A whole number for an integer setting: `#set bar-numbers(interval: 10)`
    // reads `10` as a float.
    let whole = |f: f64| (f.fract() == 0.0 && f >= 0.0).then(|| Value::from(f as u64));
    match (current, &v) {
        (Value::Number(c), Value::Number(n)) if c.is_u64() => n.as_f64().and_then(whole).unwrap_or(v),
        (Value::Number(c), Value::String(s)) if c.is_u64() => s.trim().parse::<f64>().ok().and_then(whole).unwrap_or(v),
        (Value::Number(_), Value::String(s)) => s.trim().parse::<f64>().map(Value::from).unwrap_or(v),
        (Value::Bool(_), Value::String(s)) => match s.as_str() {
            "true" | "on" | "yes" => Value::Bool(true),
            "false" | "off" | "no" => Value::Bool(false),
            _ => v,
        },
        (Value::String(_), Value::Number(n)) => Value::String(n.to_string()),
        (Value::String(_), Value::Bool(b)) => Value::String(b.to_string()),
        (Value::Array(_), Value::String(s)) => {
            Value::Array(s.split(',').map(|x| Value::String(x.trim().to_string())).filter(|x| x != "").collect())
        }
        _ => v,
    }
}

/// An `auto` margin of a page that fits the music.
pub const SNIPPET_MARGIN_MM: f64 = 4.0;

/// The same at the top or bottom, where a header or footer is printed in it.
pub const SNIPPET_MARGIN_WITH_TEXT_MM: f64 = 10.0;
/// How wide the `blank` template's staves are on a page without a width.
pub const BLANK_WIDTH_MM: f64 = 170.0;

/// Parse a length (`15mm`, `1.5cm`, `0.75in`, `12pt`, bare number = mm) into mm.
/// Returns `None` for `auto` or unparsable input.
pub fn parse_length_mm(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s == "auto" || s == "none" {
        return None;
    }
    let units = [("mm", 1.0), ("cm", 10.0), ("in", 25.4), ("pt", 25.4 / 72.0)];
    for (u, f) in units {
        if let Some(n) = s.strip_suffix(u) {
            return n.trim().parse::<f64>().ok().map(|v| v * f);
        }
    }
    s.parse::<f64>().ok()
}

/// Known paper sizes in mm (width × height, portrait). Names follow Typst.
pub const PAPERS: &[(&str, f64, f64)] = &[
    ("a0", 841.0, 1189.0),
    ("a1", 594.0, 841.0),
    ("a2", 420.0, 594.0),
    ("a3", 297.0, 420.0),
    ("a4", 210.0, 297.0),
    ("a5", 148.0, 210.0),
    ("a6", 105.0, 148.0),
    ("iso-b3", 353.0, 500.0),
    ("iso-b4", 250.0, 353.0),
    ("iso-b5", 176.0, 250.0),
    ("jis-b4", 257.0, 364.0),
    ("jis-b5", 182.0, 257.0),
    ("us-letter", 215.9, 279.4),
    ("us-legal", 215.9, 355.6),
    ("us-tabloid", 279.4, 431.8),
    ("us-executive", 184.15, 266.7),
    ("us-statement", 139.7, 215.9),
    ("us-business-card", 88.9, 50.8),
    ("presentation-16-9", 297.0, 167.0625),
    ("presentation-4-3", 280.0, 210.0),
    ("concert", 228.6, 304.8),
    ("part", 241.3, 317.5),
    // Tablet screens: the visible display at its true size (pixels ÷ ppi), so
    // a page fills the screen edge to edge with staves at their real size.
    ("ipad-mini", 115.9, 176.6),
    ("ipad", 157.8, 227.1),
    ("ipad-pro-11", 160.5, 232.8),
    ("ipad-pro-13", 198.6, 264.8),
    ("galaxy-tab-s", 148.3, 237.3),
    ("galaxy-tab-s-ultra", 196.4, 314.6),
    ("surface-pro", 182.7, 274.0),
    ("remarkable", 157.8, 210.4),
    ("remarkable-pro", 179.7, 239.6),
    ("kindle-scribe", 157.5, 210.0),
];

/// The short aliases `paper_alias` knows, for completion and the docs.
pub const PAPER_ALIASES: &[&str] = &[
    "letter", "legal", "tabloid", "ledger", "executive", "statement", "b3", "b4", "b5", "9x12", "9.5x12.5",
    "ipad-air", "ipad-air-11", "ipad-air-13", "ipad-pro-12.9", "remarkable-2", "remarkable-paper-pro",
];

/// Short aliases for paper names.
pub fn paper_alias(name: &str) -> &str {
    match name {
        "letter" => "us-letter",
        "legal" => "us-legal",
        "tabloid" | "ledger" => "us-tabloid",
        "executive" => "us-executive",
        "statement" => "us-statement",
        "b3" => "iso-b3",
        "b4" => "iso-b4",
        "b5" => "iso-b5",
        "9x12" => "concert",
        "9.5x12.5" => "part",
        "ipad-air" | "ipad-air-11" => "ipad",
        "ipad-air-13" | "ipad-pro-12.9" => "ipad-pro-13",
        "remarkable-2" => "remarkable",
        "remarkable-paper-pro" => "remarkable-pro",
        other => other,
    }
}

/// Size of a paper name or a custom `W x H` size, in mm (`None` = auto).
pub fn paper_size_mm(spec: &str) -> Option<(Option<f64>, Option<f64>)> {
    let spec = spec.trim().to_ascii_lowercase();
    if spec == "auto" {
        return Some((None, None));
    }
    let name = paper_alias(&spec);
    if let Some((_, w, h)) = PAPERS.iter().find(|p| p.0 == name) {
        return Some((Some(*w), Some(*h)));
    }
    let (a, b) = spec.split_once(['x', '×', '*'])?;
    let dim = |t: &str| -> Option<Option<f64>> {
        let t = t.trim();
        if t == "auto" { Some(None) } else { parse_length_mm(t).map(Some) }
    };
    Some((dim(a)?, dim(b)?))
}

/// Conventional rastral size (staff space in mm) for a score with `staves` staves.
pub fn auto_staff_space(staves: usize) -> f64 {
    match staves {
        0..=4 => 1.75,
        5..=8 => 1.5,
        9..=14 => 1.25,
        _ => 1.1,
    }
}

#[cfg(test)]
mod category_tests {
    use super::*;

    #[test]
    fn every_group_and_override_names_a_real_setting() {
        let keys = Style::keys();
        for (g, _) in CATEGORY_OF_GROUP {
            assert!(keys.iter().any(|k| k.starts_with(&format!("{g}."))), "no group `{g}`");
        }
        for g in Style::docs() {
            assert!(CATEGORY_OF_GROUP.iter().any(|(x, _)| *x == g.key), "group `{}` has no category", g.key);
        }
        for (k, _) in CATEGORY_OF_KEY {
            assert!(keys.contains(&k.to_string()), "no setting `{k}`");
        }
        assert_eq!(category("beams.thickness"), Category::Engraving);
        assert_eq!(category("beams.auto"), Category::Notation);
        assert_eq!(category("page.size"), Category::Layout);
    }

    #[test]
    fn host_overrides_under_their_kind() {
        let (st, p) = Style::resolve(&[&serde_json::json!({"engraving": {"beams": {"thickness": 0.9}}, "layout.page.size": "a5", "notation.slurs.clearance": 2})]);
        assert_eq!(st.beams.thickness, 0.9);
        assert_eq!(st.page.size, "a5");
        assert_eq!(st.slurs.clearance, 2.0);
        assert_eq!(p, vec!["`slurs.clearance` is an engraving setting, not a notation one; using it anyway (write `engraving.slurs.clearance`)".to_string()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn layers_and_coercion() {
        let a = json!({"beams.thickness": "0.6", "bar-numbers": {"show": "interval", "interval": 4}});
        let b = json!({"beams": {"thickness": 0.7}, "condense.enabled": "on"});
        let (st, problems) = Style::resolve(&[&a, &b]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(st.beams.thickness, 0.7);
        assert_eq!(st.bar_numbers.show, "interval");
        assert_eq!(st.bar_numbers.interval, 4);
        assert!(st.condense.enabled);
    }

    #[test]
    fn unknown_keys_suggest() {
        let a = json!({"beams.thicknes": 1});
        let (_, problems) = Style::resolve(&[&a]);
        assert!(problems[0].contains("beams.thickness"), "{problems:?}");
    }

    #[test]
    fn choices_checked() {
        let a = json!({"accidentals.duration": "modernist", "cautionary.next-bar": "parens"});
        let (st, problems) = Style::resolve(&[&a]);
        assert_eq!(st.accidentals.duration, "modernist");
        assert_eq!(st.cautionary.next_bar, "show");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("parentheses"), "{problems:?}");
        // Every choice names a real setting whose default is allowed.
        let d = serde_json::to_value(Style::default()).unwrap();
        for (key, allowed) in CHOICES {
            let (g, f) = key.split_once('.').unwrap();
            assert!(allowed.contains(&d[g][f].as_str().unwrap()), "{key}");
        }
    }

    #[test]
    fn margins_follow_the_page_size() {
        let m = |v: Value| {
            let (st, problems) = Style::resolve(&[&v]);
            assert!(problems.is_empty(), "{problems:?}");
            st.margins_mm()
        };
        let paper = (15.0, 15.0, 18.0, 15.0);
        assert_eq!(m(json!({"page.size": "a4"})), paper);
        assert_eq!(m(json!({"page.size": "a5"})), paper);
        // One free dimension is still a page of paper, or a scroll of it.
        assert_eq!(m(json!({"page.size": "a4", "page.height": "auto"})), paper);
        assert_eq!(m(json!({"page.size": "180mm x auto"})), paper);
        // A width and a height are a paper size of their own.
        assert_eq!(m(json!({"page.width": "9in", "page.height": "12in"})), paper);
        let snippet = (4.0, 4.0, 4.0, 4.0);
        assert_eq!(m(json!({})), snippet);
        assert_eq!(m(json!({"page.size": "auto"})), snippet);
        assert_eq!(m(json!({"page.size": "auto", "page.width": "120mm"})), snippet);
        assert_eq!(m(json!({"page.width": "auto", "page.height": "auto"})), snippet);
        // A margin that is set stays, side by side with automatic ones.
        assert_eq!(m(json!({"page.size": "auto", "page.margin-left": "15mm", "page.margin-top": "0"})), (0.0, 4.0, 4.0, 15.0));
    }

    #[test]
    fn papers() {
        assert_eq!(paper_size_mm("letter"), Some((Some(215.9), Some(279.4))));
        assert_eq!(paper_size_mm("auto"), Some((None, None)));
        assert_eq!(paper_size_mm("iPad-Pro-12.9"), Some((Some(198.6), Some(264.8))));
        assert_eq!(paper_size_mm("ipad-air"), paper_size_mm("ipad"));
        for a in PAPER_ALIASES {
            assert_ne!(paper_alias(a), *a, "`{a}` is not an alias");
            assert!(PAPERS.iter().any(|p| p.0 == paper_alias(a)), "`{a}` names no paper");
        }
        assert_eq!(paper_size_mm("180mm x auto"), Some((Some(180.0), None)));
        let w = paper_size_mm("9in x 12in").unwrap().0.unwrap();
        assert!((w - 228.6).abs() < 1e-9);
    }

    #[test]
    fn every_setting_documented() {
        for g in Style::docs() {
            for s in g.settings {
                assert!(!s.doc.is_empty(), "{} lacks documentation", s.key);
            }
        }
    }
}
