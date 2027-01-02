#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Staff and system text")

Text written against the music comes in two kinds:

- #strong[Staff text] belongs to one staff: #emph[dolce], #emph[pizz.], #emph[sul tasto].
- #strong[System text] belongs to the whole system: #emph[Fine], #emph[D.C. al Coda],
  #emph[rit.]. It is printed once, above the top staff of each system (or below
  the bottom one), and in every part score.

Text comes out exactly as written: upright and regular, in the score's text
font. Rastrum adds no italics or bold of its own. As in Typst, a quoted string
is plain text, and formatting is Typst markup inside `#markup[…]`.

= The shorthand
<the-shorthand>
Write the text in quotes right after its note, with a prefix that says where
it goes. Like an attached dynamic (`c4-f`), it touches the note, with no space:

#table(
  columns: 2,
  table.header([Write], [Placement]),
  [`c4^"dolce"`],
  [above],
  [`c4_"pizz."`],
  [below],
  [`c4-"cantabile"`],
  [automatic],
)

```rastrum
#part(violin)[ c4^"dolce" d e_"pizz." f | g-"cantabile" a b c | d1^"molto espressivo" ]
```

The quoted text is printed as it is: `c4^"*a*"` prints the stars. In quotes,
`\"` is a quote mark and `\\` a backslash.

#strong[Automatic] placement puts staff text above the staff, except in the lower
voice of a staff with two or more voices, whose text goes below. System text
goes above.

A note can carry several texts, with articulations before them and attached
dynamics before or after: `c4^"dolce"_"pizz."`, `c4>^"marc."`,
`c4-p^"dolce"`. Texts at the same note stack outwards
in the order they are written. A text clears only the music under it, so it
sits close to the staff where the music is low, however high the notes are
elsewhere in the system. A text that would run into an earlier one moves out
past it, so long texts on nearby notes don't collide.

The prefixes differ from the articulation shorthands by what follows them: a
`^` or `_` is text only before a quote or `#markup`. So `c4^` is a marcato,
`c4_` a tenuto, `c4^"…"` and `c4_"…"` are text, and `c4^^"…"` is a marcato
with text above. Text separated from its note (`c4 ^"dolce"`) is an error
that shows the attached spelling.

= Staff text or system text
<staff-text-or-system-text>
Where the text is written decides its kind:

- In a part (`#part[ … ]`, `#staff[ … ]`, `#voices[ … ][ … ]`) it is #strong[staff text].
- In `#global[ … ]`, the timeline shared by every part, it is #strong[system text].
  Move through time there with spacers. Text attached to a spacer with `-`,
  `^` or `_` is at its start (`1^"Allegro"`); text on its own goes where it
  is written, after the spacer before it, so `*2 "a tempo"` passes over two
  bars and then marks the third. See #cross-link("/guide/notes.typ", reference: <spacers>)[Spacers]:

```rastrum
#global[ 1^"Allegro con brio" 1_"rit." *1 "a tempo" ]
#part(violin)[ c4 d e f | g a b c | d e f g | a1 ]
#part(cello)[ c,4 d e f | g a b c | d e f g | a1 ]
```

System text is set in `text.tempo-size`, staff text in
`text.expression-size`. `system: true` turns a `#markup` in a part into
system text, placed at its note.

= Text at a barline
<text-at-a-barline>
Text written right after a barline is attached to the barline, not to a note.
This is the place for #emph[Fine], #emph[Da Capo] and other directions at the
end of a section:

```rastrum
#part(double-bass)[
  #key(D)
  d4 e f d | g, a d2 ||_"Fine" a'4 b a g |
  <d, a' d>2. r4 :|#markup[_Bourrée I\ Da Capo_]
]
```

Each form of text works: `:|^"Fine"` above the staff, `:|_"Fine"` below it,
`:|-"Fine"` and `:|#markup[…]` where automatic placement puts it. A space
before `#markup` makes no difference, and a barline can carry several texts.
The text can follow any barline: `|`, `||`, `|.`, `|!`, `|:`, `:|`, `:|:` or
`#barline(double)`.

The text ends at the barline, as Gould shows it (#emph[Behind Bars], p. 238), and
its lines are flush right. Between staves that the barline joins, it stops just
before the line. At a start repeat (`|:`) it starts at the barline.
`align` chooses another side: with `#markup(align: center)[…]` the text is
centred on the barline, and with `align: start` it starts there. Where a system
ends at the barline, the text stays at the end of that system, and text at a
start repeat goes to the start of the next.

In `#global[ … ]`, or with `system: true`, it is system text at the barline,
printed once and in every part:

```rastrum
#global[ *2 ||^#markup[_Fine_] *2 |.^#markup[_D.C. al Fine_] ]
#part(violin)[ c4 d e f | g1 || e4 d c b | c1 |. ]
#part(cello)[ c,1 | g'1 || c,2 g' | c,1 |. ]
```

A cue leaves out the text at the barlines of the part it is taken from.

= `#markup`: Typst markup and options
<markup-typst-markup-and-options>
`#markup(options)[content]` sets its content as #strong[Typst markup], so
`*strong*`, `_emphasis_`, `#smallcaps[…]`, `#text(fill: red)[…]`, symbols
and any font work as they do in a Typst document. It takes a prefix and
attaches like the shorthand (`c4^#markup[…]`), or stands on its own after
the note (`c4 #markup(placement: below)[…]`). `#text` is another name for it.

#table(
  columns: 2,
  table.header([Write], [Result]),
  [`c4^#markup[_dolce_]`],
  [#emph[dolce] in italics],
  [`c4_#markup[*sub.* #p]`],
  [#strong[sub.] and a piano dynamic (see below)],
  [`c4^#markup[#smallcaps[Solo]]`],
  [small capitals],
  [`c4^#markup[\*]`],
  [a literal `*`: a backslash escapes as in Typst],
)

Inside the brackets, brackets nest, and every backslash goes to Typst
unchanged. The parentheses hold options only: the text always goes in the
brackets (`#markup("dolce")` is an error that shows `#markup[dolce]`).

```rastrum
#part(violin)[
  c4^#markup[_dolce_] d e f |
  g_#markup(size: 9pt, fill: gray)[_sul tasto_] a b c |
  d1 #markup(placement: above, align: center)[*solo*]
]
```

#table(
  columns: 3,
  table.header([Option], [Values], [Effect]),
  [`placement`],
  [`above`, `below`, `auto`],
  [where the text goes (same as `^`, `_`, `-`)],
  [`system`],
  [`true`, `false`],
  [`true` makes text in a part system text],
  [`align`],
  [`start`, `center`, `end`],
  [text starts at its note (default), is centred on it, or ends at it; the same #cross-link("/guide/text.typ", reference: <text-at-a-barline>)[at a barline], where `end` is the default],
  [`size`],
  [`11pt`, `4mm`, `1.2em`],
  [text size; `em` is relative to the default size],
  [`style`],
  [`normal`, `italic`, `oblique`],
  [font style],
  [`weight`],
  [`"bold"`, `"regular"`, `600`, …],
  [font weight],
)

Any other Typst `text()` argument may be given too, written as a Typst value:
`font`, `fill`, `stroke`, `tracking`, `spacing`, `baseline`, `stretch`, `lang`,
`region`, `features`, `ligatures` and `number-type`. For example
`#markup(font: "Noto Sans", tracking: 0.5pt)[espr.]`.

Your own functions work in markup too: define them in a
#cross-link("/guide/typst-blocks.typ")[block of Typst] in the score. Such a block
(#raw("c4^```typst _dolce_```")) can also stand in the place of `#markup[…]`.

If the markup itself has an error (an unknown function, an unclosed
bracket), Typst reports it when the score is typeset.

== How much room a text takes
<how-much-room-a-text-takes>
Typst measures a text before the engraver places it: with its own font, size
and markup, and under the score's rules. So texts clear each other, and a line
starts where its text ends, whatever the markup makes of them:

```rastrum
#set text(font: "Noto Sans")
#part(violin)[
  b4^#markup[#upper("sul ponticello")] b b^#markup[_ord._] b |
  b4^#markup[#text(size: 0.6em)[quasi niente]] b b^#markup[*sonore*] b |
  #line(text: [#smallcaps[rallentando]])[ b4 b b b ] |.
]
```

= Dynamics in text
<dynamics-in-text>
A dynamic inside markup, as in #emph[sub.] #strong[p] or #emph[poco a poco] … #strong[f], is
written like a Typst variable: `#p`, `#mf`, `#sfz`. It is drawn with the same
music-font glyphs as the dynamics under the staff, at the same size, sitting
on the text's baseline. Text beside a dynamic under the staff has
#cross-link("/guide/dynamics.typ", reference: <text-beside-a-dynamic>)[a shorthand], `c4-"sub."p`. Any dynamic Rastrum knows works (`#pp`, `#fp`,
`#sfzp`, `#n`, …); `\#p` is a literal `#p`.

```rastrum
#part(cello)[ c4_#markup[_sub._ #p] d e f | g1_#markup[#mf _espressivo_] | c,1_#markup[_poco a poco_ #f] ]
```

= Music symbols in text
<music-symbols-in-text>
The music symbols of Unicode work in any text: ♩ ♪ ♫ ♬, ♭ ♮ ♯ and the whole
Musical Symbols block (𝄞 𝄢 𝄪 𝄫 𝅗𝅥 𝅘𝅥 …). The command-line tool bundles
#strong[Noto Music], and text falls back to it for these characters, so they print
even when the text font lacks them:

```rastrum
#tempo[Allegro (♩ = 132)]
#part(clarinet)[ c'4^"in B♭" d e f | g1_#markup[_like a_ 𝄞 _melody_] ]
```

Note signs and accidentals are enlarged to sit well beside the text (see
#cross-link("/layout/text.typ", reference: <bundled-fonts>)[Text and fonts]). With the stock `typst`
binary, install Noto Music for the same result. A
dynamic in text (`#p`, above) is drawn in the music font, not Noto Music.

= Glyphs of the music font
<glyphs-of-the-music-font>
`#glyph("…")` in markup is a sign of Rastrum's music font, by its
#link("https://w3c.github.io/smufl/latest/index.html")[SMuFL] name, at the size it has on
a staff. `scale:` makes it larger or smaller:

```rastrum
#part(violin)[
  c'4^#markup[#glyph("stringsMuteOn") con sord.] d e f |
  g2^#markup[#glyph("stringsOverpressureDownBow", scale: 120%)] a_#markup[#glyph("metNoteQuarterUp", scale: 60%) come prima] |.
]
```

It works in every text that takes markup: staff and system text, text beside
dynamics and #cross-link("/guide/lines.typ")[along lines]. The font has the signs that
Rastrum engraves and some more. These are useful in text:

#table(
  columns: 2,
  table.header([Signs], [Names]),
  [bowing],
  [`stringsUpBow`, `stringsDownBow`, `stringsChangeBowDirection`, `stringsOverpressureUpBow`, `stringsOverpressureDownBow`, `stringsOverpressureNoDirection`],
  [bow on the instrument],
  [`stringsBowBehindBridge`, `stringsBowOnBridge`, `stringsBowOnTailpiece`, `stringsScrapeParallelInward`, `stringsScrapeParallelOutward`, `stringsScrapeCircularClockwise`, `stringsScrapeCircularCounterclockwise`],
  [strings],
  [`stringsMuteOn`, `stringsMuteOff`, `stringsHarmonic`, `stringsHalfHarmonic`, `stringsThumbPosition`, `stringsJeteAbove`, `stringsFouette`, `stringsVibratoPulse`, `pluckedSnapPizzicatoAbove`],
  [brass and accordion],
  [`brassMuteClosed`, `brassMuteOpen`, `accdnPull`, `accdnPush`],
  [pedals],
  [`keyboardPedalPed`, `keyboardPedalUp`, `keyboardPedalHeel1`, `keyboardPedalToe1`],
  [notes],
  [`metNoteWhole`, `metNoteHalfUp`, `metNoteQuarterUp`, `metNote8thUp`, `metNote16thUp`, `metAugmentationDot`],
  [others],
  [`segno`, `coda`, `fermataAbove`, `caesura`, `breathMarkComma`, `arrowBlackUp`, `arrowBlackDown`],
)

Editors complete the names of all of them.

= Restyling all text
<restyling-all-text>
To restyle every staff or system text at once, use a
#cross-link("/layout/rules.typ")[set or show rule]: `markup` is staff text and
`system-text` is system text. A rule in music applies from where it is
written to the end of its block. A text's own options still win over set rules:

```rastrum
#show markup: set text(style: "italic")
#show "pizz.": smallcaps
#part(violin)[ g4^"dolce" a b c_"pizz." | d1^#markup(style: "normal")[arco] ]
```

Sizes are style settings, `text.expression-size` and `text.tempo-size`, which
the engraver uses to make room for the text.
