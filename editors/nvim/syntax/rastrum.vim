" Vim syntax file for Rastrum (.ras). Works in Vim and Neovim; Neovim with
" the tree-sitter grammar highlights with it instead.
if exists("b:current_syntax")
  finish
endif

syn case match

syn keyword rastrumTodo contained TODO FIXME XXX NOTE
syn match   rastrumComment "//.*$" contains=rastrumTodo,@Spell
syn match   rastrumComment "\(^\|\s\)\zs%.*$" contains=rastrumTodo
syn region  rastrumComment start="/\*" end="\*/" contains=rastrumTodo,rastrumComment,@Spell

syn region  rastrumString start=+"+ skip=+\\.+ end=+"+ contains=@Spell
" `p#[*dolce*]`: a text in markup that touches a dynamic.
syn region  rastrumString start="#\[" skip="\\." end="\]" contains=@Spell
" Generic commands first: the more specific matches below win.
syn match   rastrumCommand "\(^\|[^A-Za-z0-9]\)\zs#[A-Za-z_][A-Za-z0-9_-]*"
syn match   rastrumKeyword "#\(let\|include\|set\|show\)\>"
" In `#show score: it => { show names: none; it }`.
syn match   rastrumKeyword "\(\({\|;\)\s*\|^\s*\)\@<=\(set\|show\)\ze\s\+[A-Za-z@\"]"
syn match   rastrumCommand "\(#show\s\+[A-Za-z-]\+\)\@<=\.where\ze("
" `#let pressure = line.with(zigzag)`.
syn match   rastrumCommand "\(#let\s\+[A-Za-z_][A-Za-z0-9_-]*\s*=\s*\)\@<=[A-Za-z]\+\.with\ze("
syn match   rastrumStructure "#\(part\|staff\|voices\|divisi\|movement\|global\|lyrics\|dynamics\|chords\|numerals\|figured-bass\|only\|cue\|tab\)\>"
syn match   rastrumDynamic "#\(p\{1,6}\|f\{1,6}\|mp\|mf\|sfz\=\|sffz\|sfpp\=\|fp\|fz\|rfz\=\|sfzp\|n\|pf\)\>"
syn match   rastrumDynamic "\(\S\)\@<=-!\=\(p\{1,6}\|f\{1,6}\|mp\|mf\|sfz\=\|sffz\|sfpp\=\|fp\|fz\|rfz\=\|sfzp\|n\|pf\)[<>]\="
syn match   rastrumDynamic "\(\S\)\@<=-[<>!]\(@[A-Za-z0-9_-]\+\)\="
" `"più"p`, `#[*più*]p` and `p"dolce"<`: what touches a text; and
" `#dynamic(after: "dolce")[p]`.
syn match   rastrumDynamic "\(\"[^\"]*\"\|#\[[^\]]*\]\)\@<=\(\(p\{1,6}\|f\{1,6}\|mp\|mf\|sfz\=\|sffz\|sfpp\=\|fp\|fz\|rfz\=\|sfzp\|n\|pf\)[<>]\=\|[<>]\)\ze\($\|[][:space:]()|@\"#[]\)"
syn match   rastrumDynamic "\(#dynamic\(([^)]*)\)\=\[\)\@<=\(p\{1,6}\|f\{1,6}\|mp\|mf\|sfz\=\|sffz\|sfpp\=\|fp\|fz\|rfz\=\|sfzp\|n\|pf\|[<>]\)\ze\]"
syn match   rastrumBowing  "\(\S\)\@<=-[du]\>"
syn match   rastrumLabel "@[A-Za-z0-9_][A-Za-z0-9_-]*"
syn match   rastrumArgName "\<[A-Za-z_][A-Za-z0-9_-]*\ze\s*:" contained
syn region  rastrumArgs matchgroup=rastrumParen start="\(#[A-Za-z_][A-Za-z0-9_-]*\|#set\s\+[A-Za-z-]\+\|#show\s\+[A-Za-z-]\+\.where\|[a-z]\.with\)\@<=(" end=")" contains=rastrumArgName,rastrumString,rastrumNumber,rastrumLabel,rastrumArgs,rastrumComment,rastrumCommand transparent
" `#beamgroups(8: 6, 16: 4)`: a note value as a name.
syn match   rastrumArgName "\<\(8\|16\|32\|64\|128\)\ze\s*:\s" contained
syn match   rastrumNumber "\<\d\+\(\.\d\+\)\=\(pt\|mm\|cm\|in\|em\|sp\)\=\>" contained
syn match   rastrumNote "\(^\|[^A-Za-z0-9#]\)\zs[a-g]\(s\+\|f\+\|n\|[#x]\+\|b\+\)\=[!?]*[',]*\(v\d\+\)\=\(0\|1\|2\|4\|8\|16\|32\|64\|128\)\=\.*\(v\d\+\)\=\ze\($\|[^A-Za-z]\)"
" `a4 8`: a duration on its own repeats the last note.
syn match   rastrumNote "\(^\|[[:space:][~|]\)\zs\(0\|1\|2\|4\|8\|16\|32\|64\|128\)\.*\ze\($\|[^A-Za-z0-9:/{.]\)"
syn match   rastrumRest "\(^\|[^A-Za-z0-9]\)\zs[rRsS]\(0\|1\|2\|4\|8\|16\|32\|64\|128\)\=\.*\(\*\d\+\)\=\ze\($\|[^A-Za-z]\)"
syn match   rastrumTab "\<\(\d\+\|x\)v\d\+\>"
syn match   rastrumBarline ":|:\|:|\||[|.:!]\=\|||"
syn match   rastrumFinger "\(\S\)\@<=[-^_]/\=\(x\=\d\+\|\d\+[bd]'*o\=s\=\|[tT]\d*\|[hRLMm]\|dim\|c[1-5]\)\(/\(x\=\d\+\|[tT]\d*\)\|x\d\+\)*[A-Za-z0-9.]\@!"
syn match   rastrumOperator "[~()<>*]"
" A `#chords[ … ]` line: chord symbols need no quotes there (`Cmaj7`,
" `Bb7(#9)/F`, `D|C`, `(G7)`, `N.C.`, `F ped`).
syn match   rastrumChordSymbol "\(^\|[^A-Za-z0-9#]\)\zs\(N\.C\.\=\|NC\|(\=[A-G]\([^ \t\[\]"|(]\|([^()\[\]"]*)\)*\(|[A-G]\([^ \t\[\]"|(]\|([^()\[\]"]*)\)*\)*)\=\)\(\s\+\(ped\.\=\|pedal\|bass\|ionian\|dorian\|phrygian\|lydian\|mixolydian\|aeolian\|locrian\|melodic minor\|harmonic minor\|whole tone\)\>\)\=" contained
syn region  rastrumChordsLine matchgroup=rastrumStructure start="#chords\(([^)]*)\)\=\[" end="\]" contains=rastrumChordSymbol,rastrumRest,rastrumBarline,rastrumComment,rastrumString,rastrumCommand,rastrumLabel transparent
" `#numerals[ … ]`: `V7`, `bVI`, `#ivo7/V`, `G: V6/5`, `vi|G: ii`; and
" `#figured-bass[ … ]`: `<6 4>`, `<b7 #>`. One on a note is `#numeral[V7]`.
syn match   rastrumNumeral "\(^\|[[:space:][|]\)\zs\([A-Ga-g][#b]*:[ \t]*\)\=(\=[#bn]*\([IV]\+\|[iv]\+\|Ger\|Cad\|It\|Fr\|Ct\|N\)[^ \t\[\]"|]*" contained
syn region  rastrumNumeralsLine matchgroup=rastrumStructure start="#numerals\(([^)]*)\)\=\[" end="\]" contains=rastrumRest,rastrumBarline,rastrumComment,rastrumString,rastrumCommand,rastrumLabel,rastrumNumeral transparent
syn match   rastrumFigures "<[^<>|]*>" contained
syn region  rastrumFiguresLine matchgroup=rastrumStructure start="#figured-bass\(([^)]*)\)\=\[" end="\]" contains=rastrumFigures,rastrumRest,rastrumBarline,rastrumComment,rastrumString,rastrumCommand,rastrumLabel transparent
syn region  rastrumFiguresText start="\[" end="\]" contained contains=rastrumFiguresText
syn region  rastrumOnNote matchgroup=rastrumCommand start="#\(numeral\|figures\)\(([^)]*)\)\=\ze\[" end="\]\@<=" contains=rastrumFiguresText transparent

" ```` ```typst … ``` ````: Typst, up to as many backticks as it starts with.
syn include @rastrumTypstSyntax syntax/typst.vim
unlet! b:current_syntax
syn region  rastrumTypst matchgroup=rastrumFence start="\z(```\+\)\(typst\|typ\)\>" end="\z1" contains=@rastrumTypstSyntax keepend

hi def link rastrumFence Special
hi def link rastrumNumeral String
hi def link rastrumFigures String
hi def link rastrumFiguresText String
hi def link rastrumTodo      Todo
hi def link rastrumComment   Comment
hi def link rastrumString    String
hi def link rastrumKeyword   Keyword
hi def link rastrumStructure Structure
hi def link rastrumCommand   Function
hi def link rastrumDynamic   Constant
hi def link rastrumBowing    Operator
hi def link rastrumLabel     Label
hi def link rastrumArgName   Identifier
hi def link rastrumParen     Delimiter
hi def link rastrumNumber    Number
hi def link rastrumNote      Normal
hi def link rastrumRest      Special
hi def link rastrumTab       Number
hi def link rastrumBarline   Delimiter
hi def link rastrumFinger    Number
hi def link rastrumOperator  Operator
hi def link rastrumChordSymbol String

let b:current_syntax = "rastrum"
