;; Rastrum highlights. Capture names follow the common set that Neovim,
;; Zed, Helix and Emacs (treesit) themes understand.

(line_comment) @comment
(block_comment) @comment

;; Blocks of Typst, highlighted by its own grammar if there is one
(typst_fence) @punctuation.special

;; Structure and rules
["#let" "#include" "#set" "#show"] @keyword
(let_binding name: (word) @variable)
(set_rule element: (word) @type)
(show_rule selector: (word) @type)
(where_selector element: (word) @type)
(where) @function.method
(show_rule ":" @punctuation.delimiter)
(transform) @string.special
(preset name: (word) @function)
(with) @function.method
(function (word) @keyword (#any-of? @keyword "set" "show"))
(function (call name: (word) @type))
(parameter) @punctuation.bracket

;; Commands: `#name`. Structural ones are keywords.
(command name: (command_name) @function)
((command name: (command_name) @keyword)
  (#match? @keyword "^#(part|staff|voices|divisi|movement|global|lyrics|dynamics|chords|numerals|figured-bass|only|cue|tab)$"))
((command name: (command_name) @constant.builtin)
  (#match? @constant.builtin "^#(p{1,6}|f{1,6}|mp|mf|sfz?|sffz|sfpp?|fp|fz|rfz?|sfzp|n|pf|[<>!])$"))
(call name: (word) @function)

;; Arguments
(argument_name) @property
(label) @label
(number) @number
(string) @string
(escape) @string.escape
(content) @string
(markup) @string

;; Music
(note) @variable.parameter
(bare_duration) @variable.parameter
(tab_note) @variable.parameter
(pitch) @variable.parameter
(chord ["<"] @punctuation.bracket)
(chord_end) @punctuation.bracket
(chord_symbol) @string.special
(numeral) @string.special
(figures) @string.special
(rest) @variable.builtin
(slash) @variable.builtin
(barline) @punctuation.special
(tie) @operator
(slur) @punctuation.bracket
(dynamic) @constant.builtin
(hairpin) @constant.builtin
(bowing) @operator
(fingering) @number
(articulation) @operator

;; Commands written bare, without `#` (`c4 fermata`). Kept in step with the
;; compiler's command table by a test in crates/rastrum-ide.
((word) @function.builtin
 (#any-of? @function.builtin
  "accent" "acciaccatura" "anacrusis" "appoggiatura" "attacca" "autobeam" "bar-count"
  "bar-length" "bar-repeat" "barre" "beamgroups" "beaming" "bellows-close" "bellows-open" "break" "breath" "breathe" "cadenza" "caesura" "capo"
  "chords" "clef" "coda" "count" "cresc" "cue" "decresc" "dim" "divisi" "downbow" "drawbars" "dynamic" "dynamics"
  "ending" "extension" "f" "fermata" "ff" "fff" "finger" "fingering" "fingering-diagram" "flageolet" "fp" "fz" "global" "grace"
  "endline" "hand" "harmonic" "head" "instrument-change" "key" "lh" "line" "linebreak" "loco" "lyrics" "manual" "marcato" "mark"
  "markup" "meter" "mf" "mordent" "movement" "mp" "n" "nobeam" "notehead" "only" "open" "ossia" "ossia"
  "ottava" "p" "part" "partial" "ped" "pedal" "pedals" "pedup" "percent" "pickup"
  "position" "pp" "ppp" "prall" "registration" "rehearsal" "repeat-bars" "retake" "rf" "rfz" "rh" "salzedo"
  "segno" "sf" "sffz" "sfp" "sfz" "slashed-grace" "slashes" "snap" "snappizz" "staccatissimo"
  "staccato" "staff" "stem" "stop-jamb" "stopped" "stops" "sul" "sustainOff"
  "sustainOn" "tab" "tablature" "tempo" "tenuto" "text" "times" "tr" "transpose" "trill"
  "barline" "bar-number" "note" "rest" "accidental" "dots" "flag" "tie" "slur" "beam" "lyric" "chord-symbol"
  "numerals" "numeral" "figured-bass" "figures"
  "tuning" "tuplet" "turn" "unped" "upbow" "voices" "vline" "volta"
  "pppppp" "ppppp" "pppp" "ffff" "fffff" "ffffff" "sfpp" "sfzp" "pf"
  "bend" "gliss" "glissando" "let-ring" "levers" "lv" "palm-mute" "prebend" "slide" "vibrato"))

["(" ")" "[" "]"] @punctuation.bracket
["," "="] @punctuation.delimiter
