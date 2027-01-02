/**
 * Tree-sitter grammar for Rastrum (`.ras`), for highlighting, folding and
 * outlines in Neovim, Zed, Helix, Emacs and other editors that use
 * tree-sitter. It is forgiving on purpose: it describes the shape of a file
 * (commands with arguments and bodies, notes, rests, barlines, strings,
 * comments) rather than every rule the compiler checks, so half-typed files
 * still highlight. The compiler (and `rastrum lsp`) report the real errors.
 */

const CHORD_PART = /[A-G](#|b|♯|♭)*([0-9#b♯♭+°øΔ^,\/-]|\([^()\[\]"\n]*\)|maj|min|mi|ma|m|M|dim|aug|sus|add|alt|omit|no|o|[A-G])*/;

const DYNAMIC = /(p{1,6}|f{1,6}|mp|mf|sfz?|sffz|sfpp?|fp|fz|rfz?|sfzp|n|pf)/;

// A Roman numeral after its accidentals: `V7`, `viio6/5`, `Ger+6`, `V7/V`.
const NUMERAL = /(I|II|III|IV|V|VI|VII|i|ii|iii|iv|v|vi|vii|Ger|Cad|It|Fr|Ct|N)(dim|°|º|o|ø|Ø|h)?(maj7|M7|Δ7|\([#bn]*[0-9]+\)|[0-9#+\/–-]|b[0-9])*(\/[#b]*(I|II|III|IV|V|VI|VII|i|ii|iii|iv|v|vi|vii))*/;

// One figure of figured bass: `6`, `b7`, `#`, `[5+]`, `6\`, `5/`, `_`, `-`.
const FIGURE = /[(\[]*([#bnx]*[0-9]+[#bnx+]*[\\\/]?|#|\+|_|-)[)\]]*/;

// Text without `n` backticks together.
const typstCode = n => repeat1(choice(/[^`]/, new RegExp('`{1,' + (n - 1) + '}[^`]')));

module.exports = grammar({
  name: 'rastrum',

  extras: $ => [/\s/, $.line_comment, $.block_comment],

  conflicts: $ => [],

  rules: {
    source_file: $ => repeat($._item),

    _item: $ => choice(
      $.command,
      $.typst_block,
      $.let_binding,
      $.include,
      $.set_rule,
      $.show_rule,
      $.string,
      $.markup,
      $.touching,
      $.note,
      $.bare_duration,
      $.tab_note,
      $.chord,
      $.rest,
      $.chord_symbol,
      $.numeral,
      $.figures,
      $.slash,
      $.barline,
      $.label,
      $.beam,
      $.slur,
      $.tie,
      $.attachment,
      $.number,
      $.word,
      $.punctuation,
    ),

    line_comment: _ => token(prec(5, choice(seq('//', /[^\n]*/), seq('%', /[^\n]*/)))),
    block_comment: _ => token(prec(5, seq('/*', /[^*]*\*+([^/*][^*]*\*+)*/, '/'))),

    // ```` ```typst … ``` ````: Typst, up to as many backticks as it starts
    // with (three to five here), so that it can hold blocks of its own.
    typst_block: $ => choice(...[3, 4, 5].map(n => seq(
      alias(token(prec(6, seq('`'.repeat(n), /typst|typ/))), $.typst_fence),
      optional(alias(token.immediate(typstCode(n)), $.typst_code)),
      alias(token.immediate(prec(1, '`'.repeat(n))), $.typst_fence),
    ))),

    // A Roman numeral in `#numerals[ … ]`, written without quotes. Before
    // the commands, which `#iv` looks like; a key (`G:`) and the parentheses
    // of `(V7)` are read apart. A flat has the precedence of the note `b`.
    numeral: _ => choice(
      token(seq(/#*/, NUMERAL)),
      token(prec(2, seq(/bb?/, NUMERAL))),
    ),
    // Figures in `#figured-bass[ … ]`, `<6 4>2`, with the time they take.
    // `< 2 >`, with spaces, is hairpins in a line of dynamics.
    figures: _ => token(seq('<', FIGURE, repeat(seq(/[ \t]+/, FIGURE)), />(0|1|2|4|8|16|32|64|128)?\.*/)),

    // `#name`, `#name(args)`, `#name[body]`, `#name(args)[body][body]`
    command: $ => prec.right(seq(
      field('name', $.command_name),
      optional(field('arguments', $.arguments)),
      repeat(field('body', $.body)),
    )),
    command_name: _ => token(choice(/#[A-Za-z_][A-Za-z0-9_]*(-[A-Za-z0-9_]+)*/, /#[<>!]/)),

    // Before `slur`, which would read `(@horn` of `#cue(@horn)` as a labelled slur.
    arguments: $ => seq(token.immediate(prec(6, '(')), repeat($._argument), ')'),
    _argument: $ => choice(
      $.named_argument,
      $._value,
      ',',
    ),
    named_argument: $ => prec.right(seq(field('name', $.argument_name), optional($._value))),
    // A note value names an option in `#beamgroups(8: 6, 16: 4)`. The space
    // tells it from a ratio, `#tuplet(8:6)`. A percentage names a place,
    // `#dynamic(along: (25%: "poco"))[<]`.
    argument_name: _ => token(prec(2, choice(/[A-Za-z_][A-Za-z0-9_-]*\s*:/, /(8|16|32|64|128)[ \t]*:[ \t]/, /[0-9]+(\.[0-9]+)?%[ \t]*:/))),
    _value: $ => choice(
      $.string,
      $.number,
      $.label,
      $.content,
      $.call,
      $.tuple,
      $.pitch,
      $.word,
      $.operator,
      $.command,
    ),
    // A pitch with an accidental as an argument: `#key(fs)`, `#key(Bf)`. A
    // letter on its own (`d`) reads as a word.
    pitch: _ => token(prec(1, /[a-gA-G](s+|f+|n|[#x]*#[#x]*)/)),
    call: $ => seq(field('name', $.word), $.arguments),
    tuple: $ => seq('(', repeat($._argument), ')'),
    content: $ => seq('[', repeat($._item), ']'),
    operator: _ => token(/[=:+*\/.<>!?'-]+/),

    body: $ => choice(
      seq(token.immediate('['), repeat($._item), ']'),
      // `#dynamic(dashed)[<]`, which no chord can be.
      alias($._hairpin_body, $.hairpin),
    ),
    _hairpin_body: _ => token.immediate(prec(1, /\[[ \t]*[<>](@[A-Za-z0-9_-]+)?[ \t]*\]/)),
    block: $ => seq('[', repeat($._item), ']'),

    let_binding: $ => seq('#let', field('name', $.word), '=', field('value', choice($.block, $.preset))),
    // `#let pressure = line.with(zigzag)`: a line with options of its own.
    preset: $ => seq(field('name', $.word), field('method', $.with), field('arguments', $.arguments)),
    with: _ => token.immediate('.with'),
    include: $ => seq('#include', field('path', $.string)),
    set_rule: $ => prec.right(seq('#set', field('element', $.word), optional(field('arguments', $.arguments)))),
    show_rule: $ => seq(
      '#show',
      optional(field('selector', choice($.word, $.string, $.label, $.call, $.where_selector))),
      ':',
      optional(field('transform', choice($.transform, $.function))),
    ),
    // `#show score: it => { show names: none; it }`, over several lines.
    function: $ => choice(
      seq(field('parameter', alias($._code_start, $.parameter)), repeat($._code), '}'),
      seq(field('parameter', alias($._markup_start, $.parameter)), repeat($._item), ']'),
    ),
    // With the opening bracket, so that `it => upper(it)` is not one of them;
    // `[` only at the end of its line, where `transform` cannot hold the rest.
    _code_start: _ => token(prec(1, /[A-Za-z_][A-Za-z0-9_-]*[ \t]*=>[ \t]*\{/)),
    _markup_start: _ => token(prec(1, /[A-Za-z_][A-Za-z0-9_-]*[ \t]*=>[ \t]*\[[ \t]*\r?\n/)),
    code_block: $ => seq('{', repeat($._code), '}'),
    _code: $ => choice($._value, $.code_block, ',', ';'),
    // `lyrics.where(verse: 2)`: the texts of an element with these fields.
    where_selector: $ => seq(field('element', $.word), field('method', $.where), field('arguments', $.arguments)),
    where: _ => token.immediate('.where'),
    transform: _ => token(prec(-1, /[^\n]+/)),

    string: $ => seq('"', repeat(choice($.escape, token.immediate(prec(1, /[^"\\\n]+/)))), '"'),
    escape: _ => token.immediate(/\\./),
    // `p#[*dolce*]`: a text in Typst markup that touches a dynamic.
    markup: $ => seq('#[', repeat($._item), ']'),
    // A text with the dynamic or hairpin that touches it from behind:
    // `"più"p`, `#[*più*]p`, `p"dolce"<`.
    touching: $ => seq(choice($.string, $.markup), choice(alias($._touching_dynamic, $.dynamic), alias($._touching_hairpin, $.hairpin))),
    _touching_dynamic: _ => token.immediate(prec(3, seq(DYNAMIC, optional(/[<>]/), optional(/@[A-Za-z0-9_-]+/)))),
    _touching_hairpin: _ => token.immediate(prec(3, /[<>](@[A-Za-z0-9_-]+)?/)),

    // c  fs4.  bf,8  e!'2  f#  bb  cv3  c4v3
    note: _ => token(prec(2, /[a-g](s+|f+|n|[#x]+|b+)?[!?]*[',]*(v[1-9][0-9]*)?(0|1|2|4|8|16|32|64|128)?\.*(v[1-9][0-9]*)?/)),
    // `a4 8`: a duration on its own repeats the last note or chord. Higher
    // than `number`, which music never needs for a note value.
    bare_duration: _ => token(prec(1, /(0|1|2|4|8|16|32|64|128)\.*/)),
    // 2v4, xv5 (a duration follows as a number: `2v4 8`)
    tab_note: _ => token(prec(2, /([0-9]+|x)v[1-9][0-9]*/)),
    chord: $ => seq('<', repeat(choice($.note, $.tab_note, $.tie, $.attachment, $.command, $.word, $.number)), $.chord_end),
    chord_end: _ => token(prec(4, />(0|1|2|4|8|16|32|64|128)?\.*/)),
    // A chord symbol in a `#chords[ … ]` line, written without quotes:
    // `Cmaj7`, `Bb7(#9,#11)/F`, `D|C`, `N.C.`. Its tail is made of chord words
    // only, so that ordinary capitalised words (`Blue`) stay words. An optional
    // chord's outer parentheses, `(G7)`, read as brackets: `#key(D)` must stay
    // a command with arguments.
    chord_symbol: _ => token(prec(0, choice(
      /N\.C\.?|NC/,
      seq(CHORD_PART, repeat(seq('|', CHORD_PART))),
    ))),
    rest: _ => token(prec(2, /[rRsS](0|1|2|4|8|16|32|64|128)?\.*(\*[0-9]+)?/)),
    slash: _ => token(prec(1, /\/(0|1|2|4|8|16|32|64|128)?\.*/)),
    barline: _ => token(choice(':|:', ':|', '||', '|.', '|:', '|!', '|')),
    label: _ => token(/@[A-Za-z0-9_][A-Za-z0-9_-]*/),
    beam: $ => seq(choice(token.immediate('['), '['), repeat($._item), ']'),
    slur: _ => token(/[()](@[A-Za-z0-9_-]+)?/),
    tie: _ => '~',

    // What attaches to a note: dynamics, hairpins, bowings, fingerings, articulations.
    attachment: $ => choice($.dynamic, $.hairpin, $.bowing, $.fingering, $.articulation),
    dynamic: _ => token.immediate(prec(3, seq('-', optional('!'), DYNAMIC, optional(/[<>]/), optional(/@[A-Za-z0-9_-]+/)))),
    hairpin: _ => token.immediate(prec(3, /-[<>!](@[A-Za-z0-9_-]+)?/)),
    // `c4-d`, `c4-u`: down-bow, up-bow.
    bowing: _ => token.immediate(prec(3, /-[du]/)),
    fingering: _ => token.immediate(prec(3, /([-^_]\/?(x?[0-9]+|[0-9]+[bd]'*o?s?|[tT][0-9]*|[hRLMm]|dim|c[1-5])((\/x?|x)[0-9tThRL][0-9]*)*)+|\+[pimacex1-5]+/)),
    articulation: _ => token.immediate(prec(1, /[*_>^.-]/)),

    number: _ => token(/[0-9]+(\.[0-9]+)?(pt|mm|cm|in|em|sp|deg|rad|%)?/),
    word: _ => token(/[A-Za-z_À-￿][A-Za-z_À-￿]*('[A-Za-z]+)?(-[A-Za-z_À-￿]+)*/),
    punctuation: _ => token(prec(-1, /[^\s\[\]()"#@|<>~`A-Za-z0-9\/]+|[<>`]/)),
  },
});
