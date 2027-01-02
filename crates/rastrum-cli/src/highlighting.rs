//! Tests of the TextMate grammar: what it highlights, against what the
//! compiler reads. They run the Sublime syntax generated from it (see
//! [`crate::sublime_syntax`]), as Typst does.

use std::ops::Range;
use std::path::{Path, PathBuf};

use rastrum_core::commands::{self, Body, Scope};
use syntect::parsing::{ParseState, ScopeStack, SyntaxDefinition, SyntaxSet, SyntaxSetBuilder};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Highlighter(SyntaxSet);

/// A stretch of text with its innermost scope (`""` for none).
#[derive(Debug)]
struct Token {
    range: Range<usize>,
    scope: String,
}

impl Highlighter {
    fn new() -> Self {
        let json = std::fs::read_to_string(root().join("editors/vscode/syntaxes/rastrum.tmLanguage.json")).unwrap();
        let mut set = SyntaxSetBuilder::new();
        set.add(SyntaxDefinition::load_from_str(&crate::sublime_syntax::generate(&json), true, None).unwrap());
        Highlighter(set.build())
    }

    fn tokens(&self, src: &str) -> Vec<Token> {
        let mut state = ParseState::new(&self.0.syntaxes()[0]);
        let mut stack = ScopeStack::new();
        let mut out: Vec<Token> = vec![];
        let mut line_start = 0;
        for line in src.split_inclusive('\n') {
            let mut at = 0;
            let mut push = |r: Range<usize>, stack: &ScopeStack| {
                if !line[r.clone()].trim().is_empty() {
                    let scope = if stack.len() > 1 { stack.as_slice().last().unwrap().build_string() } else { String::new() };
                    out.push(Token { range: line_start + r.start..line_start + r.end, scope });
                }
            };
            for (i, op) in state.parse_line(line, &self.0).unwrap() {
                push(at..i, &stack);
                at = i;
                stack.apply(&op).unwrap();
            }
            push(at..line.len(), &stack);
            line_start += line.len();
        }
        out
    }

    /// The innermost scope of the first `word` in `src`, with its token.
    fn scope_of(&self, src: &str, word: &str) -> (String, String) {
        let at = src.find(word).unwrap_or_else(|| panic!("no `{word}` in `{src}`"));
        let t = self.tokens(src).into_iter().find(|t| t.range.contains(&at)).unwrap();
        (t.scope, src[t.range].trim().to_string())
    }
}

/// `(source, word, scope)`: the token `word` has a scope that starts with this.
const CASES: &[(&str, &str, &str)] = &[
    // Blocks of Typst.
    ("```typst\n#let a = 1\n```\n#part(flute)[ c4 ]", "typst", "entity.name.type.language"),
    ("```typst\n#let a = 1\n```\n#part(flute)[ c4 ]", "#let a = 1", "meta.embedded.block.typst"),
    ("```typst\n#let a = 1\n```\n#part(flute)[ c4 ]", "c", "variable.parameter.pitch"),
    ("````typ ```ras c4``` g ```` a4", "```ras c4``` g", "meta.embedded.block.typst"),
    ("#part(flute)[ c4^```typst *fine* d``` e4 ]", "*fine* d", "meta.embedded.block.typst"),
    ("#part(flute)[ c4^```typst fin``` g4 ]", "g", "variable.parameter.pitch"),
    // Words of arguments and text are not notes.
    ("#set info(title: [x], subtitle: [D major for Double Bass], composer: [y])", "D major for Double Bass", "string.unquoted.content"),
    ("#set info(title: [Josefin's Waltz], composer: [y])", "composer", "variable.parameter.option"),
    ("#set info(title: [Josefin's Waltz])", "Josefin's Waltz", "string.unquoted.content"),
    ("#set chords(half-diminished: \"slashed-circle-7\")", "chords", "entity.name.type.element"),
    ("#set chords(half-diminished: \"slashed-circle-7\")", "half-diminished", "variable.parameter.option"),
    ("#set page(margin: (left: 10mm, bottom: 5mm))", "bottom", "variable.parameter.option"),
    ("#set page(margin: (left: 10mm, rest: auto))", "auto", "constant.language"),
    ("#set mark(enclosure: circle)", "circle", "support.constant.property-value"),
    ("#part(flute)[ #set note(stem: up) c4 ]", "note", "entity.name.type.element"),
    ("#part(flute)[ #set note(stem: up) c4 ]", "up", "support.constant.property-value"),
    ("#part(flute)[ #note(stem: auto)[ c4 d ] ]", "stem", "variable.parameter.option"),
    ("#show names: none", "names", "entity.name.type.element"),
    ("#show names: none", "none", "constant.language"),
    ("#show @oboe: none", "@oboe", "entity.name.type.label"),
    ("#show \"pizz.\": smallcaps", "smallcaps", "support.constant.property-value"),
    ("#show mark: set text(fill: red) c4", "c", "variable.parameter.pitch"),
    ("#show mark: upper\nc4", "c", "variable.parameter.pitch"),
    ("#show lyrics.where(verse: 2): set text(fill: red) c4", "lyrics", "entity.name.type.element"),
    ("#show lyrics.where(verse: 2): set text(fill: red) c4", "where", "support.function"),
    ("#show lyrics.where(verse: 2): set text(fill: red) c4", "verse", "variable.parameter.option"),
    ("#show lyrics.where(verse: 2): set text(fill: red) c4", "fill", "variable.parameter.option"),
    ("#show lyrics.where(verse: 2): set text(fill: red) b4", "b", "variable.parameter.pitch"),
    ("#show mark.where(text: \"A\"): smallcaps\nc4", "smallcaps", "support.constant.property-value"),
    ("#show mark.where(text: \"A\"): smallcaps\nd4", "d", "variable.parameter.pitch"),
    ("#lyrics[ a #show lyrics: set text(fill: red) bed ]", "fill", "variable.parameter.option"),
    ("#lyrics[ a #show lyrics: set text(fill: red) bed ]", "bed", "string.unquoted.lyric"),
    ("#tempo(4=96)[Allegro [a b] c] d", "Allegro ", "string.unquoted.content"),
    ("#tempo(4=96)[Allegro [a b] c] d", "d", "variable.parameter.pitch"),
    ("#tempo(4=96) d", "d", "variable.parameter.pitch"),
    ("#part(cello, name: \"Cello\")[ c4 ]", "cello", "entity.name.type.label"),
    ("#lyrics(verse: \"1.\")[ glad day ] c", "glad", "string.unquoted.lyric"),
    ("#lyrics[ a- bed ]", "a", "string.unquoted.lyric"),
    ("#chords[ Bb7(#9)/F s2 ]", "Bb7(#9)/F", "string.unquoted.chord"),
    ("#let changes = [ Cmaj7 c8[ d] F ped ] e", "F ped", "string.unquoted.chord"),
    ("#lyrics[ a #lyric(color: red)[bed] c ]", "color", "variable.parameter.option"),
    ("#lyrics[ a #lyric(color: red)[bed] c ]", "bed", "string.unquoted.lyric"),
    ("#lyrics[ a #lyric(color: red)[bed] c ]", "c ", "string.unquoted.lyric"),
    ("#chords[ #chord-symbol(dy: -1)[Bb7(#9)] s1 ]", "dy", "variable.parameter.option"),
    ("#chords[ #chord-symbol(dy: -1)[Bb7(#9)] s1 ]", "Bb7(#9)", "string.unquoted.chord"),
    ("#numerals[ bVI6 s2 vi|G: ii s2 ]", "bVI6", "string.unquoted.numeral"),
    ("#numerals[ bVI6 s2 vi|G: ii s2 ]", "vi|G: ii", "string.unquoted.numeral"),
    ("#numerals[ #ivo7/V 2 ] d", "#ivo7/V", "string.unquoted.numeral"),
    ("#numerals[ #ivo7/V 2 ] d", "d", "variable.parameter.pitch"),
    ("#figured-bass(place: above)[ <b6 4>2 <#>2 ]", "<b6 4>", "string.unquoted.figured-bass"),
    ("#figured-bass(place: above)[ <b6 4>2 <#>2 ]", "<#>", "string.unquoted.figured-bass"),
    ("#let bass = [ <6 4>s2 V7 s2 <f d>2 ]", "<6 4>", "string.unquoted.figured-bass"),
    ("#let bass = [ <6 4>s2 V7 s2 <f d>2 ]", "V7", "string.unquoted.numeral"),
    ("#let bass = [ <6 4>s2 V7 s2 <f d>2 ]", "f", "variable.parameter.pitch"),
    ("c4 #numeral(color: red)[V7] d", "color", "variable.parameter.option"),
    ("c4 #numeral(color: red)[V7] d", "V7", "string.unquoted.numeral"),
    ("c4 #figures[6 [5]] d", "6 ", "string.unquoted.numeral"),
    ("c4 #dynamic(along: (25%: \"poco\", 75%: [_molto_]))[<] d", "75%", "variable.parameter.option"),
    ("c4 #dynamic(along: (25%: \"poco\", 75%: [_molto_]))[<] d", "\"poco\"", "string.quoted.double"),
    ("c4 #dynamic(along: (25%: \"poco\", 75%: [_molto_]))[<] b", "b", "variable.parameter.pitch"),
    ("c4 #dynamic(before: \"più\")[p] d", "before", "variable.parameter.option"),
    ("c4 #dynamic(before: \"più\")[mf] d", "mf", "support.function.dynamic"),
    ("c4#dynamic(before: \"più\")[p] d", "#dynamic", "invalid.illegal"),
    // A text that touches a dynamic.
    ("c4-p\"dolce\" d", "-p", "support.function.dynamic"),
    ("c4-p\"dolce\" d", "\"dolce\"", "string.quoted.double"),
    ("c4-\"più\"f d", "più", "string.quoted.double"),
    ("c4-\"più\"f d", "f", "support.function.dynamic"),
    ("c4-!\"più\"ff d", "ff", "support.function.dynamic"),
    ("c4-p\"dolce\"<@a d", "<", "support.function.dynamic"),
    ("c4-p\"dolce\"<@a d", "@a", "entity.name.tag.span"),
    ("c4-#[*a b*]p d", "*a b*", "string.unquoted.content"),
    ("c4-#[*a b*]p d", "p", "support.function.dynamic"),
    ("c4-p#[_a b_] d", "_a b_", "string.unquoted.content"),
    ("c4-p#[_a b_] d", "d", "variable.parameter.pitch"),
    ("#dynamics[ s2 \"più\"f | s1 ]", "f", "support.function.dynamic"),
    ("#dynamics[ s2 p\"dolce\" | s1 ]", "p", "support.function.dynamic"),
    ("c4^\"a\" d", "d", "variable.parameter.pitch"),
    // Lines of one's own.
    ("#let pressure = line.with(zigzag, text: \"x\")\nc4", "line", "support.function.command"),
    ("#let pressure = line.with(zigzag, text: \"x\")\nc4", "pressure", "variable.other"),
    ("#let pressure = line.with(zigzag, text: \"x\")\nc4", "zigzag", "support.constant.property-value"),
    ("#let pressure = line.with(zigzag, text: \"x\")\nb4", "b", "variable.parameter.pitch"),
    ("#pressure(text: \"more\")[ c4 d ]", "text", "variable.parameter.option"),
    ("#pressure(text: \"more\")[ c4 d ]", "d", "variable.parameter.pitch"),
    // Notes and what is attached to them.
    ("fs4", "s", "constant.character.accidental"),
    ("f#4", "#", "constant.character.accidental"),
    ("ebb4", "bb", "constant.character.accidental"),
    ("c fx d", "x", "constant.character.accidental"),
    ("bff,4", "ff", "constant.character.accidental"),
    ("c ff-p d", "f", "variable.parameter.pitch"),
    ("c ff-ff d", "-ff", "support.function.dynamic"),
    ("#dynamics[ s2 ff | s1 ]", "ff", "support.function.dynamic"),
    ("cs4 d", "4", "constant.numeric.duration"),
    ("c4v3 d", "v3", "constant.numeric.string"),
    ("cv3 d", "v3", "constant.numeric.string"),
    ("<cv3 ev2>4 d", "v2", "constant.numeric.string"),
    ("c4_ d", "_", "keyword.operator.articulation"),
    ("d_ e", "d", "variable.parameter.pitch"),
    ("c4^3 d", "^3", "constant.numeric.fingering"),
    ("c4-4d'' d", "-4d''", "constant.numeric.fingering"),
    ("c4-m d", "-m", "constant.numeric.fingering"),
    ("c4-1 e-x2 f", "-x2", "constant.numeric.fingering"),
    ("<c g>4-1x4 d", "-1x4", "constant.numeric.fingering"),
    ("c4-1 d-/1 e", "-/1", "constant.numeric.fingering"),
    ("<c e>4_/1/3 d", "_/1/3", "constant.numeric.fingering"),
    ("c4-sfzp d", "-sfzp", "support.function.dynamic"),
    ("c4-!f> d", "-!f>", "support.function.dynamic"),
    ("c4 #!f> d", "#!f>", "support.function.dynamic"),
    ("#dynamics[ s2 !f> | s1 ]", "!f>", "support.function.dynamic"),
    ("c4^\"dolce\" d", "dolce", "string.quoted.double.markup"),
    ("<c e~ g-3>4* f", "f", "variable.parameter.pitch"),
    ("<c e~ g-3>4* f", "~", "keyword.operator.tie"),
    ("hh8 bd", "bd", "variable.parameter.pitch.drum"),
    ("#dynamics[ s2 f | s1 ]", "f", "support.function.dynamic"),
    ("#dynamics[ s2 < | s1 ! ]", "<", "support.function.hairpin"),
    // Beside the staves of a part.
    ("#part(piano)[ #staff[ c1 ] #dynamics[ 2 mf 2 ] #staff[ e1 ] ]", "mf", "support.function.dynamic"),
    ("#part(piano)[ #staff[ c1 ] #dynamics[ 2 mf 2 ] #staff[ e1 ] ]", "e", "variable.parameter.pitch"),
    ("/* a /* b */ c */ d", "d", "variable.parameter.pitch"),
    // Touching a command, `(` holds its options; a slur has a space.
    ("g4 #ped(d e)", "(", "punctuation"),
    ("g4 #ped (d e)", "(", "keyword.operator.slur"),
    ("g4 ped (d e)", "(", "keyword.operator.slur"),
    ("g4 #ped(scale: 1.2) d", "scale", "variable.parameter.option"),
    ("g4 #p (d e)", "(", "keyword.operator.slur"),
    ("g4 #dynamic(rotate: 0.2rad)[p] d", "0.2rad", "constant.numeric"),
    ("g4 #fermata(long) d", "long", "support.constant.property-value"),
    ("<c #accidental(dx: -1)[ef]>", "dx", "variable.parameter.option"),
    ("<c #accidental(dx: -1)[g-3 gs]~>4 d", "g", "variable.parameter.pitch"),
    ("<c #accidental(dx: -1)[g-3 gs]~>4 d", "-3", "constant.numeric.fingering"),
    ("<c #notehead(x)[e #accidental(dx: -1)[gs]]>4 d", "g", "variable.parameter.pitch"),
    ("<c #accidental(dx: -1)[ef]>4 d", ">", "punctuation.definition.chord.end"),
    ("<c e #tie(dashed) g>4 d", "#tie", "support.function.command"),
    ("<c e #tie(dashed) g>4 d", "dashed", "support.constant.property-value"),
    ("<c e #tie(dashed) g>4 d", "g", "variable.parameter.pitch"),
    ("<c e #tie g>4 d", "#tie", "support.function.command"),
    ("<c e #tie>4 d", ">", "punctuation.definition.chord.end"),
    ("<c e#tie g>4 d", "#tie", "invalid.illegal"),
    ("#note(color: red)[f4] d", "f", "variable.parameter.pitch"),
    ("#slur(dashed)[ c4 d ]", "dashed", "support.constant.property-value"),
    ("#slur(dashed)[ c4 d ]", "c", "variable.parameter.pitch"),
    ("g4 #line(dashed) d", "dashed", "support.constant.property-value"),
    // A command glued to a note is an error (issue #11).
    ("c4#p", "#p", "invalid.illegal"),
    ("f#p", "#p", "invalid.illegal"),
    ("f##p", "#p", "invalid.illegal"),
    ("fs#p", "#p", "invalid.illegal"),
    ("c4#<", "#<", "invalid.illegal"),
    ("c4#text[a b]", "#text", "invalid.illegal"),
    ("c4#text[a b]", "a b", "string.unquoted.content"),
    ("c4 #p#<", "#<", "invalid.illegal"),
    ("c4fermata", "fermata", "invalid.illegal"),
    ("fs #p", "#p", "support.function.dynamic"),
    ("c4_#markup[a]", "#markup", "support.function.command"),
    // A text may touch its barline, whatever that ends in; a mark may not.
    ("c4 :|#markup[a]", "#markup", "support.function.command"),
    ("c4 |.#markup[a]", "#markup", "support.function.command"),
    ("c4 |!#text(fill: red)[a]", "#text", "support.function.command"),
    ("c4 |:#markup[a]", "|:", "keyword.operator.barline"),
    ("c4 |._#markup[a]", "_", "keyword.operator.placement"),
    ("c4 |.^\"a\" d", "^", "keyword.operator.placement"),
    ("c4 :|-\"a\" d", "a", "string.quoted.double"),
    ("c4 |.#mark[A]", "#mark", "invalid.illegal"),
    ("c4^#fingering-diagram(\"T 1 | Eb\") d", "#fingering-diagram", "support.function.command"),
    ("c4^#fingering-diagram(\"T 1 | Eb\") d", "\"T 1 | Eb\"", "string.quoted.double"),
    ("c4-#fingering-diagram(\"1\", direction: vertical) d", "vertical", "support.constant.property-value"),
    ("c4-#fingering-diagram d e", "#fingering-diagram", "support.function.command"),
    ("#key(d, major)#meter(3/4)", "#meter", "support.function.command"),
];

#[test]
fn highlights_each_construct() {
    let h = Highlighter::new();
    let mut wrong = vec![];
    for (src, word, want) in CASES {
        let (scope, token) = h.scope_of(src, word);
        if !scope.starts_with(want) || token != word.trim() {
            wrong.push(format!("`{word}` in `{src}`: `{token}` is `{scope}`, not `{want}`"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn highlights_every_command() {
    let h = Highlighter::new();
    let mut wrong = vec![];
    let mut check = |src: String, word: &str, want: &[&str]| {
        let (scope, token) = h.scope_of(&src, word);
        if !want.iter().any(|w| scope.starts_with(w)) || token != word {
            wrong.push(format!("`{word}` in `{src}`: `{token}` is `{scope}`"));
        }
    };
    let command = ["support.function", "keyword.control"];
    for n in commands::all_names() {
        let (c, _) = commands::lookup(n).unwrap();
        if commands::DYNAMICS.contains(&n) {
            check(format!("c4 #{n} d"), &format!("#{n}"), &command);
            check(format!("c4-{n} d"), &format!("-{n}"), &["support.function.dynamic"]);
            continue;
        }
        check(format!("c4 #{n} d"), &format!("#{n}"), &command);
        if c.scope != Scope::Structure && n.starts_with(|c: char| c.is_ascii_alphabetic()) && !["set", "show"].contains(&n) {
            check(format!("c4 {n} d"), n, &command);
        }
        if c.is_mark() {
            // Its options are named, mostly. A
            // syllable and a symbol have cases of their own.
            let src = match n {
                "lyric" | "chord-symbol" | "numeral" | "figures" => continue,
                _ => format!("c4 #{n}(color: deadbeef) d"),
            };
            check(src, "deadbeef", &["support.constant.property-value"]);
        } else if c.takes_args() && !["set", "show"].contains(&n) {
            check(format!("c4 #{n}(deadbeef) d"), "deadbeef", &["support.constant.property-value", "entity.name.type.label"]);
        }
        if c.body == Body::Text && !["lyrics", "lyric", "chord-symbol", "numeral", "figures", "dynamic"].contains(&n) {
            check(format!("c4 #{n}[deadbeef] d"), "deadbeef", &["string.unquoted.content"]);
        }
    }
    for d in rastrum_core::instruments::DRUMS.iter().chain(rastrum_core::instruments::HAND_DRUMS) {
        // `open` is also a command, and `cb` a C flat.
        for n in d.names.iter().filter(|n| commands::lookup(n).is_none() && **n != "cb") {
            check(format!("r4 {n}8 r"), n, &["variable.parameter.pitch"]);
        }
    }
    assert!(wrong.is_empty(), "add these to rastrum.tmLanguage.json:\n{}", wrong.join("\n"));
}

/// Every example in the book and in `examples/`: what is highlighted as a
/// note is a note, every note is highlighted as one, and nothing is marked
/// as an error.
#[test]
fn notes_are_what_the_compiler_reads() {
    let h = Highlighter::new();
    let mut sources: Vec<(String, String, PathBuf)> = vec![];
    let mut dirs = vec![root().join("docs"), root().join("examples")];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
            let name = e.display().to_string();
            if e.is_dir() {
                dirs.push(e);
            } else if name.ends_with(".ras") {
                sources.push((name, std::fs::read_to_string(&e).unwrap(), e.parent().unwrap().into()));
            } else if name.ends_with(".typ") {
                let text = std::fs::read_to_string(&e).unwrap();
                for block in text.split("```rastrum\n").skip(1) {
                    sources.push((name.clone(), block.split("```").next().unwrap().to_string(), e.parent().unwrap().into()));
                }
            }
        }
    }
    let (mut checked, mut wrong) = (0, vec![]);
    for (name, src, dir) in &sources {
        let load = |p: &str| std::fs::read_to_string(dir.join(p)).map_err(|e| e.to_string());
        let a = rastrum_core::analysis::analyze(src, &load, &Default::default());
        if a.diagnostics.iter().any(|d| d.is_error()) {
            continue;
        }
        checked += 1;
        let tokens = h.tokens(src);
        let events: Vec<_> = a.events.iter().filter(|e| e.file.is_empty()).collect();
        for t in &tokens {
            let text = &src[t.range.clone()];
            if t.scope.starts_with("invalid") {
                wrong.push(format!("{name}: `{text}` is marked as an error"));
            }
            // Grace notes, variables and notes merged in condensed staves
            // are not events of their own.
            let known = ["#let", "condens", "#grace", "#acciaccatura", "#appoggiatura", "#slashed-grace"].iter().any(|g| src.contains(g));
            if t.scope.starts_with("variable.parameter.pitch") && !known && !events.iter().any(|e| e.kind == "note" && e.start <= t.range.start && t.range.end <= e.end) {
                wrong.push(format!("{name}: `{text}` at {} is not a note", t.range.start));
            }
        }
        for e in events.iter().filter(|e| e.kind == "note") {
            if !src[e.start..].starts_with(|c: char| c.is_ascii_digit() || c == '#') && !tokens.iter().any(|t| t.scope.starts_with("variable.parameter.pitch") && e.start <= t.range.start && t.range.end <= e.end) {
                wrong.push(format!("{name}: the note `{}` is not highlighted", &src[e.start..e.end]));
            }
        }
    }
    assert!(checked > 100, "only {checked} examples compile");
    assert!(wrong.is_empty(), "{} of {checked} examples:\n{}", wrong.len(), wrong.join("\n"));
}
