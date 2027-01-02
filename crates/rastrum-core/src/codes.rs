//! Every diagnostic code, with a title and an explanation, as rustc's error
//! index. `rastrum explain E0006` prints one; the documentation lists them all
//! (`{{#rastrum error-codes}}`).
//!
//! Each explanation shows the problem in its first `rastrum` example and the
//! fix in its last; a test checks that the first produces the code and the
//! last does not.

/// A diagnostic code with its explanation (Markdown).
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Code {
    pub code: &'static str,
    pub title: &'static str,
    pub explanation: &'static str,
}

macro_rules! codes {
    ($($id:ident, $title:literal, $explanation:literal;)*) => {
        $(pub const $id: &str = stringify!($id);)*
        /// Every code, in order.
        pub static CODES: &[Code] = &[$(Code { code: stringify!($id), title: $title, explanation: $explanation },)*];
    };
}

/// The explanation of a code, if it exists (case-insensitive: `e0006` works).
pub fn explain(code: &str) -> Option<&'static Code> {
    CODES.iter().find(|c| c.code.eq_ignore_ascii_case(code.trim()))
}

codes! {
E0001, "unclosed delimiter", r##"A bracket, string, comment or block was opened and the file ended before it
was closed. The error points at the end of the file and marks where the
unclosed thing opens.

```rastrum,fail
#part(violin)[ c4 d e f
```

Close it:

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
E0002, "unexpected token", r##"The parser found something it cannot read at this point: a stray character, a
word that is neither a note nor a command, or something that is not a pitch
inside a chord.

```rastrum,fail
#part(violin)[ c4 d e f $ ]
```

Remove it, or write what was meant:

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
E0003, "missing or extra space", r##"Notes, commands and text are separate words, except for what attaches to a
note: articulations, dynamics with `-`, and text with `^`, `_` or `-`. A
command glued to its note, or text set apart from its note, is an error.

```rastrum,fail
#part(violin)[ c4#fermata d e f ]
```

Put a space between a note and a command:

```rastrum
#part(violin)[ c4 #fermata d e f ]
```
"##;
E0004, "old syntax", r##"Rastrum's syntax follows Typst: commands are written with `#`, and their
content goes in brackets. Spellings from earlier versions of Rastrum, or from
LilyPond (`\p`, `title "…"`, `part <violin> { … }`), are reported with the
current form.

```rastrum,fail
#part(violin)[ c4\p d e f ]
```

Dynamics attach to their note with `-`:

```rastrum
#part(violin)[ c4-p d e f ]
```
"##;
E0005, "content goes in square brackets", r##"Music and text are content, and content goes in square brackets, as in Typst:
`#part(violin)[ … ]`, `#let motif = [ … ]`, `#mark[B]`. Curly braces do not
group music, and parentheses hold only options.

```rastrum,fail
#part(violin)[ c4 d #mark("B") e f ]
```

Write the text as content:

```rastrum
#part(violin)[ c4 d #mark[B] e f ]
```
"##;
E0006, "unknown command or variable", r##"A name after `#` is neither a command nor a variable defined with `#let`
before it. When a command or variable with a similar name exists, the error
suggests it.

```rastrum,fail
#part(violin)[ c4 #stacato d e f ]
```

Correct the spelling:

```rastrum
#part(violin)[ c4 #staccato d e f ]
```

A command that was renamed has its new name in the error: the time signature
was `#time(3/4)` up to Rastrum 0.2 and is `#meter(3/4)` now. The editors can put
it in, and `rastrum migrate` changes a whole project that is pinned to the older
version.

A stem's direction was `#stem(up)` or `#stemup` and is `#note(stem: up)[c4]` now,
or `#set note(stem: up)` from there on.

Variables must be defined before they are used:

```rastrum
#let motif = [ c8 d e f ]
#part(violin)[ #motif g2 ]
```
"##;
E0007, "command in the wrong place", r##"Some commands work only in music (`#fermata`, `#clef`), some only at the top
level of a file (`#transpose`), and blocks such as `#staff[ … ]` only inside a
part. Music and music commands at the top level make a sketch staff, but only
in a file with no `#part` blocks: next to parts they belong to none of them.

```rastrum,fail
#fermata
#part(violin)[ c4 d e f ]
```

```rastrum,fail
#clef(bass)
#part(cello)[ c,4 d e f ]
```

Put it where it applies:

```rastrum
#part(violin)[ c4 d e f #fermata ]
```
"##;
E0008, "invalid arguments", r##"A command was given an option it does not have, a value it does not accept,
or too many arguments. `rastrum commands <name>` lists a command's options.

```rastrum,fail
#part(violin)[ #clef(bas) c4 d e f ]
```

```rastrum
#part(violin)[ #clef(bass) c4 d e f ]
```
"##;
E0009, "invalid duration", r##"A duration is a note value: 1 (whole), 2, 4, 8, 16, 32, 64 or 128, or 0 for a
breve, followed by any dots.

```rastrum,fail
#part(violin)[ c3 d e f ]
```

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
E0010, "dynamic or hairpin not attached", r##"Dynamics and hairpins attach to the note they start on with `-`: `c4-p`,
`c4-<`, and a hairpin ends on a note with `-!` (or on a dynamic, `-!f`). The
same `-` also attaches a bowing, `c4-d` (down-bow) or `c4-u` (up-bow); any
other word after it is this error.

```rastrum,fail
#part(violin)[ c4 p d e f ]
```

```rastrum
#part(violin)[ c4-p d e f ]
```

In a dynamics line, which holds only spacers, a dynamic or hairpin may stand on
its own: it goes where it is written, `#dynamics[ p 2 < 2 | f ]`.
"##;
E0101, "cannot include file", r##"`#include "path"` could not read the file. Paths are relative to the file
that includes them. In Typst, pass `loader: path => read(path)` so the
package can read included files.

```rastrum,fail
#part(violin)[ #include "missing.ras" ]
```

Check the path, or put the music in the file:

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
E0102, "include cycle", r##"A file includes itself, directly or through other files. The note shows the
chain of includes.

```text
// score.ras
#include "score.ras"
```

Include each file once, from the file that uses it.
"##;
E0103, "invalid variable definition", r##"A variable is defined with `#let name = [ … ]`. Its name cannot be a built-in
command, and inside a movement it cannot reuse a variable of the whole work.

```rastrum,fail
#let fermata = [ c4 d ]
#part(violin)[ #fermata ]
```

Choose another name:

```rastrum
#let opening = [ c4 d ]
#part(violin)[ #opening ]
```
"##;
E0104, "malformed part", r##"A part is `#part(label)[ … ]`: a label, optional `name:` and `short:`, and
its music in brackets.

```rastrum,fail
#part[ c4 d e f ]
```

Give it a label:

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
E0105, "movement structure", r##"A work with `#movement` blocks keeps its parts and `#global[ … ]` inside the
movements, and movements do not nest.

```rastrum,fail
#movement(one)[ #part(violin)[ c1 ] ]
#part(cello)[ c1 ]
```

```rastrum
#movement(one)[ #part(violin)[ c1 ] #part(cello)[ c1 ] ]
```
"##;
E0106, "staves, voices and dynamics lines", r##"Staves do not nest; the voices of a staff are written together with
`#voices[ … ][ … ]`; a dynamics line holds spacers, not notes. A dynamics line
may stand in a part beside its staves, but a chords line goes inside a staff.

```rastrum,fail
#part(piano)[ #staff[ c1 ] #staff[ #voices[ e2 f ][ c2 d ] #dynamics[ c1 ] ] ]
```

```rastrum
#part(piano)[ #staff[ c1 ] #staff[ #voices[ e2 f ][ c2 d ] #dynamics[ s1-p ] ] ]
```
"##;
E0107, "duplicate label", r##"Every part has its own label, and a movement's handle cannot be the same as
another movement's or a part's.

```rastrum,fail
#part(violin)[ c1 ]
#part(violin)[ e1 ]
```

Number them:

```rastrum
#part(violin1)[ c1 ]
#part(violin2)[ e1 ]
```
"##;
E0108, "unknown part", r##"A reference `@label` (in `#cue`, `#set part(@label, …)`, `#show @label: none` or a `--part` option) names no
part. The error suggests a label with a similar spelling.

```rastrum,fail
#part(oboe)[ c1 | d1 ]
#part(horn)[ #cue(@obo)[ R1 ] e1 ]
```

```rastrum
#part(oboe)[ c1 | d1 ]
#part(horn)[ #cue(@oboe)[ R1 ] e1 ]
```
"##;
E0109, "unknown movement", r##"A movement selected by handle or number (the `--movement` option, or
`movements:` in Typst) does not exist. The note lists the movements.
"##;
E0110, "header command, style block or output block", r##"Header fields and style settings are set rules, as in Typst. `#title[…]`,
`#composer[…]` and the other header commands are written `#set info(…)`, and
a `#style[ … ]` block becomes one set rule for each group of settings. The
blocks `#score[ … ]` and `#parts[ … ]` are written `#set score(…)` and `#set part(…)`,
and their show rules `#show score: …` and `#show part: …`. The error shows the rules to write.

```rastrum,fail
#title[Sonatina]
#style[ beams.thickness: 0.6; page.size: a5 ]
#part(violin)[ c8 d e f ]
```

```rastrum
#set info(title: [Sonatina])
#set beams(thickness: 0.6)
#set page(paper: "a5")
#part(violin)[ c8 d e f ]
```
"##;
E0111, "invalid cue", r##"A cue names the part to cue with `@` and covers music in brackets. A part
cannot cue itself, and in a work it can only cue a part that plays in the same
movement.

```rastrum,fail
#part(oboe)[ c1 | d1 ]
#part(horn)[ #cue(@horn)[ R1 ] e1 ]
```

```rastrum
#part(oboe)[ c1 | d1 ]
#part(horn)[ #cue(@oboe)[ R1 ] e1 ]
```
"##;
E0112, "invalid `#only`", r##"`#only(in: score)[ … ]` and `#only(in: parts)[ … ]` hold commands that apply
to one output. They cannot hold notes or rests, which would make the score and
the parts different lengths.

```rastrum,fail
#part(violin)[ c4 d #only(in: parts)[ e f ] ]
```

```rastrum
#part(violin)[ c4 d #only(in: parts)[ #break ] e f ]
```
"##;
E0114, "invalid instrument change", r##"A player changes instrument with `#instrument-change(id)`, written in their
music. (`#set instrument(id)`, the old spelling, is an error: in a rule,
`instrument` is the header field.) The id must be a built-in instrument. Where
it has other staves than the instrument before, the part's staves are its
staves from there on, so a staff it does not have must be empty (spacers) while
it is played. A change to an instrument with another number of staves, or
between drums and pitches, is written in the first voice of the part's first
staff.

```rastrum,fail
#part(piano)[
  #staff[ c'1 | #instrument-change(flute) g1 ]
  #staff[ c1 | e1 ]
]
```

Here the flute has one staff, but there is music on the second:

```rastrum
#part(piano)[
  #staff[ c'1 | #instrument-change(flute) g1 ]
  #staff[ c1 | S ]
]
```
"##;
E0115, "unknown element in a rule", r##"A set or show rule names the element it applies to. Set rules name a text
element (`tempo`, `markup`, `mark`, `title`, …), a style group (`beams`,
`slurs`, …), `page` or `info`. Show rules select a text element, a string or
regex in text, or a Typst element in text such as `strong`. Elements the
engraver draws (beams, noteheads, dynamics) take set rules only. A text element
can be narrowed by its fields, `#show lyrics.where(verse: 2): …`: the message
lists the fields that it has.

```rastrum,fail
#show tempp: set text(weight: "regular")
#part(flute)[ #tempo[Allegro] c''1 ]
```

```rastrum
#show tempo: set text(weight: "regular")
#part(flute)[ #tempo[Allegro] c''1 ]
```
"##;
E0116, "invalid setting in a set rule", r##"A set rule gives settings by name. `#set text(…)` takes Typst's `text()`
arguments (`size`, `weight`, `style`, `font`, `fill`, …). Other text elements
take only their engraving settings: as in Typst, their text is styled with a
show-set rule, `#show title: set text(weight: "regular")`. Style groups take
their style settings; `info` takes the header fields. Engraving settings, `page` and `info` apply to the whole score, so they
cannot be set in music, where a rule applies only to what follows it.

```rastrum,fail
#part(flute)[ c''1 | #set mark(enclosure: circle) #mark d1 ]
```

```rastrum
#set mark(enclosure: circle)
#part(flute)[ c''1 | #mark d1 ]
```

```rastrum,fail
#set title(weight: "regular")
#part(flute)[ c''1 ]
```

```rastrum
#show title: set text(weight: "regular")
#part(flute)[ c''1 ]
```
"##;
E0117, "chord symbols, numerals or figures out of place", r##"Chord symbols are written in a `#chords[ … ]` line, on spacers that keep time
beside the music, as dynamics are in a `#dynamics[ … ]` line, and need no
quotes there. A quoted string in ordinary music is an error, and so is a note
or rest in a chords line. A
system-wide chords line, at the top level, has no `place`: the style setting
`chords.system` chooses its staves.

```rastrum,fail
#part(violin)[ "C" c2 "G7" d2 | "C" e1 ]
```

Move the symbols into a chords line:

```rastrum
#part(violin)[ #chords[ C s2 G7 s2 | C s1 ] c2 d2 | e1 ]
```

`#numerals[ … ]` and `#figured-bass[ … ]` lines work the same way. What is
written in one without quotes must be a Roman numeral (`V7`, `ii6/5`) or figures
in angle brackets (`<6 4>`); quote other text to print it as it is, as in
`#numerals[ "T" s1 ]`. A single one goes on its note: `c4 #numeral[V7]`,
`c4 #figures[6 4]`.
"##;
E0118, "every part is hidden", r##"`#show @label: none` hides a part from an output while keeping its music
for cues. A score whose every part is hidden has nothing to engrave: keep the
rule for the parts that are only there to be cued.

```rastrum,fail
#part(oboe)[ c''1 | d''1 ]
#show @oboe: none
```

```rastrum
#part(oboe)[ c''1 | d''1 ]
#set layout(template: "parts")
#part(horn)[ #cue(@oboe)[ R1 ] e1 ]
#show @oboe: none
```
"##;
E0119, "bare duration with nothing to repeat", r##"A duration on its own repeats the last note, chord or rest of the voice with
the new length: `a4 8` is a quarter A and an eighth A, `r4 8` a quarter rest
and an eighth rest. At the start of a voice there is nothing to repeat.

```rastrum,fail
#part(violin)[ 4 a8 b ]
```

Write the pitch of the first note:

```rastrum
#part(violin)[ a4 8 b ]
```

In a dynamics, chords or global line, where everything is a spacer, a duration
on its own is a spacer and needs nothing before it: `#dynamics[ 2 2-< | 1-f ]`.
"##;
E0201, "tablature", r##"Tab notes (`3v5`: fret 3 on string 5) and the commands `#tuning`, `#capo`
and `#tab` need a fretted instrument with that string. `#tuning` also takes
bowed strings; its presets are those of the instrument, and only a double bass
has an extension (`E1+C1`).

```rastrum,fail
#part(guitar)[ 3v9 ]
```

```rastrum
#part(guitar)[ 3v5 ]
```
"##;
E0202, "zero tuplet ratio", r##"A tuplet's ratio must not be zero.

```rastrum,fail
#part(violin)[ #tuplet(0)[ c8 d e ] f4 ]
```

```rastrum
#part(violin)[ #tuplet(3)[ c8 d e ] f4 ]
```
"##;
E0203, "invalid text", r##"Text above or below a note needs some text, and its prefix (`^` above, `_`
below) and a `placement:` option must agree.

```rastrum,fail
#part(violin)[ c4^"" d e f ]
```

```rastrum
#part(violin)[ c4^"dolce" d e f ]
```
"##;
E0204, "error in Typst markup", r##"Text in brackets (staff and system text, header fields) is Typst markup, and
`text()` arguments, show rules and `typst` blocks are Typst code, which Typst evaluates when the
score is typeset. A mistake in it (an unknown variable such as `#foo`, an
unclosed `*`) is reported where it is written in the `.ras` file, with Typst's
message.

```text
#part(violin)[ c4^#markup[*dolce] d e f ]
```

Close the strong emphasis: `#markup[*dolce*]`. Plain text in quotes,
`c4^"dolce"`, is not markup.
"##;
E0205, "invalid harp pedals or levers", r##"`#pedals` takes the harp's pedals spelled like notes: a letter and `#`, `b`
or `n` (or nothing, for natural). All seven make a full setting; fewer make a
change. Each pedal can be given once, and a harp pedal is only flat, natural
or sharp.

```rastrum,fail
#part(harp)[ #pedals("d css b | e f g a") c1 ]
```

```rastrum
#part(harp)[ #pedals("d cs b | e f g a") c1 ]
```

`#levers` takes the strings of a lever harp in the same spelling, with an
octave for a single string:

```rastrum
#part(lever-harp)[ #levers("fs4") fs'1 ]
```
"##;
E0206, "invalid organ mark", r##"`#manual` and `#stops(division: …)` take a division (`gt`, `sw`, `ch`,
`pos`, `solo`, `bomb`, `echo`, `ped`), `#registration` needs at least one
division, `#stop-jamb` the stops of one, `#stops` needs stops to add or take off (or text in brackets), and
`#drawbars` takes nine digits from 0 to 8 (two for the pedal).

```rastrum,fail
#part(organ)[ #drawbars("88 8000 009") c1 ]
```

```rastrum
#part(organ)[ #drawbars("88 8000 008") c1 ]
```
"##;
E0207, "fingering does not fit", r##"A fingering written after a chord gives one finger per note, lowest note
first, so it needs as many fingers as the chord has notes. A substitution (a
change of finger on a held note, `4-3`) inside a chord is written on its own
pitch, and the line of a shift (`-/1`) goes before its first finger only. Organ pedal marks (`t` toe, `h` heel) need a side: `^` above the note for
the right foot, `_` below it for the left. A woodwind diagram names each hole
and key once, with one `|` between the hands, and only holes that the
instrument has. Without a text it is the note's basic fingering, which a note
out of the instrument's usual range does not have.

```rastrum,fail
#part(piano)[ <c e g>4-13 ]
```

```rastrum
#part(piano)[ <c e g>4-135 <c-4-3 e g>2 ]
```

```rastrum,fail
#part(oboe)[ c1-#fingering-diagram("1234") ]
```

```rastrum
#part(oboe)[ c1-#fingering-diagram("123 | 1") ]
```
"##;
E0999, "internal error", r##"Something went wrong inside Rastrum itself. Please report it with the score
that caused it.
"##;
W0001, "unknown instrument", r##"A part without `instrument:` takes its instrument from its label: `violin1` is
a violin, `horn` a horn. A label that names no built-in instrument gets a
treble-clef staff; the warning suggests a similar instrument, or naming the
instrument with `instrument:` (`#part(reed1, instrument: clarinet)`).
`rastrum instruments` lists them.

```rastrum
#part(vilin)[ c4 d e f ]
```

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
W0002, "style setting", r##"A style setting is unknown or has a value it does not accept; the default is
used. `rastrum style` lists every setting. (In a set rule, an unknown setting
is an error, E0116.)

It is also given for a page setting that needs paper (`flipped`, `binding`,
`blank-pages`) when no paper size is set and the page is sized to fit the music.

```rastrum
#set accidentals(duration: baroque)
#part(violin)[ c8 d e f ]
```

```rastrum
#set accidentals(duration: modernist)
#part(violin)[ c8 d e f ]
```
"##;
W0003, "bar check failed", r##"A `|` in the music is a bar check: it must fall on a barline. When the
durations before it do not fill the bar, the warning points at the `|`.

Any other barline (`||`, `:|`, `|:`, `|!`) may be written inside a bar, and is
drawn there without ending it. A barline at the end of the music ends the last
bar early; that gives this warning too, unless the short bar makes up a whole
one with a pickup, or with the beats around a repeat inside a bar. Where a bar
is meant to have another length, say so with `#bar-length`.

```rastrum
#meter(4/4)
#part(violin)[ c4 d e | f1 ]
```

```rastrum
#meter(4/4)
#part(violin)[ c4 d e f | g1 ]
```
"##;
W0004, "note out of range", r##"A note is outside the usual range of the part's instrument.

```rastrum
#part(flute)[ c,,4 d e f ]
```

```rastrum
#part(flute)[ c'4 d e f ]
```
"##;
W0005, "unmatched slur, hairpin or line", r##"A slur is never closed, a hairpin or a line is never ended, or an end
(`)`, `-!`, `#endline`) has no open slur, hairpin or line to close. A line
that is never ended runs to the end of its music.

```rastrum
#part(violin)[ c4( d e f ]
```

```rastrum
#part(violin)[ c4( d e f) ]
```
"##;
W0006, "command has no effect here", r##"The command is ignored where it is: a clef at the top level, `#transpose`
inside a part, `#partial` or `#bar-length` in the middle of a bar, `#meter` in a
cadenza, `#tab` on an instrument without strings, a page setting inside
a movement, a chord symbol, numeral or figures with no spacer before the next.

```rastrum
#part(violin)[ #tab(show: tab) c4 d e f ]
```

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
W0007, "nothing to show", r##"An empty chord, a part with no music, or a cue that covers no music.

```rastrum
#part(violin)[ c4 <> d e ]
```

```rastrum
#part(violin)[ c4 <c e> d e ]
```
"##;
W0008, "not playable on the fingerboard", r##"A fret is past the end of the fingerboard, or a note cannot be played with
the tuning and capo together with the rest of its chord, or with the other
voice's notes that start with it. The tab shows `?`.

The same warning marks a note that needs the string another voice is still
holding, and so cuts the held note off. Shorten the held note, or choose
another string for one of them (`c4v3`).

```rastrum
#part(guitar)[ 30v1 ]
```

```rastrum
#part(guitar)[ 12v1 ]
```
"##;
W0009, "label in only one movement", r##"A part label that appears in only one movement and is close to another
label is probably misspelled, so the player would get two part scores.
"##;
W0010, "cue shows nothing", r##"The cued part has no music, no such staff or voice, or plays nothing during
the cue, or the cue overlaps the one before it.
"##;
W0011, "harp pedals cannot play this note", r##"Each harp string is a note name, and its pedal makes it flat, natural or
sharp. A written note needs its letter's pedal in its position: C♮ needs the
C pedal natural, and B♯ needs the B pedal sharp. Change the pedal before the
note with `#pedals`, or spell the note the way the pedals already play it.

```rastrum
#part(harp)[ #pedals("d cs b | e f g a") c'4 d e f ]
```

```rastrum
#part(harp)[ #pedals("d cs b | e f g a") cs'4 d e f ]
```
"##;
W0012, "awkward pedal change", r##"A harpist changes one pedal per foot at a time. A change that moves two
pedals of the same foot at once (D, C and B are the left foot's; E, F, G and A
the right foot's) is hard to play, and a change with no time before the note
that needs it (with `pedals.auto-changes`) cannot be made.

```rastrum
#part(harp)[ #pedals("d c b | e f g a") c'2 d | #pedals("cs ds") cs2 ds ]
```

```rastrum
#part(harp)[ #pedals("d c b | e f g a") c'2 d | #pedals("cs fs") cs2 fs ]
```
"##;
W0013, "unusual fingering", r##"A fingering that the instrument does not use: a finger above 5 on a keyboard,
above 4 on a bowed string or a harp, a thumb on violin, right-hand fingers on
an instrument that is not plucked, a shift line (`c4-/1`) on an instrument
without strings, an extension (`c4-x2`) on one that is not bowed, a harmonica's hole
(`c4-4b`) or an accordion's chord button (`c4-m`) on another instrument, a key in a fingering diagram that the
instrument does not have in that hand. It is printed as written. Where the part
is fingered as another kind of instrument, say so with
`#set fingering(kind: …)`, for the score or in the part's music.

```rastrum
#part(piano)[ c4-6 ]
```

```rastrum
#part(piano)[ c4-5 ]
```
"##;
W0014, "bare note probably meant as a natural", r##"Note names follow the key signature: in D major `f` is F♯, and `fn` is F♮.
A bar that writes one note both without an accidental and with the key's own
accidental (`f` and `fs` in D major) is probably from a file written when note
names were absolute, where the bare `f` meant F♮. Write `fn` for a natural, or
leave out the redundant accidental. `rastrum migrate` converts a whole file.

```rastrum
#key(d, major)
#part(violin)[ d4 fs e f | d1 ]
```

```rastrum
#key(d, major)
#part(violin)[ d4 f e fn | d1 ]
```
"##;
W0015, "pitch written with absolute accidentals", r##"Given only by `rastrum migrate`, which reads a file the old way (a note
without an accidental is natural, whatever the key) and rewrites each note so
that it means the same now that note names follow the key signature: in D
major an old `f` becomes `fn`, an old `fs` becomes `f`, and an old `fn`, which
always printed its natural sign, becomes `fn!` or `f!`.
"##;
W0016, "music font", r##"The score asks for a music font that the host could not find, or the font
it found lacks glyphs or its SMuFL metadata. Music is then drawn in Bravura,
or the missing glyphs are.

```rastrum
#set music(font: "No Such Font")
#part(violin)[ c4 d e f ]
```

Point rastrum at the font with `--font-path`, a `[fonts] paths` entry in
`rastrum.toml`, or the font file's path; in Typst, pass it with the
`music-font:` argument. Or use Bravura:

```rastrum
#part(violin)[ c4 d e f ]
```
"##;
W0017, "bar repeat out of place", r##"A bar repeat (`#bar-repeat`) stands for whole bars, so it starts at a
barline, and it repeats the bars just before it, so that many bars of music
must come before it. One in the middle of a bar is moved to the next barline;
one with too little music before it is drawn, but repeats nothing.

```rastrum
#part(guitar)[ c4 d e f | g2 #bar-repeat(2) ]
```

Start it at a barline, after as many bars as it repeats:

```rastrum
#part(guitar)[ c4 d e f | g1 | #bar-repeat(2) ]
```
"##;
W0018, "more syllables than notes", r##"A verse of lyrics has syllables left over after the last note that can take
one. Each syllable goes under the next note that starts a syllable: notes under
a slur after its first note, and notes continued by a tie, take none. The
syllables left over are not drawn.

Here the slur makes the second and third notes one melisma, so `a` has no note
left:

```rastrum
#part(soprano)[ c4( d e) f | #lyrics[ Glo- ri- a ] ]
```

Take the slur off, or give the melisma to a single syllable:

```rastrum
#part(soprano)[ c4( d) e f | #lyrics[ Glo- ri- a ] ]
```
"##;
W0019, "hidden part in a full score", r##"`#show @label: none` keeps a part's music for cues and leaves out its staff.
A full score leaves cues out, because every part normally has its own staff
there, so a part hidden from it shows nowhere: the cues of it are not drawn,
and its players' staves show only their rests.

The warning is given when a full score is engraved with a part hidden from
every output. Here the file has no template, so it engraves as a full score:

```rastrum
#part(bass-guitar)[ d8 8 8 8 8 8 8 8 ]
#part(drums)[ #cue(@bass-guitar)[ R ] ]
#show @bass-guitar: none
```

In a project, a score or part score of some of the players is a layout in
`rastrum.toml` (`[layouts.drums]` with `parts = ["drums"]`), and needs no rule
to hide the others: its cues read them all the same. Otherwise, pick what the
file is for:

- A part score that only cues the bass: `#set layout(template: "parts")`.
  `rastrum parts` and `--part drums` engrave part scores too, whatever the
  template.
- A full score without the bass's staff, and part scores that show it:
  `#show score: it => { show @bass-guitar: none; it }`.
- Part scores without the bass, and a full score that shows it:
  `#show part: it => { show @bass-guitar: none; it }`.
- Cues in the full score as well: `#set cues(in-score: on)`.

```rastrum
#set layout(template: "parts")
#part(bass-guitar)[ d8 8 8 8 8 8 8 8 ]
#part(drums)[ #cue(@bass-guitar)[ R ] ]
#show @bass-guitar: none
```
"##;
W0020, "note inside a cue", r##"A cue's brackets hold the part's own music for the span the cue covers,
usually rests: the cued notes are drawn over them, in the cued part's clef, and
the part's own clef returns after the brackets. A note of the part's own inside
the brackets is drawn under the cue and in the cue's clef, which is rarely
what was meant.

Here the drums come back in the second bar, still inside the cue:

```rastrum,part=drums
#part(bass-guitar)[ d8 8 8 8 8 8 8 8 ]
#part(drums)[ #cue(@bass-guitar)[ R | bd1 ] ]
```

Close the brackets where the part comes back in:

```rastrum,part=drums
#part(bass-guitar)[ d8 8 8 8 8 8 8 8 ]
#part(drums)[ #cue(@bass-guitar)[ R ] | bd1 ]
```
"##;
W0021, "divisi cannot be notated as asked", r##"A `#divisi` asks for a notation its music does not allow, or its divisions
do not line up, and Rastrum notates it another way:

- `mode: chords` needs every division to have the same rhythm, one note at a
  time, with the lines not crossing, and no solo division (a chord cannot show
  that one of its notes is a solo). Otherwise the divisi is drawn as voices or
  on separate staves.
- every division should last as long as the first; a shorter one is padded
  with rests.
- divisi splits a one-staff part. In a part with several staves, such as a
  piano, its divisions are drawn as voices.
- a divisi inside another divisi, or inside a further voice of `#voices`, is
  drawn as voices.
- every division is a solo, leaving nobody to play the section's line.

Here the lines have different rhythms, so they cannot be chords:

```rastrum
#part(violin1)[ #divisi(mode: chords)[ c'4 d e f ][ a2 b ] ]
```

Leave the choice to Rastrum, or ask for voices:

```rastrum
#part(violin1)[ #divisi(mode: voices)[ c'4 d e f ][ a2 b ] ]
```
"##;
W0022, "system break inside a bar", r##"`#break` written inside a bar divides the bar between two systems (Gould,
*Behind Bars*, p. 489–90). The bar should be divided between whole beats, so
that the player can still count it, and it cannot be divided inside a tuplet
or a bar repeat: there the break goes to the next barline instead.

Here the break falls on the second eighth of the beat:

```rastrum
#part(flute)[ c4 d8 #break e8 f4 g ]
```

Break on a beat:

```rastrum
#part(flute)[ c4 d8 e8 #break f4 g ]
```
"##;
W0023, "no music yet", r##"The score has settings, or nothing at all, but no part, so there is nothing to
draw. This is how every new file starts. The preview shows examples to start
from until there is music; the other commands write the title, if there is one,
on an otherwise empty page.

```rastrum
#set info(title: [Study])
#meter(3/4)
```

Write a part:

```rastrum
#set info(title: [Study])
#meter(3/4)
#part(flute)[ c4 d e | f2. ]
```
"##;
W0024, "playing technique without its note", r##"A playing technique (`#slide`, `#bend`, `#harmonic`, `#vibrato`, …) goes after
a note, not a rest, and a slide or bend with no more said leads to the note
right after it. A string bends only up from the fret it is held at, so a bend
cannot go to a lower note unless the string is bent already.

Here a rest follows the slide:

```rastrum
#part(guitar)[ c4 #slide r d2 ]
```

Slide to a note, or away from one:

```rastrum
#part(guitar)[ c4 #slide d e #slide(out: down) r ]
```
"##;
W0025, "tuplet of rests", r##"A `#tuplet` has a tuplet in it with no notes, only rests. Its number and bracket
would tell the player nothing, so the rests it lasts are shown without them: a
full-bar rest where it fills a bar, and otherwise rests on the beats.

Here three half-note rests in the time of two fill the bar:

```rastrum
#part(flute)[ c4 d e f | #tuplet(3)[ r2 r r ] | g1 ]
```

Write the rest itself:

```rastrum
#part(flute)[ c4 d e f | R | g1 ]
```

To show tuplets of rests as they are written, without this warning, set
`tuplets.rests`:

```rastrum
#set tuplets(rests: written)
#part(flute)[ c4 d e f | #tuplet(3)[ r2 r r ] | g1 ]
```
"##;
W0026, "harp levers cannot play this note", r##"Each string of a lever harp has a lever of its own, which raises that string
by a semitone. With the usual tuning in E♭ major (`levers.tuning`), an F
string plays F♮ with its lever down and F♯ with it up. A written note needs its string's lever in
the right position, octave by octave: change it before the note with `#levers`.

```rastrum
#part(lever-harp)[ #levers("c d e f g a b") c'4 d e fs ]
```

```rastrum
#part(lever-harp)[ #levers("c d e fs g a b") c'4 d e fs ]
```

A note that no lever gives (D♭ on a string tuned to D♮) needs another spelling
or another tuning.
"##;
W0027, "note below the extension's setting", r##"The part sets the double bass's extension with `#extension`, and a note after it
is lower than the note the string is set to. Set it lower before the passage,
or let `#extension(auto)` place the changes in the rests.

```rastrum
#part(double-bass)[ #extension(d) d,2 c ]
```

```rastrum
#part(double-bass)[ #extension(auto) d,2 r | c1 ]
```
"##;
W0028, "harmonic cannot be played", r##"The strings of the instrument in hand have no way to play this harmonic. A
string sounds a harmonic only when it is touched at a node, a place that
divides its length into equal parts: 12 semitones above the open string or the
stopped note for the octave, 7 for the twelfth, 5 for the second octave, 4 or 9
for the major third above that. Rastrum also checks that the note asked for is
on an open string (`natural`), that some string can be stopped at the lower
note, and that the hand can reach from there to the place it touches.

There is no node eleven semitones up:

```rastrum
#part(violin)[ #harmonic(touch: 11)[a'1] ]
```

Write the note that sounds, and Rastrum finds how to play it:

```rastrum
#part(violin)[ #harmonic[a''1] ]
```

How far a hand reaches differs from player to player. The check goes by what is
feasible on each instrument; `#set techniques(hand-reach: comfortable)` allows
only what most hands do with ease, and `hand-reach: 110mm` is the reach of one
player. `#set techniques(check-harmonics: off)` turns the check off.
"##;
W0029, "first note placed from the instrument's clef", r##"Given only by `rastrum migrate`, which reads a file the old way (the first note
of a staff is the one nearest the middle line of the instrument's own clef) and
writes the octave marks with which it stays the same note now that a `#clef` at
the start of the staff counts: in a cello part that starts with
`#clef(treble)`, an old `c` becomes `c,,`, and an old `c''` becomes `c`.
"##;
I0001, "long score without a page size", r##"Unless a page size is set, the page fits the music, which is one long system.
That suits a snippet, but a whole score (more than 16 bars with no system break)
becomes a page too wide to read or print. Nothing is wrong with the
score: this is information, not a warning.

```rastrum
#let phrase = [ c4 d e f | g f e d | e d c b | c1 | ]
#part(violin)[ #phrase #phrase #phrase #phrase #phrase ]
```

(The documentation breaks this example to fit its own page.)

Name a paper size, or a width for one tall page (`#set page(width: 180mm)`):

```rastrum
#set page(paper: "a5")
#let phrase = [ c4 d e f | g f e d | e d c b | c1 | ]
#part(violin)[ #phrase #phrase #phrase #phrase #phrase ]
```

If one long system is what you want, `#set page(paper: "auto")` says so and
the message goes away, as it does with `--paper auto` on the command line.
"##;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `rastrum` examples of an explanation: (fence info, body).
    fn examples(md: &str) -> Vec<(String, String)> {
        let mut out = vec![];
        let mut lines = md.lines();
        while let Some(l) = lines.next() {
            if let Some(info) = l.strip_prefix("```") {
                let body: Vec<&str> = lines.by_ref().take_while(|l| !l.starts_with("```")).collect();
                if info.starts_with("rastrum") {
                    out.push((info.to_string(), body.join("\n")));
                }
            }
        }
        out
    }

    fn codes_of(src: &str) -> Vec<&'static str> {
        let diags = match crate::engrave(src, &crate::Options::default()) {
            Ok(o) => o.diagnostics,
            Err(d) => d,
        };
        diags.iter().map(|d| d.code).collect()
    }

    #[test]
    fn examples_show_their_code() {
        for c in CODES {
            let ex = examples(c.explanation);
            if ex.is_empty() {
                continue;
            }
            let (info, first) = &ex[0];
            let got = codes_of(first);
            assert!(got.contains(&c.code), "{}: first example gives {got:?}\n{first}", c.code);
            assert_eq!(info.contains("fail"), c.code.starts_with('E'), "{}: errors are marked `fail`, warnings are not", c.code);
            if ex.len() > 1 {
                let last = &ex[ex.len() - 1].1;
                let got = codes_of(last);
                assert!(!got.contains(&c.code), "{}: the fixed example still gives it\n{last}", c.code);
            }
        }
    }

    /// Every diagnostic that the documentation's examples produce has a code.
    #[test]
    fn every_diagnostic_has_a_code() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "typ") && !p.ends_with("book.typ") && !p.components().any(|c| c.as_os_str() == "templates") {
                    out.push(p);
                }
            }
        }
        let mut files = vec![];
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs"), &mut files);
        // A page's examples: ```rastrum blocks, alone or in `#example(…)`.
        let page_examples = |typ: &str| -> Vec<String> {
            let mut out = vec![];
            let mut lines = typ.lines();
            while let Some(l) = lines.next() {
                let t = l.trim_start();
                if t.starts_with("```rastrum") || (t.starts_with("#example(") && t.contains("```rastrum")) {
                    let body: Vec<&str> = lines.by_ref().take_while(|l| !l.trim_start().starts_with("```")).collect();
                    out.push(body.join("\n"));
                }
            }
            out
        };
        let mut sources: Vec<String> = files.iter().flat_map(|f| page_examples(&std::fs::read_to_string(f).unwrap())).collect();
        sources.extend(CODES.iter().flat_map(|c| examples(c.explanation).into_iter().map(|(_, b)| b)));
        assert!(sources.len() > 50);
        for src in sources {
            let diags = match crate::engrave(&src, &crate::Options::default()) {
                Ok(o) => o.diagnostics,
                Err(d) => d,
            };
            for d in diags {
                assert!(!d.code.is_empty(), "no code: {d}\n{src}");
            }
        }
    }

    /// Engraving, checking and the editors' analysis all report a score
    /// without music, once.
    #[test]
    fn no_music_is_reported_everywhere() {
        let count = |d: &[crate::Diagnostic]| d.iter().filter(|d| d.code == W0023).count();
        let opts = crate::Options::default();
        for (src, n) in [("", 1), ("#set info(title: [Study])", 1), ("#movement(one)[ ]", 1), (crate::STARTER_PART, 0), ("#part(flute)[ ]", 0), ("#set layout(template: \"blank\")", 0)] {
            assert_eq!(count(&crate::engrave(src, &opts).unwrap().diagnostics), n, "engrave: {src}");
            assert_eq!(count(&crate::check(src)), n, "check: {src}");
            assert_eq!(count(&crate::analysis::analyze(src, &crate::source::no_loader, &opts).diagnostics), n, "analyze: {src}");
        }
    }

    /// A long score without a page size is reported everywhere, once, as
    /// information; one that chose its page, or is short, is not.
    #[test]
    fn a_long_score_without_a_page_size_is_reported() {
        let opts = crate::Options::default();
        let part = |n: usize, extra: &str| format!("#part(flute)[ {} {extra} c1 |. ]", "c4 d e f | ".repeat(n - 1));
        let work = format!("#movement(a)[ {0} ]\n#movement(b)[ {0} ]", part(20, ""));
        let count = |d: &[crate::Diagnostic]| {
            assert!(d.iter().all(|d| d.code != I0001 || d.severity == crate::Severity::Info));
            d.iter().filter(|d| d.code == I0001).count()
        };
        let set = |s: &str| format!("{s}\n{}", part(40, ""));
        for (src, n) in [
            (part(16, ""), 0),
            (part(17, ""), 1),
            (format!("#part(flute)[ {0} #break {0} c1 |. ]", "c4 d e f | ".repeat(12)), 0),
            (work, 1),
            (set("#set page(margin: 5mm)"), 1),
            (set("#set page(paper: \"a4\")"), 0),
            (set("#set page(paper: \"auto\")"), 0),
            (set("#set page(width: 180mm)"), 0),
            (set("#set page(auto-width: 150mm)"), 0),
            (set("#set score(page: (paper: \"a4\"))"), 0),
            (set("#set part(page: (paper: \"a4\"))"), 1),
            (set("#set layout(bars-per-system: 4)"), 0),
            (set("#set layout(template: \"lead-sheet\")"), 0),
            (set("#set layout(template: \"blank\")"), 0),
        ] {
            assert_eq!(count(&crate::engrave(&src, &opts).unwrap().diagnostics), n, "engrave: {src}");
            assert_eq!(count(&crate::check(&src)), n, "check: {src}");
            assert_eq!(count(&crate::analysis::analyze(&src, &crate::source::no_loader, &opts).diagnostics), n, "analyze: {src}");
        }
        // The host's own page counts too, and so does a width to fit into.
        let long = part(40, "");
        for o in [crate::Options { style: serde_json::json!({ "page.size": "auto" }), ..Default::default() }, crate::Options { line_width_mm: Some(150.0), ..Default::default() }] {
            assert_eq!(count(&crate::engrave(&long, &o).unwrap().diagnostics), 0);
        }
        // The fix it suggests is one.
        let out = crate::engrave(&long, &opts).unwrap();
        let s = &out.diagnostics[0].suggestions[0];
        assert_eq!(count(&crate::check(&format!("{}{long}", s.replacement))), 0);
        // Not counted as a warning.
        let drawn = out.diagnostics[0].render(&crate::diagnostic::MapFiles { main_name: "score.ras", main: &long, files: &Default::default() }, false);
        assert!(drawn.starts_with("info[I0001]"), "{drawn}");
    }

    #[test]
    fn codes_are_unique_and_explained() {
        for (i, c) in CODES.iter().enumerate() {
            assert!(CODES[..i].iter().all(|o| o.code != c.code));
            assert!(!c.explanation.trim().is_empty());
        }
        assert_eq!(explain("e0006").map(|c| c.code), Some("E0006"));
    }
}
