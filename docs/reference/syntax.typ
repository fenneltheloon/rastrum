#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Syntax summary")

= File structure
<file-structure>
Everything that structures a file is a command, written as in Typst:
`#name(arguments)[content]`. Arguments are positional or `name: value`;
the content in square brackets is text (header fields) or music and other
commands (blocks).

````text
// comment
#key(d, major)                                  score-wide key
#meter(3/4)                                     score-wide meter
#tempo(4=120, parens: true)[Allegro]            tempo mark
#transpose(concert)                             concert-pitch score
#set info(title: [Sonata], composer: "…")       header fields
#set page(paper: "a5", margin: 15mm)            paper (default: fits the music) and margins
#set text(size: 9pt)                            set rule: settings for every text
#show tempo: set text(weight: "regular")        show-set rule: one element's text
#show "pizz.": smallcaps                        show rule: how text is shown
#show @oboe: none                               hide a part: no staff, still cued
#set beams(thickness: 0.6)                      set rule: a style group's settings
#let name = [ music ]                           variable
#include "path"                                  another file
#global[ s1*4 #key(a, major) #mark ]            score-wide changes over time
#part(label, name: "Full name", short: "Short")[   label: instrument id + optional number
  music                                         single staff, single voice
  #lyrics(verse: "1.")[ syl- la- bles ]         one verse, labelled "1."
  #dynamics(place: above)[ s2 s2-< | s1-f ]     marks where no note starts; beside
                                                #staff blocks: centred between them
  #figured-bass[ <6>2 <6 4>2 ]                  figures below the staff, as #chords
                                                and #numerals write their symbols
  #staff[ #voices[ … ][ … ] ]                   several staves / voices
  #divisi(mode: auto, solo: 1)[ … ][ … ]        the section splits (chords, voices or staves)
  #ossia(place: above)[ … ]                     an alternative passage on a small staff
]
#movement(handle, title: "Full name")[          one movement: what the top level holds
  #part(cello)[ #include "parts/cello/2.ras" ]  its players; anyone else is tacet
]
```typst                                        a block of Typst, typeset where it is written;
#let soft(it) = text(gray, it)                  its definitions can be used in all the
= Notes                                         score's markup and rules
```
#set score(page: (…), info: (…), …)             full-score settings
#set part(page: (…), info: (…), …)              settings for every part score
#show score: it => { show …; it }               show rules for the full score
#show part: it => { show …; it }                show rules for every part score
#set part(@horn1, …)                            settings for one part score
#set part(@oboe, @horn1, …)                     only these parts get part scores
#set lead-sheet(layout: (melody: @voice), …)    settings for the lead sheet; also `#show lead-sheet: …`
````

= Structural commands
<structural-commands>
The blocks have an entry each in the reference: see
#cross-link("/reference/structure/parts.typ")[Parts, staves and voices],
#cross-link("/reference/structure/files.typ")[Files, variables and rules] and
#cross-link("/reference/structure/movements.typ")[Movements], or the list of
#cross-link("/reference/commands.typ")[all commands].

= Music
<music>
Each line is explained in full on the page it links to, or in the guide.

== Pitch and accidentals
<pitch-and-accidentals>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`c d e f g a b`],
  [pitches, following the key signature (`f` is F♯ in D major)],
  [`s` `f` `ss` `ff` `sss` `fff` `n`],
  [sharp, flat, double, triple, natural, in place of the key's: `fs`, `bf`, `css`. Also `#` `b` `x` `bb`: `f#`, `bb`, `cx`, see #cross-link("/guide/pitch.typ")[Pitch]],
  [`!` `?`],
  [forced accidental, cautionary accidental],
  [`'` `,`],
  [octave up, down (from the closest octave)],
)

== Durations, rests and spacers
<durations-rests-and-spacers>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`1 2 4 8 16 32 64 128` `0`],
  [durations (`0` \= breve)],
  [`.`],
  [dot],
  [`a4 8`],
  [a duration on its own: the last note, chord or rest again (a quarter A, then an eighth A)],
  [`r` `R` `s` `S`],
  [rest, full-bar rest, spacer, full-bar spacer],
  [`*n`],
  [multiply a rest or spacer: `R*8`, `s1*4`, `S*4`],
  [`#dynamics[ 2 2-< | *4 ]`],
  [in a dynamics, chords or global line a duration on its own is a spacer (`2` is `s2`) and `*n` alone is `n` bars of spacer; a mark without `-` `^` `_` stands on its own there and goes after the spacer before it (`#global[ s1 "attacca" ]`), see #cross-link("/guide/notes.typ", reference: <spacers>)[Spacers]],
)

== Chords and noteheads
<chords-and-noteheads>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`<c e g>4`],
  [chord],
  [`#notehead(x)[c4]` `<c #notehead(diamond)[g']>` `#notehead(slash)[ … ]`],
  [a note's notehead shape or colour, one chord pitch's, a passage's, see #cross-link("/guide/noteheads.typ")[Noteheads]],
  [`#set noteheads(shape-notes: four)` `#set notes(color: blue)`],
  [how notes look, also in music to the end of the block: shape, shape notes, names in heads, colour],
  [`#note(stem: up)[ c4 d ]` `#set note(stem: down)`],
  [stem direction (`up`, `down` or `auto`) of some notes, or from here on, see #cross-link("/guide/adjusting.typ", reference: <stem-direction>)[stem direction]],
)

== Slurs, ties, beams and tuplets
<slurs-ties-beams-and-tuplets>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`~` / `<c e~ g>`],
  [tie / tie one note of a chord; `#tie(…)` in either place takes options, see #cross-link("/guide/slurs.typ", reference: <ties>)[Ties]],
  [`(` `)` / `(@n` `)@n`],
  [slur / named slur],
  [`[` `]`],
  [manual beam],
  [`#tuplet(3)[ … ]` `#tuplet(5:4)[ … ]`],
  [tuplets: one for each 3 (or 5) notes of the music],
  [`#tuplet(3, unit: 8)[ … ]`],
  [tuplets that count eighths],
)

== Articulations and commands
<articulations-and-commands>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`*` `_` `>` `^`],
  [staccato, tenuto, accent, marcato],
  [`name`, `#name(args)`, `#name[content]`, `#name(args)[content]`],
  [commands: bare when given no arguments or content, as symbols in Typst math; separated from notes and other commands by whitespace (`c4 fermata mark`), see #cross-link("/reference/commands.typ")[Commands]],
)

== Dynamics and bowings
<dynamics-and-bowings>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`c4-p` `c4-f` `c4-sfz`],
  [dynamic, attached to its note with `-`],
  [`c4-<` `c4->` `c4-!` / `c4-<@n` `c4-!@n`],
  [hairpins / named hairpins],
  [`c4-p<` `c4-mf>` / `c4-!f` / `c4-!f>` / `c4-f-<`],
  [a dynamic that starts a hairpin / a hairpin that ends on a dynamic / one that ends on a dynamic where the next starts / several marks],
  [`c4-"più"f` `c4-p"dolce"` / `c4-p#[*dolce*]`],
  [text that touches a dynamic, in front of it or behind it / as Typst markup, see #cross-link("/guide/dynamics.typ", reference: <text-beside-a-dynamic>)[Text beside a dynamic]],
  [`#dynamic(parentheses: true)[p]` `#dynamic(dashed)[<]`],
  [a dynamic or hairpin with options, see #cross-link("/guide/dynamics.typ", reference: <a-dynamic-with-options>)[A dynamic with options]],
  [`#dynamic(along: (25%: "poco", 75%: "molto"))[<]`],
  [text along a hairpin, `#cresc`, `#line`, `#slur`, `#slide`, `#volta` or anything else that runs over several notes, by its place; also `before:` and `after:`, see #cross-link("/guide/dynamics.typ", reference: <text-on-a-hairpin>)[Text on a hairpin]],
  [`c4-d` `c4-u` / `c4*-d` `c4-u-p`],
  [down-bow, up-bow; after any articulations, before or after a dynamic, see #cross-link("/guide/articulations.typ", reference: <bowings>)[Bowings]],
)

== Chord symbols, numerals and figures
<chord-symbols-numerals-and-figures>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`#chords[ Cmaj7 s2 F s2 ]`],
  [chord symbols on spacers: beside a staff in music (`place: above` / `below`), or system-wide at the top level, see #cross-link("/guide/chord-symbols.typ")[Chord symbols]],
  [`#numerals[ I 2 V6/5 2 | vi|G: ii 1 ]` / `c4 #numeral[V7]`],
  [Roman numerals on spacers, beside a staff or system-wide / one on the note before it, see #cross-link("/guide/roman-numerals.typ")[Roman numerals]],
  [`#figured-bass[ <6>2 <6 4>2 | <- 3>1 ]` / `c4 #figures[6 4]`],
  [figured bass on spacers, beside a staff or system-wide, `-` holding a figure with a line / figures on the note before them, see #cross-link("/guide/figured-bass.typ")[Figured bass]],
)

== Fingering and strings
<fingering-and-strings>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`c4-3` `c4^3` `c4_3`],
  [fingering, placed by the instrument / above / below; its meaning depends on the instrument, see #cross-link("/guide/fingering.typ")[Fingering]],
  [`c1-4-3` `c1-43`],
  [finger substitution on a held note],
  [`c4-x2` `<c g'>4-1x4`],
  [an extension of the hand to the finger (bowed strings), see #cross-link("/guide/fingering.typ", reference: <bowed-strings>)[Bowed strings]],
  [`c4-4b` `c4-4d` `c4-4d''` `c4-6bo` `c4-4bs`],
  [harmonica: hole 4 blown, drawn, drawn with two bends, an overblow, with the slide in, see #cross-link("/guide/fingering.typ", reference: <harmonica>)[Harmonica]],
  [`c4-M` `c4-m` `c4-7` `c4-dim` `c4-c3`],
  [accordion, left hand: a chord button, or finger 3 on the counter-bass row, see #cross-link("/guide/fingering.typ", reference: <accordion>)[Accordion]],
  [`c4-/1` `<c e>4-/1/2`],
  [the finger with the line of a shift or guide finger before it, see #cross-link("/guide/fingering.typ", reference: <shifts>)[Shifts and guide fingers]],
  [`<c-1 e-3 g-5>4` `<c e g>4-135`],
  [fingering on each chord note / after the chord, lowest first],
  [`c4-13` `c4-t1`],
  [valve combination, thumb valve (valved brass)],
  [`c4-t`],
  [thumb (thumb position on cello and double bass)],
  [`e4+i` `e4+2`],
  [right-hand finger (fretted instruments)],
  [`x8-R` `x-L`],
  [sticking],
  [`c4^t` `c4_h`],
  [organ pedal toe (right foot, above) and heel (left foot, below)],
  [`c4-#finger[♭4]`],
  [fingering as text],
  [`#set fingering(kind: keyboard)`],
  [read the fingerings from here on as another kind of instrument's, see #cross-link("/guide/fingering.typ", reference: <fingering-kind>)[Another instrument's fingering]],
  [`c4-#fingering-diagram` `c4-#fingering-diagram("T 123 G# | 12- Eb")`],
  [woodwind fingering diagram: the note's basic fingering, or left hand, `|`, right hand, see #cross-link("/guide/fingering.typ", reference: <woodwinds>)[Woodwinds]],
)

== Lines and hands
<lines-and-hands>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`#line(dashed, end: arrow)[ … ]` / `c4 #line@n … e4 #endline@n` / `<c e g> #vline`],
  [a line over the music / a line from note to note, named to overlap / a vertical line beside a chord, see #cross-link("/guide/lines.typ")[Lines]],
  [`#let pressure = line.with(zigzag)` `#pressure[ … ]`],
  [a line type of your own, also of `vline`, `cresc` and `dim`, see #cross-link("/guide/lines.typ", reference: <line-types-of-your-own>)[Line types of your own]],
  [`#line(glyph: "wiggleSawtooth")` `#line(dash: (1, 0.3))` `#line(spread: "…")` `#line(repeat: "…")`],
  [a line of a music glyph or a dash pattern; words spread over it, or a text repeated along it],
  [`#extension(d)` `#extension(auto)`],
  [a double bass's extension: set to a note, or its changes placed in the rests, see #cross-link("/guide/fingering.typ", reference: <double-bass-extension>)[Double bass extension]],
  [`rh` `lh` `#position(3)` `#sul(g)[ … ]` `#barre(5)[ … ]`],
  [hand marks (`#rh(notes: 2)` for part of a chord), positions, string and barré lines],
)

== Text
<text>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`c4^"dolce"` `c4_"pizz."` `c4-"text"`],
  [staff text above, below, placed automatically, attached to the note (system text in `#global[ … ]`); Typst markup, see #cross-link("/guide/text.typ")[Staff and system text]],
  [#raw("c4^```typst _dolce_```")],
  [the same as `c4^#markup[_dolce_]`, see #cross-link("/guide/typst-blocks.typ")[Typst in a score]],
  [`#markup(options)[text]`],
  [text with options: `placement`, `system`, `align`, `size` and Typst `text()` arguments],
  [`c4^#markup[#p]` / `c4^#markup[#glyph("stringsMuteOn")]`],
  [a dynamic / a sign of the music font in text, see #cross-link("/guide/text.typ", reference: <glyphs-of-the-music-font>)[Glyphs of the music font]],
  [`:|#markup[_Da Capo_]` `|.^"Fine"` `||_"text"`],
  [text attached to a barline, where it ends, see #cross-link("/guide/text.typ", reference: <text-at-a-barline>)[Text at a barline]],
)

== Variables, cues and versions
<variables-cues-and-versions>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`#name`],
  [insert a variable],
  [`#cue(@oboe)[R*2]`],
  [cue another part over this part's rests, see #cross-link("/guide/cues.typ")[Cues]],
  [`#only(in: parts)[break]`],
  [commands for part scores (or `in: score`) only],
)

== Fretted instruments
<fretted-instruments>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`2v4` `2v4 8` `xv5`],
  [tab note: fret 2 on string 4; as an eighth note; a dead note (fretted instruments, see #cross-link("/guide/tablature.typ")[Tablature])],
  [`c4v3` `cv3`],
  [play the note on string 3 (fretted), or print the string (bowed strings)],
  [`#tab[ … ]`],
  [a group of tab notes],
  [`#tab(show: tab)` `#tuning(preset: drop-d)` `#capo(fret: 2)` `#position(fret: 5)`],
  [staves, tuning, capo and hand position of a fretted part],
  [`#tuning(preset: solo)` `#tuning(strings: "E1+C1 A1 D2 G2")`],
  [the strings of a violin, viola, cello or double bass, see #cross-link("/guide/scordatura.typ")[String tunings and scordatura]],
  [`c4 #slide d` `#slide(out: down)` `#gliss(wavy)` `#vibrato` `#let-ring`],
  [slide to the next note or away from the note, glissando, vibrato, open ties; `#vibrato[ … ]` and `#let-ring[ … ]` go over a passage],
  [`g4 #bend a` `#bend(1/2)` `#prebend(1)` `#palm-mute[ … ]` `#harmonic[c''4 g]` `#harmonic(artificial)[a]`],
  [string bends, palm muting and harmonics, see #cross-link("/guide/tablature.typ", reference: <playing-techniques>)[Playing techniques]],
)

== Harp and organ
<harp-and-organ>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`#pedals("d cs b | e f g a")` `#pedals("fs")` `#pedals(auto)`],
  [harp pedals: a full setting (diagram), a change (note names), or worked out from the music, see #cross-link("/guide/harp-and-organ.typ")[Harp and organ]],
  [`#levers("fs4")` `#levers("fs")` `#levers(auto)`],
  [a lever harp's levers: one string (a diamond), every string of a letter (a name), or worked out from the music],
  [`c4 #salzedo(thunder)` `r4 #salzedo(damp-both)`],
  [Salzedo's harp signs],
  [`#registration(sw: "…", gt: "…", ped: "…")` `#manual(gt)` `#stops(add: "…", off: "…")`],
  [organ registration, manual and stop changes, at the next note],
  [`#stop-jamb(sw: "+Oboe 8', Mixture", couplers: "+Sw/Gt")`],
  [a picture of the organ's drawknobs at the next note; `+` marks those drawn],
  [`#drawbars("88 8000 000")`],
  [a drawbar organ setting, as a diagram],
)

== Bars and repeats
<bars-and-repeats>
#table(
  columns: 2,
  table.header([Syntax], [Meaning]),
  [`attacca`, `#attacca[attacca subito]`],
  [go straight on to the next #cross-link("/guide/movements.typ", reference: <attacca>)[movement]],
  [`|` `||` `|.` `|:` `:|` `:|:` `|!`],
  [barlines; `|` checks the bar, the others can stand inside one, see #cross-link("/guide/bars.typ", reference: <barlines-inside-a-bar>)[Bars]],
  [`#bar-length(5/4)` `#meter(none)` `#cadenza[ … ]`],
  [a bar of another length, free meter, music out of the meter, see #cross-link("/guide/free-meter.typ")[Free meter]],
  [`bar-repeat` `#bar-repeat(4)` `#bar-repeat(times: 3)`],
  [repeat the last bar, the last 4 bars (any number), the last bar three times, see #cross-link("/guide/repeats.typ", reference: <bar-repeats>)[Repeats]],
  [`#count[ … ]` `#count(2, from: 2)[ … ]`],
  [number the bars of the music, printing (4) (8) above the staff, see #cross-link("/guide/repeats.typ", reference: <counting-the-repeats>)[Repeats]],
  [`/` `/4` `#slashes` `#slashes(2)`],
  [rhythm slash: to the next beat, a quarter; slashes to the end of the bar, through two bars],
)

