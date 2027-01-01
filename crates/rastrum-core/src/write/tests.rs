use super::*;
use crate::model::Score;
use crate::Options;

fn d(n: u32, dots: u8) -> Duration {
    Duration { log: Duration::denominator_to_log(n).unwrap(), dots }
}

fn p(name: &str) -> Pitch {
    let step = "cdefgab".find(&name[..1]).unwrap() as u8;
    let octave = name[name.len() - 1..].parse().unwrap();
    Pitch::new(step, crate::pitch::parse_alter(&name[1..name.len() - 1]).unwrap_or(0), octave)
}

fn n(name: &str, value: u32) -> Item {
    Item::Event(Event::note(name.split('+').map(|x| Tone::new(p(x))).collect(), d(value, 0)))
}

fn marked(i: Item, marks: &[&str]) -> Item {
    match i {
        Item::Event(e) => Item::Event(Event { marks: marks.iter().map(|m| m.to_string()).collect(), ..e }),
        i => i,
    }
}

fn piece(bars: usize, parts: Vec<Part>) -> Piece {
    Piece { bars: vec![Bar::default(); bars], parts, ..Piece::default() }
}

/// The score the source makes, which must have nothing to report.
fn read(src: &str) -> Score {
    let parsed = crate::parse(src, &crate::source::no_loader);
    let mut diags = parsed.diags.clone();
    let opts = Options::default();
    let style = crate::resolve_style(&parsed.doc, &parsed.sources, &opts, &mut diags);
    let score = crate::model::build(&parsed.sources, &parsed.doc, &opts, &style, &mut diags);
    assert!(diags.is_empty(), "{src}\n{:?}", diags.iter().map(|d| &d.message).collect::<Vec<_>>());
    (*score).clone()
}

fn pitches(s: &Score, staff: usize, voice: usize) -> Vec<String> {
    s.staves[staff].voices[voice].events.iter().flat_map(|e| &e.heads).map(|h| h.pitch.name()).collect()
}

#[test]
fn notes_are_written_against_the_key_and_the_note_before() {
    let mut x = piece(2, vec![Part::new("violin", "violin", vec![Staff::new(vec![vec![
        vec![n("d4", 4), n("fs4", 8), n("fn4", 8), n("fs6", 2)],
        vec![n("cs3+e3+cs5", 2), n("d3", 2)],
    ]])])]);
    x.keys = vec![(Frac::ZERO, Key { tonic: p("d4"), mode: Mode::Major })];
    let src = source(&x);
    assert_eq!(src, "#key(D)\n#meter(4/4)\n\n#part(violin)[\n  d,4 f8 fn f''2 | <c,,, e c''>2 d |\n]\n");
    assert_eq!(pitches(&read(&src.replace("violin", "sketch")), 0, 0), ["d4", "fs4", "f4", "fs6", "cs3", "e3", "cs5", "d3"]);
}

#[test]
fn empty_bars_are_counted_and_marks_for_all_parts_stand_together() {
    let mut x = piece(8, vec![Part::new("flute1", "flute", vec![Staff::new(vec![vec![vec![n("c5", 1)], vec![], vec![Item::Event(Event::bar_rest())], vec![n("d5", 1)]]])])]);
    x.bars[7].barline = Barline("|.");
    x.bars[4].time = Some(TimeSpec::Fraction(3, 4));
    x.bars[4].len = Some(Frac::new(1, 4));
    x.bars[4].pickup = true;
    x.marks = vec![(Frac::ZERO, "#tempo(4=60)".into()), (Frac::int(1), "#mark".into()), (Frac::new(5, 4), "#mark".into())];
    let src = source(&x);
    assert_eq!(src, "#meter(4/4)\n#tempo(4=60)\n\n#global[\n  S | #mark 4 #mark 2. | S*2 |\n  #meter(3/4) #partial(4) S |\n]\n\n#part(flute1)[\n  c1 | R*2 | d1 |\n  R*4 |.\n]\n");
    let s = read(&src);
    assert_eq!(s.measures.len(), 8);
    assert_eq!(s.measures[4].len, Frac::new(1, 4));
    assert_eq!(s.marks.len(), 3);
}

#[test]
fn voices_are_written_where_there_are_several() {
    let first = vec![vec![n("c5", 1)], vec![n("e5", 2), marked(n("f5", 2), &["~"])], vec![n("f5", 1)], vec![n("c4", 1)]];
    let second = vec![vec![], vec![n("c4", 1)], vec![], vec![]];
    let src = source(&piece(4, vec![Part::new("violin", "violin", vec![Staff::new(vec![first, second])])]));
    assert!(src.contains("  c1 |\n  #voices[\n    e2 f~ |\n  ][\n    c,1 |\n  ]\n  f1 | c,1 |\n"), "{src}");
    let s = read(&src);
    assert_eq!(pitches(&s, 0, 0), ["c5", "e5", "f5", "f5", "c4"]);
    assert_eq!(pitches(&s, 0, 1), ["c4"]);
}

#[test]
fn a_voice_that_waits_has_spacers() {
    let src = source(&piece(3, vec![Part::new("viola", "viola", vec![Staff::new(vec![vec![vec![n("c4", 1)], vec![], vec![n("d4", 1)]], vec![vec![n("e3", 1)], vec![n("f3", 1)], vec![]]])])]));
    let s = read(&src);
    assert!(src.contains("c1 | S |"), "{src}");
    assert_eq!((pitches(&s, 0, 0), pitches(&s, 0, 1)), (vec!["c4".into(), "d4".into()], vec!["e3".into(), "f3".into()]));
}

#[test]
fn tuplets_graces_and_marks_read_back() {
    let triplet = Item::Tuplet { num: 3, den: 2, unit: None, options: vec![], items: vec![n("c5", 8), n("d5", 8), n("e5", 8)] };
    let nested = Item::Tuplet { num: 9, den: 8, unit: Some(d(16, 0)), options: vec![], items: (0..9).map(|_| n("g5", 16)).collect() };
    let grace = Item::Grace { slash: true, notes: vec![Event::note(vec![Tone::new(p("b5"))], d(8, 0))] };
    let last = marked(n("c5", 4), &["fermata", "(", "-p", "~", "*", "-3", "^\"dolce\"", "-<"]);
    let bar = vec![triplet, nested, grace, last];
    let src = source(&piece(2, vec![Part::new("violin", "violin", vec![Staff::new(vec![vec![bar, vec![marked(n("c5", 2), &[]), marked(n("d5", 2), &[")", "-!f"])]]])])]));
    assert!(src.contains("#tuplet(3)[c8 d e] #tuplet(9:8, unit: 16)[g16 g"), "{src}");
    assert!(src.contains("#acciaccatura[b8] c,4*-3^\"dolce\"-p-<~( fermata |"), "{src}");
    let s = read(&src);
    let v = &s.staves[0].voices[0];
    assert_eq!((v.tuplets.len(), v.slurs.len(), v.hairpins.len()), (2, 1, 1));
}

#[test]
fn marks_beside_the_music_keep_their_time() {
    let t = Frac::new;
    let dynamics = Line {
        command: "#dynamics".into(),
        marks: vec![(t(1, 12), "-<".into()), (t(1, 2), "-f".into()), (t(9, 4), "^\"dolce\"".into())],
        attached: true,
    };
    let chords = Line { command: "#chords".into(), marks: vec![(t(0, 1), "C".into()), (t(1, 2), "G7".into()), (t(1, 1), "Am".into())], attached: false };
    let bar = |name| vec![n(name, 1)];
    let staff = Staff { lines: vec![dynamics, chords], ..Staff::new(vec![vec![bar("c5"), bar("d5"), bar("e5")]]) };
    let src = source(&piece(3, vec![Part::new("oboe", "oboe", vec![staff])]));
    assert!(src.contains("#tuplet(3)[8 4-<] 4 2-f | S | 4 2.^\"dolce\" |"), "{src}");
    assert!(src.contains("C 2 G7 2 | Am S |"), "{src}");
    let s = read(&src);
    let at = |f: &dyn Fn(&crate::model::Event) -> bool| s.staves[0].voices.iter().flat_map(|v| &v.events).find(|e| f(e)).unwrap().time;
    assert_eq!(at(&|e| !e.dynamics.is_empty()), t(1, 2));
    assert_eq!(at(&|e| !e.texts.is_empty()), t(9, 4));
}

#[test]
fn text_is_read_back_as_it_was() {
    for x in ["Op. 5 #2", "a [b] *c* _d_ $1 <x> @y ~ `z`", "1. Allegro", "- so", "= x // y", "a--b...", "\\"] {
        let m = markup(x);
        assert_eq!(crate::musicxml::plain_text(&m), x, "{m}");
    }
    assert_eq!(string("say \"hi\" \\"), "\"say \\\"hi\\\" \\\\\"");
    let of = |a: &str, h| syllable(a, h);
    assert_eq!((of("Glo", true), of("a b", false), of("", false)), ("Glo-".into(), "\"a b\"".into(), "\"\"".into()));
}

#[test]
fn keys_name_their_mode_by_case() {
    let k = |s: &str, mode| key(Key { tonic: p(s), mode });
    assert_eq!((k("ef4", Mode::Major), k("cs4", Mode::Minor), k("d4", Mode::Dorian), key(Key::open())), ("#key(Ef)".into(), "#key(cs)".into(), "#key(d dorian)".into(), "#key(none)".into()));
}

#[test]
fn lengths_are_note_values() {
    assert_eq!(values(Frac::new(5, 8)).unwrap().iter().map(|v| value(*v)).collect::<Vec<_>>(), ["2", "8"]);
    assert_eq!(values(Frac::new(3, 1)).unwrap(), [d(0, 1)]);
    assert!(values(Frac::new(1, 12)).is_none());
}
