#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Accidentals and cautionaries")

You write the pitch you mean, with note names that follow the key signature
(see #cross-link("/guide/pitch.typ")[Pitch, octaves and accidentals]), and Rastrum decides
which accidentals to print. How long an accidental lasts,
which notes get a cautionary (courtesy) accidental, and how altered unisons and
trills are drawn are all style settings, in five groups:

#table(
  columns: 2,
  table.header([Group], [What it controls]),
  [`accidentals`],
  [the duration rule and its scope, double-accidental cancellation, trill intervals, altered unisons],
  [`cautionary`],
  [cautionary accidentals under the common-practice rule],
  [`modernist`],
  [options for the modernist rule],
  [`second-viennese`],
  [options for the Second Viennese School rule],
  [`transposition`],
  [spelling of transposing instruments' parts],
)

Settings that take a word (`none`, `show`, `parentheses`, …) accept only the
words listed for them. Any other word gives a warning, and the default is used.

Two marks on a single note always win over the rules: `!` prints the accidental
(`fs!`), and `?` prints a cautionary in parentheses (`f?`).

= Duration rule
<duration-rule>
`accidentals.duration` sets how long an accidental lasts.

#table(
  columns: 2,
  table.header([Value], [Rule]),
  [`common-practice` (default)],
  [An accidental applies to every later note at the same staff position (in one octave only) until the end of the bar, in every voice on the staff, but not past a change of clef or into or out of an octave line. Notes in the key signature need no accidental.],
  [`second-viennese`],
  [An accidental applies to one note only, and every note shows one: naturals and key-signature notes included.],
  [`modernist`],
  [An accidental applies to one note only. Every note that differs from the key signature shows one. Naturals that would only cancel an earlier accidental are left out, and key-signature notes show none.],
)

The same music under each rule:

```rastrum
#key(g, major)
#part(sketch)[ g4 fn cs c | d cs f f | g1 ]
```

```rastrum
#set accidentals(duration: second-viennese)
#key(g, major)
#part(sketch)[ g4 fn cs c | d cs f f | g1 ]
```

```rastrum
#set accidentals(duration: modernist)
#key(g, major)
#part(sketch)[ g4 fn cs c | d cs f f | g1 ]
```

Under common practice, the F♯ in the second bar gets a cautionary sharp because
the bar before had an F natural. Cautionaries are described next.

Bars without a meter, and cadenzas, have few barlines to cancel an accidental.
There, common practice gives way to a rule of their own
(`free-meter.accidentals`): see
#cross-link("/guide/free-meter.typ", reference: <free-meter-accidentals>)[Free meter].

== Tied notes
<tied-notes>
A tie carries its accidental with it, so a tied note prints none, in the same
bar or over a barline, under every duration rule. Over a barline the accidental
lasts only as long as the tied note (Gould, _Behind Bars_, p. 80): the next
note at that pitch shows its own, and a note with another alteration gets the
`next-bar` reminder, however many bars the note was held.

```rastrum
#part(sketch)[ g2 fs~ | fs4 g fs f ]
```

This is the same whether you write the tie (`fs2~ | fs4`) or Rastrum makes it
from a note that crosses the barline. In a chord, only the notes that are tied
go without. `!` and `?` after the tied note still print an accidental on it
(`fs2~ | fs!4`).

To repeat the accidental on altered notes tied over a barline, set
`cautionary.tied` to `show` or `parentheses`. Each bar the note is held in then
shows it once, except where the key signature has it already. In parentheses, it
is for the tied note alone, and a later note at that pitch in the bar shows its
own.

```rastrum
#set cautionary(tied: parentheses)
#part(sketch)[ g2 fs~ | fs4 g fs f ]
```

== Staves of one instrument
<staves-of-one-instrument>
An accidental belongs to its staff: an F♯ in a piano's right hand does not
affect an F in the left hand. This is how engravers usually set it, and it is
the default, `accidentals.scope: staff`.

With `#set accidentals(scope: instrument)`, the staves of one instrument (a
piano, harp or organ) share their accidentals. A C in the left hand after a
C♯ in the right hand, in the same octave, gets a natural, and the reminders of
the `cautionary` group (other octave, next bar, …) look across the staves too.
A note on another staff that repeats an accidental still shows it again, once
per staff and bar, since a player reads each staff on its own; this holds
whatever `cautionary.suppress-other-voices` says. Different instruments never
share accidentals.

```rastrum
#part(piano)[
  #staff[ e4 cs, e cs ]
  #staff[ r4 c' r cs ]
]
```

```rastrum
#set accidentals(scope: instrument)
#part(piano)[
  #staff[ e4 cs, e cs ]
  #staff[ r4 c' r cs ]
]
```

Both hands play around middle C. In the first example each staff keeps its own
accidentals: the left hand's C needs none. In the second, the left hand's C
cancels the right hand's C♯, so it gets a natural; the right hand's next C♯
then needs its sharp again, and the left hand's C♯ shows it too.

= Cautionary accidentals
<cautionary-accidentals>
Under the `common-practice` rule, a note that needs no accidental can still get
a reminder. Most settings in the `cautionary` group take one of three words:

- `none`: no reminder
- `show`: a reminder printed like any accidental
- `parentheses`: a reminder in parentheses

A note that needs a real accidental always gets one. A reminder is given only
on the first note at that position in the bar, unless `cautionary.restate` is
`true`.

#table(
  columns: 3,
  table.header([Setting], [Default], [The note that gets the reminder]),
  [`other-octave`],
  [`show`],
  [another octave than an accidental earlier in the bar],
  [`next-bar`],
  [`show`],
  [the bar after an accidental, same octave],
  [`next-bar-other-octave`],
  [`show`],
  [the bar after an accidental, another octave],
  [`next-bar-first`],
  [`none`],
  [only the first note of that letter in the next bar, any octave (see below)],
  [`after-grace`],
  [`none`],
  [after a grace note that introduced an accidental],
  [`after-trill`],
  [`show`],
  [after a trill whose interval introduced an accidental],
  [`after-cue`],
  [`show`],
  [after a cue that introduced an accidental],
  [`written`],
  [`show`],
  [written with the accidental the key already gives it (see below)],
  [`tied`],
  [`none`],
  [altered and tied over a barline (see #link(<tied-notes>)[Tied notes])],
  [`key-change`],
  [`none`],
  [the bar after a key change, on letters whose alteration changed],
  [`mid-bar-key-change`],
  [`none`],
  [after a key change in the middle of a bar, to the end of the bar (see below)],
  [`augmented-diminished`],
  [`none`],
  [a note forming an augmented or diminished interval],
  [`augmented-diminished-across-bars`],
  [`false`],
  [`true`: melodic augmented and diminished intervals also count over a barline (see below)],
)

Reminders in the same bar and in the next bar, with the defaults:

```rastrum
#meter(2/4)
#part(sketch)[ fs4 f' | g, f | a f' | b2 ]
```

The same music with reminders in parentheses:

```rastrum
#set cautionary(other-octave: parentheses, next-bar: parentheses, next-bar-other-octave: parentheses)
#meter(2/4)
#part(sketch)[ fs4 f' | g, f | a f' | b2 ]
```

== Accidentals written in the key
<accidentals-written-in-the-key>
Note names follow the key signature, so `f` in D major is already F♯. Writing
the key's own accidental anyway (`fs` in D major, `bn` in C major, `bf` in F
major) asks for a reminder on that note. `cautionary.written` decides how it is
printed, under every duration rule. Every such note gets it, not only the first
in the bar:

```rastrum
#key(d, major)
#meter(2/4)
#part(sketch)[ f4 fs | c cs  | fn fs ]
```

The same with `#set cautionary(written: parentheses)`:

```rastrum
#set cautionary(written: parentheses)
#key(d, major)
#meter(2/4)
#part(sketch)[ f4 fs | c cs  | fn fs ]
```

In the last bar the F♯ needs its sharp after the F♮, so it is printed as a
real accidental. `?` after a note always gives a reminder in parentheses, and
`!` a plain accidental, whatever `cautionary.written` says.

== First note of the letter in the next bar
<first-note-of-the-letter-in-the-next-bar>
When `cautionary.next-bar-first` is `show` or `parentheses`, it takes precedence
over the two `next-bar` settings: only the first note of the letter in the
following bar gets a reminder, in whichever octave it comes, and later notes of
that letter in the bar get none.

```rastrum
#set cautionary(next-bar-first: parentheses)
#meter(2/4)
#part(sketch)[ fs4 g | f f' ]
```

== Restating reminders
<restating-reminders>
By default a reminder is given once per position and bar. With
`#set cautionary(restate: true)` every later note there gets it again:

```rastrum
#set cautionary(restate: true)
#meter(3/4)
#part(sketch)[ fs4 g a | f a f ]
```

== After grace notes, trills and cues
<after-grace-notes-trills-and-cues>
An accidental on a grace note, or in a trill's interval, lasts to the end of
the bar like any other. The next note at that pitch can get a reminder of it:

```rastrum
#set cautionary(after-grace: show)
#key(ef, major)
#meter(2/4)
#part(sketch)[ #grace[en16 fs g] an4 fs | c4 #trill(upper: flat) df ]
```

A #cross-link("/guide/cues.typ")[cue] works the same way. Its accidentals last to the end of
the bar, and `cautionary.after-cue` decides whether the part's own next note at
that pitch reminds the player of the alteration. It does not apply to later
notes of the cue itself. In this flute part, the cue's F♯ makes the flute's
first F♯ show its sharp again (the flute's part score is shown):

#example(part: "flute", ```rastrum
#set cautionary(after-cue: parentheses)
#meter(4/4)
#part(oboe)[ fs4 g a b ]
#part(flute)[ #cue(@oboe)[r2] fs4 fs ]
```)

Cues are drawn only in part scores, unless `cues.in-score` is on, so the
reminder appears only where the cue does.

== Key changes
<key-changes>
`cautionary.key-change` gives reminders in the bar after a key change, on the
letters whose alteration the change affected:

```rastrum
#set cautionary(key-change: parentheses)
#key(ef, major)
#part(sketch)[ g4 a b c | #key(d, major) d b a fn ]
```

A change to C major (or to no key) prints naturals to cancel the old signature.
Those naturals are reminder enough. To give the following notes cautionaries as
well, set `#set cautionary(restate-after-cancellation: true)`. The reminders then
follow `cautionary.key-change`, or use parentheses when that is `none`.

```rastrum
#set cautionary(restate-after-cancellation: true)
#key(af, major)
#part(sketch)[ a4 b c d | #key(c, major) a b c d ]
```

A key change in the middle of a bar starts the accidental state afresh, like a
barline: accidentals written before it no longer apply. Notes after it get the
reminders of `cautionary.mid-bar-key-change` instead of `cautionary.key-change`,
up to the end of the bar: on letters whose alteration the change altered, and on
letters an accidental before the change gave another alteration.

```rastrum
#set cautionary(mid-bar-key-change: parentheses)
#part(sketch)[ fs4 g #key(Bf) b f | b f g a ]
```

== Enharmonic equivalents
<enharmonic-equivalents>
A reminder stays even when an enharmonic equivalent of the earlier accidental
has been played since. Here the B gets a natural although A♯ (the same key as
B♭) came in between. Set `#set cautionary(after-enharmonic: false)` to leave such
reminders out.

```rastrum
#meter(3/4)
#part(sketch)[ f4 ef bf | r as b ]
```

== Augmented and diminished intervals
<augmented-and-diminished-intervals>
With `cautionary.augmented-diminished`, a note without an accidental gets a
reminder when it forms an augmented or diminished interval with a note that
has one. Both kinds of interval count:

- #strong[Harmonic]: the two notes sound together on the staff, in one chord or in
  different voices. Every augmented or diminished interval counts, tritones
  included.
- #strong[Melodic]: the note with the accidental comes just before, in any voice on
  the staff (the last note before it in each voice, within the bar). Melodic
  tritones (augmented fourths and diminished fifths) are common enough to be
  left out.

```rastrum
#set cautionary(augmented-diminished: parentheses)
#part(sketch)[ <as d>4 <fs g,> <c' f,>8 e, <df b'>4 | <fs c'>2 r | fs4 c' r2 ]
```

In the second bar, the C sounding with F♯ forms a harmonic diminished fifth and
gets a reminder; in the third, the C after F♯ forms a melodic one and does not.

Across voices, the A♯ of the upper voice gives the lower voice's D a reminder:

```rastrum
#set cautionary(augmented-diminished: parentheses)
#part(sketch)[
  #voices[ as'4 r b r ][ r4 d r d ]
]
```

A melodic interval counts only inside a bar, as in Dorico; the examples in
Gould's _Behind Bars_ (p. 82) are also within one bar. To look back over the
barline too, set `augmented-diminished-across-bars` to `true`. The first note of
a bar in its voice is then also compared with the last note of the bar before in
each voice, if that note showed its accidental. Here the D after the barline
gets a reminder because of the A♯:

```rastrum
#set cautionary(augmented-diminished: parentheses, augmented-diminished-across-bars: true)
#meter(2/4)
#part(sketch)[ b4 as | d d | fs ds | f2 ]
```

A note that already gets a reminder from the `next-bar` settings keeps that one.
The F in the last bar forms a diminished third with the D♯, but its natural is
the `next-bar` reminder of the F♯, without parentheses.

== Other voices
<other-voices>
Accidentals apply to every voice on the staff, so a note repeating the pitch of
another voice's accidental needs none. (A note on another staff of the
instrument, with `accidentals.scope: instrument`, shows it again.) In complex music for one player, a
reminder can still help: set `#set cautionary(suppress-other-voices: false)`.

```rastrum
#set cautionary(suppress-other-voices: false)
#part(sketch)[
  #voices[ fs'4 g a b ][ d4 e fs d ]
]
```

= One accidental
<one-accidental>
`#accidental(…)[…]` round a note adjusts its accidental: `parentheses: true` or
`brackets: true` (an editor's accidental), its size, place and colour. See
#cross-link("/guide/adjusting.typ", reference: <notes-and-their-parts>)[Adjusting one object].

```rastrum
#part(violin)[ #accidental(brackets: true)[cs'4] d #accidental(parentheses: true)[ef] f |. ]
```

= Transposing instruments
<transposing-instruments>
Written parts for transposing instruments are spelled with the `transposition`
group:

- `transposition.fewer-key-accidentals` (default `true`): use the enharmonic key
  signature with fewer accidentals. Concert B major for a clarinet in B♭ is
  written in D♭ major (five flats) rather than C♯ major (seven sharps), and the
  notes are respelled to match. With `false`, keys are respelled only beyond
  seven sharps or flats.
- `transposition.simpler-accidentals` (default `true`): a written note that
  comes out with a double sharp or double flat, when the concert pitch had none,
  is respelled (F𝄪 becomes G).

```rastrum
#key(b, major)
#part(clarinet)[ b4 c d e | f g a b ]
```

= Trills
<trills>
A trill's upper note is the next note of the scale, as the key signature and
earlier accidentals make it. To trill to another note, give the upper note's
accidental with the named argument `upper`: `#trill(upper: flat)`,
`#trill(upper: sharp)`, `#trill(upper: natural)` (or `f`, `s`, `n`, `ss`, `ff`, also `b`, `#`, `x`, `bb`). The accidental is printed above the trill sign when it differs
from what the key and the bar would give.

When the key signature alters the upper note, nothing is printed by default.
Set `#set accidentals(trill-key-interval: true)` to print it anyway:

```rastrum
#set accidentals(trill-key-interval: true)
#key(e, major)
#part(sketch)[ e4 f4 trill g c4 #trill(upper: natural) ]
```

= Altered unisons
<altered-unisons>
A chord can hold the same letter at two alterations, such as A and A♯.
`accidentals.altered-unisons` sets how they are drawn:

- `split-stem` (default): the second note sits beside the first on a short
  branch of the stem, with its accidental between them.
- `single-stem`: both noteheads sit on one stem, side by side, with both
  accidentals in front.

```rastrum
#part(sketch)[ <a as>2 <e es>4 <g, gf> ]
```

```rastrum
#set accidentals(altered-unisons: single-stem)
#part(sketch)[ <a as>2 <e es>4 <g, gf> ]
```

When a chord has more than one altered unison, `accidentals.altered-unison-chords`
puts the extra notes all on one side of the stem (`one-side`, default) or on
alternate sides (`alternate`). With `alternate`, the unison furthest from the
stem's tip goes right of the stem and the next one left, and so on. The note
moved left keeps its own accidental in front of it, while the accidental of
the note on the stem sits between the two heads. Every branch leaves the stem
near its tip, so it clears the chord's other heads and accidentals:

```rastrum
#set accidentals(altered-unison-chords: alternate)
#part(sketch)[ <bf b df d>2 <e, es g gs> ]
```

= Double accidentals
<double-accidentals>
After a double sharp or double flat, a single sharp or flat at the same
position is printed on its own by default (`accidentals.double-cancellation: modern`). The `archaic` style puts a natural in front of it:

```rastrum
#set accidentals(double-cancellation: archaic)
#part(sketch)[ fss4 fs eff' ef ]
```

= Modernist options
<modernist-options>
With `#set accidentals(duration: modernist)`, the `modernist` group applies instead
of `cautionary`.

`modernist.persist` is `note` (default: an accidental applies to one note) or
`bar` (it lasts to the end of the bar, at that position). The next three
options only take effect with `persist: note`:

- `immediate-repeats`: `always` (default) restates the accidental of a note
  repeated straight away; `after-change` restates it only after a different pitch.
- `beamed-repeats`: `always` (default), or `once` to print it only on the first
  of the repeated notes in a beamed group.
- `cancel-conflicting`: `true` prints a natural on a note right after a note of
  the same letter with a different accidental. Default `false`.

```rastrum
#set accidentals(duration: modernist) #set modernist(immediate-repeats: after-change, beamed-repeats: once, cancel-conflicting: true)
#part(sketch)[ bf4 bf a bf | bf8 bf a bf cs cs cs ef | cs4 c bf b ]
```

Cautionaries under the modernist rule, all `none` by default:
`modernist.same-octave`, `modernist.other-octave`, `modernist.next-bar` and
`modernist.next-bar-other-octave`.

```rastrum
#set accidentals(duration: modernist) #set modernist(same-octave: parentheses, next-bar: show)
#meter(2/4)
#part(sketch)[ fs4 f | fs g | a f ]
```

= Second Viennese School options
<second-viennese-school-options>
With `#set accidentals(duration: second-viennese)`, every note shows an accidental,
with these exceptions:

- `second-viennese.bar-repeats`: `always` (default) restates the accidental of
  a pitch repeated anywhere in the bar; `once` prints it the first time only.
- `second-viennese.immediate-repeats`: `always` (default) or `after-change`.
- `second-viennese.beamed-repeats`: `always` (default) or `once`.

The last two only take effect when `bar-repeats` is `always`.

```rastrum
#set accidentals(duration: second-viennese) #set second-viennese(bar-repeats: once)
#meter(7/8)
#part(sketch)[ c8 fs g, c gf d' ef, ]
```

= All settings
<all-settings>
#settings-links("accidentals")

#settings-links("cautionary")

#settings-links("modernist")

#settings-links("second-viennese")

#settings-links("transposition")
