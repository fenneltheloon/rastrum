#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Dynamics and hairpins")

= Dynamics
<dynamics>
A dynamic is attached to the note it belongs to with `-`:

```rastrum
#part(violin)[ c4-pp d-p e-mp f-mf | g-f a-ff b-fff c-sfz | d-fp e-sf f-rfz g-n ]
```

Any combination from `pppppp` to `ffffff` works, as do `sf`, `sfz`, `sffz`,
`sfp`, `sfpp`, `fp`, `fz`, `rf`, `rfz`, `sfzp`, `pf` and `n` (niente).
Their letters join as engravers set them, so the crossbars of `ff` and `fff`
meet (see #cross-link("/layout/text.typ", reference: <the-music-font>)[the music font]).

The `-` tells a dynamic apart from a note, so `c4-f` is forte on c while
`c4 f` is two notes. The command form `#p` also works, after a space.

Dynamics go on a line below the staff, aligned to the notehead and kept clear
of low notes. On vocal staves they go above, out of the way of the lyrics; turn
this off with `#set dynamics(vocal-above: false)`.

== Text beside a dynamic
<text-beside-a-dynamic>
Text that touches a dynamic goes beside it: in front of it, #emph[più f], or behind
it, #emph[p dolce]. Write it in quotes, with no space on either side:

```rastrum
#part(violin)[
  c4 d-p"dolce" e f | g-"più"f a b c | c,1-"sub."p | d2-mf"espr."< e | f1-!"molto"f |.
]
```

The `-` comes first, before the text, as it does before a dynamic. The text is
part of the dynamic only where the two touch: `c4-"dolce"-p` is a staff text and a
dynamic, each in its own place.

In quotes the text is printed as written. For Typst markup, write it in `#[…]`,
as in `c4-p#[*dolce*]` or `c4-#[#smallcaps[più]]f`. (The `#` is needed, since
`c8-p[` starts a beam.) The text is italic already, so `_…_` in it is upright.

The dynamic stays centred on its note and the texts go round it (#emph[Behind Bars],
p. 107). Where dynamics follow each other closely, the notes move apart to make
room for their texts. A hairpin that starts on the dynamic starts after its text,
and one that ends there stops before it. At the end of a system, a dynamic moves
to the left to make room for the text behind it.

On a #link(<marks-between-notes>)[dynamics line] the marks need no `-`, with text
or without: `#dynamics[ "più"f 2 2 | p"dolce" ]`.

These texts, and those #link(<text-on-a-hairpin>)[on hairpins], are the `dynamics` element. Style them
with a show rule:

```rastrum
#show dynamics: set text(fill: maroon)
#part(violin)[ c4-p"dolce" d e f | g1 |. ]
```

== A dynamic with options
<a-dynamic-with-options>
`#dynamic(…)[…]` is the long form of a dynamic or a hairpin, and the one that
takes options. The brackets hold what it is: `p`, `mf` or any other dynamic, or
`<` or `>` for a hairpin. `before:` and `after:` are the texts of the shorthand,
`parentheses:` puts the mark in parentheses, and
#cross-link("/guide/adjusting.typ")[Adjusting one object] has the options that every
object takes:

```rastrum
#part(viola)[
  c4 #dynamic(parentheses: true)[p] d #dynamic(opening: 2, color: blue)[<] e f | g1 #dynamic(scale: 1.4)[f] |
  c,2 #dynamic(before: "sempre", after: [*dolce*], placement: above)[pp] d |.
]
```

= Hairpins
<hairpins>
`-<` starts a crescendo and `->` a diminuendo at the note they are attached to.
The hairpin ends at the next dynamic, at `-!`, or where the next hairpin starts:

```rastrum
#part(violin)[ c4-p-< d e f | g1-f | g4-> f e d | c1-! ]
```

`#<`, `#>` and `#!` work too. Several marks can follow one note: `c4-f-<`.
(`#cresc` and `#dim` are not hairpins: they write the words out, see
#link(<cresc-and-dim-in-words>)[below].)

A dynamic and a hairpin on the same note can be written as one mark.
`-p<` is `-p-<` and `-mf>` is `-mf->`: the hairpin starts on the dynamic.
`-!f` is `-!-f`: the open hairpin ends on the dynamic, at the same point.
`-!f>` does both: a hairpin ends on the dynamic and the next one starts there.
(`#f!` is an error: it would put the dynamic before the hairpin's end.) Every
dynamic works, and a name can follow (`-p<@a`, `-!f@a`; in `-!f>@a` it names both hairpins):

```rastrum
#part(violin)[ c4-p< d e f | g2-!f> e4 d | c d e f | g1-!pp ]
```

The `-` keeps them apart from the articulation shorthands: `f>` is f with an
accent and `fs!` a forced f♯, while `f->` puts a diminuendo on f and `fs->`
on f♯.

When one hairpin ends on the note where the next begins, a small gap separates
them. They never touch. Set its size with `dynamics.hairpin-gap`:

```rastrum
#part(violin)[ c2-< d | e2-> d | c1-! ]
```

Hairpins that cross a system break are drawn open at the break, so the reader
can see they continue.

== Dashed, dotted and parenthesized hairpins
<dashed-dotted-and-parenthesized-hairpins>
`#dynamic(…)[<]` and `#dynamic(…)[>]` take options for how the hairpin is drawn: its style (`solid`,
`dashed` or `dotted`), `parentheses: true`, `thickness:` and `color:`:

```rastrum
#part(violin)[
  c4-p #dynamic(dashed)[<] d e f | g1-f | g4 #dynamic(dotted, color: maroon)[>] f e d | c1-p |
  c4 #dynamic(parentheses: true)[<] d e f | g1-mf |.
]
```

== Text on a hairpin
<text-on-a-hairpin>
A hairpin takes text before it, after it and anywhere along it. `along:` gives
each text its place, in percent of the hairpin's length. A text alone goes in
the middle:

```rastrum
#part(violin)[
  c4-p #dynamic(along: "molto")[<] d e f | g1-f |
  g4 #dynamic(along: (20%: "poco", 50%: "a", 80%: "poco"))[>] f e d | c d e d | c1-p |
  c4 #dynamic(before: "poco", after: [*ancora*])[<] d e f | g a b c | d1-f |.
]
```

Texts along a hairpin go outside it, on the side away from the staff: inside it
they would be hard to read (#emph[Behind Bars], p. 106). Those before and after it are on
its line, and go outside too where they would leave too little of the hairpin.
Gould advises against text before or after a hairpin that has a dynamic there,
since it may seem to belong to the dynamic. Where that matters, use `along:`.

`text-position: inline` opens a gap in the hairpin for its texts instead, at
the same angle on either side. This is how to write a dynamic on the way (`#mf` is
a dynamic #cross-link("/guide/text.typ", reference: <dynamics-in-text>)[in text]):

```rastrum
#part(violin)[
  c4-p #dynamic(along: (50%: [#mf]), text-position: inline)[<] d e f | g a b c | d1-f |.
]
```

`#set dynamics(hairpin-text: inline)` does so for every hairpin. When a hairpin
crosses a system break, its texts are placed by time, so each stays with its
music.

The same three options, `before:`, `after:` and `along:`, work on everything else
that runs over several notes: `#cresc` and `#dim`,
#cross-link("/guide/lines.typ", reference: <text-on-a-line>)[lines], #cross-link("/guide/fingering.typ")[`#sul` and `#barre`],
#cross-link("/guide/articulations.typ", reference: <slides-and-vibrato>)[`#vibrato`], `#palm-mute` and `#let-ring` over a passage,
octave lines (`#ottava`), #cross-link("/guide/slurs.typ", reference: <text-on-a-slur>)[slurs],
#cross-link("/guide/articulations.typ", reference: <slides-and-vibrato>)[slides],
#cross-link("/guide/repeats.typ", reference: <first-and-second-endings>)[endings],
#cross-link("/guide/repeats.typ", reference: <counting-the-repeats>)[counts],
#cross-link("/guide/marks.typ", reference: <pedalling>)[the pedal] and
#cross-link("/guide/lines.typ", reference: <vertical-lines>)[vertical lines].

= Cresc. and dim. in words
<cresc-and-dim-in-words>
`#cresc` and `#dim` write a crescendo or diminuendo out: #emph[cresc.] or #emph[dim.]
and a line to where it ends. They start and end as hairpins do: at the next
dynamic, at `!`, or where the next hairpin starts, and a name (`#cresc@a`)
lets them overlap. `#decresc` prints #emph[decresc.]:

```rastrum
#part(violin)[ c4-p #cresc d e f | g1-f | g4 #dim f e d | c1-pp | c4 #decresc d e f | g1-ppp |. ]
```

They are drawn on the dynamics line, as hairpins are. A line that crosses a
system break goes on in the next system after #emph[(cresc.)]; turn that off with
`#set cresc(continuation-text: false)`.

== The line
<the-line>
The first option is the line's style: `solid`, `dashed` (the default),
`dotted`, `wavy`, `zigzag`, or `none` for the words alone. `dash-length:`,
`dash-gap:` and `dot-gap:` set the dashes and dots, in staff spaces, and
`thickness:` and `color:` the line:

```rastrum
#part(violin)[
  c4-p #cresc(dotted) d e f | g1-f | g4 #dim(none) f e d | c1-p |
  c4 #cresc(dashed, dash-length: 1.2, dash-gap: 0.4) d e f | g1-f |
  g4 #dim(dotted, dot-gap: 0.9, color: navy) f e d | c1-p |.
]
```

== Poco a poco
<poco-a-poco>
`poco:` adds #emph[poco a poco]: `start` (or `true`) after the word, `middle` in
the middle of the line, `spread` with its words spread along the line, or
`end` at its end:

```rastrum
#part(violin)[
  c4-p #cresc(poco: start) d e f | g a b c | d1-f |
  d4 #dim(poco: spread) c b a | g f e d | c1-p |
  c4 #cresc(poco: end) d e f | g a b c | d1-f |.
]
```

== Texts along the line
<texts-along-the-line>
The word itself is `text:` (`text: none` leaves it out), and more text can go
in the `middle:` (at `middle-at:`, a percentage of the length, 50% by
default), at the end (`end-text:`), or `spread:` evenly along the line,
broken at its spaces. The line runs in the gaps between them. Texts in
quotes are printed as written; texts in brackets are Typst markup:

```rastrum
#part(violin)[
  c4-p #cresc(middle: "molto", middle-at: 30%, end-text: "subito") d e f | g a b c | d1-ff |
  d4 #dim(text: none, spread: "di - mi - nu - en - do", style: none) c b a | g f e d | c1-pp |
  c4 #cresc(text: [cresc. *sempre*], solid) d e f | g1-f |.
]
```

`before:` adds to the word, and `after:` to the end of the line. `along:` puts
any number of texts at places of their own, as on
#link(<text-on-a-hairpin>)[a hairpin]:

```rastrum
#part(violin)[
  c4-p #cresc(before: "poco", along: (40%: [#mf], 70%: "molto")) d e f | g a b c | d1-ff |.
]
```

On a crescendo in one system, the spread words are spaced evenly along it;
across a system break they are placed by time, so each word stays with its
music.

== As a hairpin
<as-a-hairpin>
`#cresc(hairpin)` and `#dim(hairpin)` draw a hairpin instead, which can be
`solid`, `dashed` or `dotted`, in `parentheses:`, and coloured. Its texts go where
#link(<text-on-a-hairpin>)[those of other hairpins] do, without the word #emph[cresc.]:

```rastrum
#part(violin)[
  c4-p #cresc(hairpin, dashed) d e f | g1-f |
  g4 #dim(hairpin, dotted, parentheses: true, color: maroon) f e d | c1-p |.
]
```

`#set cresc(form: hairpin)` makes every `#cresc` and `#dim` a hairpin. `<`
and `>` are always hairpins, whatever `cresc.form` says.

== Settings
<settings>
The `cresc` style group holds the defaults: `#set cresc(…)` sets them for the
whole score, and the options of `#cresc` and `#dim` win over them. Their text
is the `cresc` element, italic by default: style it with a show rule.

```rastrum
#set cresc(style: dotted, poco: spread, cresc-text: "crescendo")
#show cresc: set text(fill: maroon)
#part(violin)[ c4-p #cresc d e f | g a b c | d1-f |. ]
```

#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`cresc.form`],
  [`text` (the words and a line) or `hairpin`],
  [`cresc.style`],
  [the line: `solid`, `dashed`, `dotted`, `wavy`, `zigzag` or `none`],
  [`cresc.hairpin-style`],
  [a `#cresc(hairpin)`'s lines: `solid`, `dashed` or `dotted`],
  [`cresc.parentheses`],
  [`#cresc(hairpin)` in parentheses],
  [`cresc.cresc-text`, `cresc.dim-text`],
  [the words of `#cresc` and `#dim`],
  [`cresc.poco`],
  [where #emph[poco a poco] goes: `none`, `start`, `middle`, `spread` or `end`],
  [`cresc.poco-text`],
  [the words of `poco`],
  [`cresc.middle-at`],
  [where a middle text goes, in percent of the length],
  [`cresc.thickness`],
  [line thickness],
  [`cresc.dash-length`, `cresc.dash-gap`],
  [dashes],
  [`cresc.dot-gap`],
  [the distance between dots],
  [`cresc.text-gap`],
  [the gap between a text and the line],
  [`cresc.continuation-text`],
  [repeat the word in parentheses after a system break],
  [`cresc.color`],
  [the colour of the lines and hairpins (`auto`: `dynamics.color`)],
)

Other gradual changes in words, #emph[rit. - - -] or #emph[accel.], are
#cross-link("/guide/lines.typ")[lines] with text: `#line(dashed, text: "rit.")[ … ]`.

= Overlapping hairpins
<overlapping-hairpins>
Give a hairpin a name with `@name` to let it overlap others. Named hairpins end
with `-!@name`, or when another hairpin with the same name starts. Overlapping
hairpins are stacked in lanes:

```rastrum
#part(violin)[ c4-<@long d e-<@short f | g a-!@short b c-!@long ]
```

= Marks between notes
<marks-between-notes>
Sometimes a dynamic or hairpin belongs to a beat where no note starts, such as
a crescendo that begins halfway through a whole note. Write those marks on a
dynamics line: `#dynamics[ … ]` holds spacers that keep time beside the
staff's notes, and the marks attach to the spacers like they attach to notes:

```rastrum
#part(violin)[ #dynamics[ s2 s2-< | s1-f ] c1 | d1 |. ]
```

A dynamics line starts where it is written, so it can cover just a bar or two
in the middle of the music. Here it starts after the half note, and its
crescendo begins on beat 4:

```rastrum
#part(violin)[ c4 d e f | g2 #dynamics[ s4 s4-< | s1-f ] a2 | b1 | c1 |. ]
```

To cover the whole staff, write it first. In a part with several staves, a line
inside a `#staff[ … ]` belongs to that staff (for marks centred between the
staves, see #link(<dynamics-between-two-staves>)[below]):

```rastrum
#part(piano)[
  #staff[ c2 e | g1 ]
  #staff[ #dynamics[ s2-p s2-< | s1-mf ] c1 | c ]
]
```

A dynamics line can also be one of the voices of `#voices`, in a block of its
own. It is still a dynamics line, so it doesn't count as a voice for stems:

```rastrum
#part(violin)[ #voices[ c1 | d1 ][ #dynamics(place: above)[ s2 s2-< | s1-f ] ] | e1 |. ]
```

`place` chooses the side of the staff: `above`, `below`, or `auto` (the
default), which puts the marks where the staff's dynamics go:

```rastrum
#part(violin)[ #dynamics(place: above)[ s2 s2-< | s1-f ] c1 | d1 |. ]
```

Chord symbols have a line of their own that works the same way:
`#chords[ F7 s2 Bb7 s2 ]` (see #cross-link("/guide/chord-symbols.typ")[Chord symbols]).

Since a dynamics line holds only spacers, the `s` can be left out: `#dynamics[ 2-p 2-< | 1-f ]` is the same line, and `S` or `*n` passes over whole bars
(`#dynamics[ *4 | 2 2-< | 1-f ]`). A dynamic or hairpin can also stand on its
own, without `-`: then it goes where it is written, after the spacer before it.
`#dynamics[ p *4 < 2 2 | f ]` is #emph[p] at the start, a crescendo through
bar 5, and #emph[f] at bar 6. With `-` it goes at the start of its spacer:
`*4-f` is #emph[f] on the first of the four bars. See #cross-link("/guide/notes.typ", reference: <spacers>)[Spacers].

A dynamics line never changes stems or rests. It holds only spacers, bars and
marks: a note or rest in it is an error. A hairpin in it needs its end in the
same line, a dynamic or `-!`.

== Dynamics between two staves
<dynamics-between-two-staves>
Dynamics that apply to both hands of a piano go in the middle, between the
staves (#emph[Behind Bars], p. 323). Write the dynamics line in the part, beside its
staves, and its marks are centred there. The staves move apart if the
notes leave no room. A text on the line follows the dynamic it is written with:

```rastrum
#part(piano)[
  #staff[ c'4( b a g) | a2 g | f1 |. ]
  #dynamics[ 2-p-"dolce" 2-< | 2-mf 2-> | 1-pp ]
  #staff[ c8 g' e g c, g' e g | f4 a e g | <f, c' a'>1 |. ]
]
```

This line always starts at the beginning of the music, wherever it is written
among the staves: use `S` or `*n` to pass over bars. In a part with three
staves or more, it goes between the two staves it is written between, or
between the first two if it is written before or after all of them. With
`place: above` it goes above the first staff, and with `place: below` below the
last. Dynamics written on notes, or on a line inside a staff, stay with that
staff.

= Style settings
<style-settings>
#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`dynamics.scale`],
  [glyph size],
  [`dynamics.staff-distance`],
  [distance of the dynamics line below the staff],
  [`dynamics.note-clearance`],
  [minimum distance from low notes],
  [`dynamics.hairpin-opening`],
  [height of the open end],
  [`dynamics.hairpin-thickness`],
  [line thickness],
  [`dynamics.hairpin-gap`],
  [gap between meeting hairpins, and between a hairpin and a dynamic],
  [`dynamics.hairpin-lane-gap`],
  [distance between stacked hairpins],
  [`dynamics.hairpin-text`],
  [where texts along a hairpin go: `outside` or `inline`],
  [`dynamics.text-gap`],
  [gap between a dynamic or hairpin and its texts],
)

```rastrum
#set dynamics(scale: 1.3, hairpin-opening: 1.6)
#part(violin)[ c2-p-< d | e1-f ]
```
