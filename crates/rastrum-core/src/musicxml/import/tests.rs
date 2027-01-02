use super::*;

fn exported(source: &str) -> String {
    let out = crate::musicxml::export(source, &|p: &str| Err(p.to_string()), &crate::Options::default()).unwrap_or_else(|d| panic!("{:?}\n{source}", d.iter().map(|d| &d.message).collect::<Vec<_>>()));
    out.files[0].xml.clone()
}

fn imported(xml: &str) -> Imported {
    let i = import(xml.as_bytes()).unwrap();
    let wrong: Vec<String> = crate::check(&i.source).into_iter().filter(|d| d.code != "W0004").map(|d| d.message).collect();
    assert!(wrong.is_empty(), "{wrong:?}\n{}", i.source);
    i
}

/// A score of one part with these measures, for a part list entry.
fn score(entry: &str, measures: &str) -> String {
    format!(r#"<score-partwise version="4.0"><part-list><score-part id="P1">{entry}</score-part></part-list><part id="P1">{measures}</part></score-partwise>"#)
}

const START: &str = "<attributes><divisions>4</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>";

fn note(pitch: &str, duration: u32, value: &str, more: &str) -> String {
    let (step, octave) = pitch.split_at(1);
    format!("<note><pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>{duration}</duration><voice>1</voice><type>{value}</type>{more}</note>")
}

/// The music of the only part, without the lines round it.
fn music(i: &Imported) -> String {
    let body = &i.source[i.source.find("#part(").unwrap()..];
    body.lines().skip(1).map(str::trim).take_while(|l| *l != "]").collect::<Vec<_>>().join(" ")
}

/// Export, import and export again: nothing is lost.
fn there_and_back(source: &str) {
    let first = exported(source);
    let back = imported(&first);
    assert!(back.notes.is_empty(), "{:?}", back.notes);
    // The page is written in the import, and so the titles on it are.
    let music = |x: &str| x[x.find("<part-list>").unwrap()..].to_string();
    let (a, b) = (music(&first), music(&exported(&back.source)));
    if a != b {
        let (l, r) = a.lines().zip(b.lines()).find(|(l, r)| l != r).unwrap_or_default();
        panic!("{l}\n{r}\n{}", back.source);
    }
}

#[test]
fn old_style_multi_bar_rests_come_back() {
    let score = |set: &str, n: u32| format!("#set rests(multi-rest-style: \"old-style\"{set})\n#part(violin)[ c4 d e f | R*{n} | c1 |. ]");
    let (short, long) = (score("", 5), score(", old-style-limit: 12", 12));
    assert!(exported(&short).contains(r#"<multiple-rest use-symbols="yes">5</multiple-rest>"#));
    // Past the limit it is an H-bar.
    assert!(exported(&score("", 12)).contains("<multiple-rest>12</multiple-rest>"));
    there_and_back(&short);
    there_and_back(&long);
    assert!(imported(&exported(&long)).source.contains("old-style-limit: 12"));
}

#[test]
fn a_score_comes_back_as_it_was() {
    for s in [
        include_str!("../../../../../examples/band.ras"),
        include_str!("../../../../../examples/chorale.ras"),
        include_str!("../../../../../examples/leadsheet.ras"),
        include_str!("../../../../../examples/minuet.ras"),
        include_str!("../../../../../examples/orchestra.ras"),
        include_str!("../../../../../examples/world.ras"),
    ] {
        there_and_back(s);
    }
}

#[test]
fn a_staff_that_starts_with_another_clef_comes_back() {
    for s in [
        "#part(cello)[ #clef(tenor) c4 d e f | g1 |. ]",
        "#part(violin)[ #clef(bass) c4 d e f | g1 |. ]",
        "#part(piano)[ #staff[ #clef(bass) #voices[ g4 a b c ][ c,2 d ] | c1 |. ] #staff[ #clef(treble) c1 | d |. ] ]",
        "#part(violin)[ #clef(bass) #grace[d8] c1 | R |. ]",
    ] {
        there_and_back(s);
    }
    let i = imported(&exported("#part(violin)[ #clef(bass) c4 d e f | g1 |. ]"));
    assert_eq!(music(&i), "#clef(bass) c4 d e f | g1 |.");
}

#[test]
fn what_is_on_the_notes_comes_back() {
    for s in [
        "#part(violin)[ c4*-p( d->) e2 fermata | #tuplet(3)[c8 d e] #tuplet(5)[c16 d e f g] c4-< d-! | #grace[d8] c1 trill |. ]",
        "#key(Bf) #meter(6/8) #part(clarinet)[ bf4. c | #meter(3/4) d8[ e f g] a4~ | a2. |. ]",
        "#part(piano)[ #staff[ #voices[ g''4 a b c ][ c,2 d ] | c1 ] #staff[ c4 d <e g>2 | #clef(treble) c1 ] ]",
        "#part(violin)[ c4 d e f |: g1 | #volta(1) a1 :| #volta(2) b1 |. ]",
        "#part(guitar)[ c4 e g c | #tab(show: tab) e1 ]",
        "#partial(4) #part(flute)[ c4 | d4 e f g | a2. |. ]",
    ] {
        there_and_back(s);
    }
}

#[test]
fn texts_beside_objects_come_back() {
    for (music, back) in [
        ("c4-\"più\"p d-f\"dolce\" e-\"sub.\"p\"espr.\" f", r#"c4-"più"p d-f"dolce" e-"sub."p"espr." f"#),
        ("c4 #dynamic(before: \"poco\", after: \"molto\")[<] d e-! f", r#"c4 #dynamic(before: "poco", after: "molto")[<] d e-! f"#),
        ("c4 #line(dashed, before: \"a\", after: \"b\") d e #endline f", r#"c4 #line(dashed, text: "a", end-text: "b") d e #endline f"#),
        ("c4 #ped(before: \"con\", after: \"sempre\") d e #pedup(after: \"senza\") f", r#"c4 #ped(before: "con", after: "sempre") d e #pedup(after: "senza") f"#),
    ] {
        let source = format!("#part(violin)[ {music} |. ]");
        there_and_back(&source);
        let i = imported(&exported(&source));
        assert!(i.source.contains(back), "{back}\n{}", i.source);
    }
    // Bold words, and words that have nothing to do with the dynamic.
    let of = |types: &str| {
        let d = format!("<direction placement='below'>{types}</direction>");
        music(&imported(&score("<part-name>Oboe</part-name>", &format!("<measure number='1'>{START}{d}{}</measure>", note("C5", 16, "whole", "")))))
    };
    let dynamic = "<direction-type><dynamics><p/></dynamics></direction-type>";
    assert_eq!(of(&format!("<direction-type><words font-weight='bold'>più</words></direction-type>{dynamic}")), "c1-#[*più*]p |");
    assert_eq!(of(&format!("{dynamic}</direction><direction placement='below'><direction-type><words>dolce</words></direction-type>")), r#"c1_"dolce"-p |"#);
}

#[test]
fn texts_of_objects_are_written() {
    let x = exported("#part(violin)[ #slur(before: \"a1\", along: \"a2\", after: \"a3\")[ c4 d e f ] | c4 #slide(before: \"b1\", along: \"b2\") g #slide(out: down, after: \"b3\") <c e>2 #vline(before: \"c1\", after: \"c2\") |: #volta(1, before: \"d1\", after: \"d2\") g1 :| #count(1, before: \"e1\", after: \"e2\")[ a1 | b ] |. ]");
    for t in [">a1<", ">a2<", ">a3<", ">b1 b2<", ">b3<", ">c1<", ">c2<", ">d1 1. d2<", ">e1 (1)<", ">(2) e2<"] {
        assert!(x.contains(t), "{t}");
    }
}

#[test]
fn lyrics_stop_with_their_verse() {
    let word = |n: u32, t: &str| format!(r#"<lyric number="{n}"><syllabic>single</syllabic><text>{t}</text></lyric>"#);
    let bars = format!(
        "<measure number='1'>{START}{}{}</measure><measure number='2'>{}{}</measure>",
        note("C4", 8, "half", &(word(1, "Oh") + &word(2, "Ah"))),
        note("D4", 8, "half", &(word(1, "come") + &word(2, "yes"))),
        note("E4", 8, "half", &word(1, "all")),
        note("F4", 8, "half", "")
    );
    let i = imported(&score("<part-name>Soprano</part-name>", &bars));
    assert!(i.source.contains("  #lyrics[\n    Oh come | all |\n  ]\n  #lyrics[\n    Ah yes |\n  ]\n"), "{}", i.source);
}

#[test]
fn players_of_transposing_instruments_keep_their_part() {
    let xml = |t: &str| {
        let start = START.replace("</attributes>", &format!("{t}</attributes>"));
        score("<part-name>Clarinet</part-name>", &format!("<measure number='1'>{start}{}</measure>", note("D5", 16, "whole", "")))
    };
    let at = |t: &str| imported(&xml(t));
    let in_b = at("<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>");
    assert!(in_b.source.contains("#part(clarinet, name: \"Clarinet\")[\n  c1") && !in_b.source.contains("#transpose"), "{}", in_b.source);
    assert!(at("<transpose><diatonic>-2</diatonic><chromatic>-3</chromatic></transpose>").source.contains("#part(clarinet-a, "));
    // Without a word on it, the score is at concert pitch.
    let concert = at("");
    assert!(concert.source.contains("#transpose(concert)") && concert.source.contains("  d1"), "{}", concert.source);
    assert!(concert.notes.is_empty(), "{:?}", concert.notes);
}

#[test]
fn lengths_as_played_are_written_as_values() {
    let bar = format!(
        "<measure number='1'>{}<note><pitch><step>F</step><octave>5</octave></pitch><duration>2966</duration><voice>1</voice></note>{}</measure><measure number='2'>{}</measure>",
        START.replace("<divisions>4<", "<divisions>768<"),
        note("F4", 96, "32nd", ""),
        note("C5", 3072, "whole", "")
    );
    let i = imported(&score("<part-name>Violin</part-name>", &bar));
    let m = music(&i);
    assert!(m.starts_with("f'") && m.ends_with("~ f32 f, | c'1 |"), "{m}");
    assert!(!i.source.contains("#bar-length") && i.notes.is_empty(), "{}", i.source);
}

#[test]
fn a_bar_split_by_a_repeat_is_one_bar() {
    let bars = format!(
        "<measure number='1'>{START}{}<barline location='right'><repeat direction='backward'/></barline></measure><measure number='X1' implicit='yes'>{}</measure>",
        note("C5", 12, "half", "<dot/>"),
        note("D5", 4, "quarter", "")
    );
    assert_eq!(music(&imported(&score("<part-name>Oboe</part-name>", &bars))), "c2. :| d4 |");
}

#[test]
fn beams_that_brackets_cannot_write_are_left_out() {
    let third = |p: &str, beam: &str, t: &str| note(p, 2, "eighth", &format!("<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification><beam number='1'>{beam}</beam>{t}"));
    let edge = |k: &str| format!("<notations><tuplet type='{k}'/></notations>");
    let bars = format!(
        "<measure number='1'>{}{}{}{}{}{}{}</measure>",
        START.replace("<divisions>4<", "<divisions>6<"),
        third("C5", "begin", &edge("start")),
        third("D5", "continue", ""),
        third("E5", "continue", &edge("stop")),
        note("F5", 3, "eighth", "<beam number='1'>continue</beam>"),
        note("G5", 3, "eighth", "<beam number='1'>end</beam>"),
        note("C5", 12, "half", "")
    );
    assert_eq!(music(&imported(&score("<part-name>Oboe</part-name>", &bars))), "#tuplet(3)[c8 d e] f g c,2 |");
}

#[test]
fn scores_by_measure() {
    let bar = format!("<measure number='1'>{START}{}</measure>", note("C5", 16, "whole", ""));
    let by_part = score("<part-name>Flute</part-name>", &bar);
    let time = by_part.replace("score-partwise", "score-timewise").replace("<part id=\"P1\"><measure number='1'>", "<measure number='1'><part id=\"P1\">").replace("</measure></part>", "</part></measure>");
    assert_eq!(imported(&time).source, imported(&by_part).source);
}

#[test]
fn what_is_left_out_is_told() {
    let trem = note("C5", 16, "whole", "<notations><ornaments><tremolo>3</tremolo></ornaments></notations>");
    let i = imported(&score("<part-name>Flute</part-name>", &format!("<measure number='7'>{START}{trem}</measure>")));
    assert_eq!(i.notes, ["1 tremolo (bar 7 of Flute)"]);
}

#[test]
fn the_page_is_that_of_the_file() {
    let on = |layout: &str| {
        let xml = score("<part-name>Flute</part-name>", &format!("<measure number='1'>{START}{}</measure>", note("C5", 16, "whole", "")));
        let first = imported(&xml.replace("<part-list>", &format!("{layout}<part-list>"))).source;
        first.lines().next().unwrap().to_string()
    };
    assert_eq!(on(""), r#"#set page(paper: "a4")"#);
    let letter = "<defaults><scaling><millimeters>7</millimeters><tenths>40</tenths></scaling><page-layout><page-height>HH</page-height><page-width>WW</page-width></page-layout></defaults>";
    assert_eq!(on(&letter.replace("HH", "1596.6").replace("WW", "1233.7")), r#"#set page(paper: "us-letter")"#);
    assert_eq!(on(&letter.replace("HH", "1200").replace("WW", "1697")), r#"#set page(paper: "a4", flipped: true)"#);
}

#[test]
fn what_is_no_music_is_an_error() {
    for bad in ["", "hello", "<html/>", "<score-partwise>", "<?xml version='1.0'?><opus/>"] {
        assert!(import(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn string_tunings_come_back() {
    for (tuning, strings) in [("preset: solo", "Fs1 B1 E2 A2"), ("preset: drop-d", "D1 A1 D2 G2")] {
        let xml = exported(&format!("#key(d, major)\n#part(double-bass)[ #tuning({tuning}) d4 f a d |. ]"));
        let back = imported(&xml).source;
        assert!(back.contains(&format!("#tuning(strings: \"{strings}\") d4 f a d")), "{back}");
    }
}
