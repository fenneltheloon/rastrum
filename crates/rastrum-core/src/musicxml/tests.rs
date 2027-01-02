use super::*;

fn export_with(src: &str, opts: serde_json::Value) -> Vec<MusicXmlFile> {
    let none = |p: &str| Err(format!("no file {p}"));
    match export(src, &none, &serde_json::from_value(opts).unwrap()) {
        Ok(x) => x.files,
        Err(d) => panic!("{:?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()),
    }
}

/// The file without the space between its elements.
fn xml(src: &str) -> String {
    squash(&export_with(src, serde_json::json!({}))[0].xml)
}

fn squash(xml: &str) -> String {
    xml.lines().map(str::trim_start).collect()
}

/// The elements `name`, whole.
fn all<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut out = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        rest = &rest[i..];
        if !rest[open.len()..].starts_with([' ', '>', '/']) {
            rest = &rest[open.len()..];
            continue;
        }
        let tag = rest.find('>').unwrap();
        let end = if rest[..tag].ends_with('/') { tag + 1 } else { rest.find(&close).unwrap() + close.len() };
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}

/// The text of the elements `name`.
fn texts(xml: &str, name: &str) -> Vec<String> {
    all(xml, name).iter().map(|e| e[e.find('>').unwrap() + 1..e.rfind("</").unwrap_or(e.len())].to_string()).collect()
}

/// The notes as `C#4:2`, rests as `r:1`, of the first part.
fn notes(xml: &str) -> String {
    let one = |n: &&str| {
        let get = |k: &str| texts(n, k).pop();
        let alter = match get("alter").as_deref() {
            Some("1") => "#",
            Some("-1") => "b",
            None => "",
            Some(a) => panic!("{a}"),
        };
        let pitch = get("step").map_or("r".into(), |s| format!("{s}{alter}{}", get("octave").unwrap()));
        format!("{}{pitch}:{}", if n.contains("<chord/>") { "+" } else { "" }, get("duration").unwrap_or("0".into()))
    };
    all(all(xml, "part")[0], "note").iter().map(one).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_score_has_its_titles_parts_and_measures() {
    let x = xml("#set info(title: \"A & B\", composer: \"C. Clavier\") #key(g, major) #meter(3/4) #part(flute)[ g'4 f8. r16 e4~ | e2. ] #part(cello)[ g,2. | r4 d'2 |. ]");
    assert!(x.contains("<work-title>A &amp; B</work-title>"));
    assert!(x.contains("<creator type=\"composer\">C. Clavier</creator>"));
    assert_eq!(texts(&x, "part-name"), ["Flute", "Violoncello"]);
    assert_eq!(texts(&x, "instrument-sound"), ["wind.flutes.flute", "strings.cello"]);
    assert_eq!(all(&x, "measure").len(), 4);
    assert!(x.contains("<divisions>4</divisions><key><fifths>1</fifths><mode>major</mode></key><time><beats>3</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef>"));
    assert_eq!(notes(&x), "G5:4 F#5:3 r:1 E5:4 E5:12");
    assert!(x.contains("<tie type=\"start\"/>") && x.contains("<tied type=\"stop\"/>"));
    assert_eq!(all(&x, "bar-style"), ["<bar-style>light-heavy</bar-style>"; 2]);
    assert!(all(&x, "beam").is_empty());
}

#[test]
fn a_tie_of_a_chord_note_keeps_its_options() {
    // Hidden, it is gone at both ends, and the other ties stay.
    let x = xml("#part(piano)[ #staff[ <c' e #tie(hide: true) g #tie(placement: below)>2 <c e g> ] #staff[ R ] ]");
    assert_eq!(x.matches("<tie type=\"start\"/>").count(), 2);
    assert_eq!(x.matches("<tied type=\"start\"").count(), 1);
    assert_eq!(x.matches("<tied type=\"stop\"/>").count(), 1);
    assert!(x.contains("orientation=\"under\""));
}

#[test]
fn harp_pedals_are_the_whole_setting_in_pedal_order() {
    let x = xml("#part(harp)[ #staff[ #pedals(\"d cs b | e f g a\") cs4 d e f | r2 #pedals(\"cn bf\") r2 | c1 ] #staff[ R1*3 ] ]");
    let settings = all(&x, "harp-pedals");
    assert_eq!(settings.len(), 2);
    for (s, alters) in settings.iter().zip([["0", "1", "0", "0", "0", "0", "0"], ["0", "0", "-1", "0", "0", "0", "0"]]) {
        assert_eq!(texts(s, "pedal-step"), ["D", "C", "B", "E", "F", "G", "A"]);
        assert_eq!(texts(s, "pedal-alter"), alters);
    }
    // Between the staves; the change in the middle of its bar.
    assert_eq!(x.matches("<direction placement=\"below\"><direction-type><harp-pedals>").count(), 2);
    let change = x.rfind("<harp-pedals>").unwrap();
    assert!(x[..change].matches("<rest/>").count() == 1);
    // Without a setting, the one the engraving works out.
    let x = xml("#key(ef, major) #meter(3/4) #part(harp)[ #staff[ g4 an b ] #staff[ e,2. ] ]");
    assert_eq!(texts(all(&x, "harp-pedals")[0], "pedal-alter"), ["0", "0", "-1", "-1", "0", "0", "0"]);
}

#[test]
fn silent_pedal_changes_are_not_written_but_count() {
    let x = xml("#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c1 | #pedals(\"fs\", show: none) fs | #pedals(\"cs\") cs ] #staff[ R1*3 ] ]");
    let settings = all(&x, "harp-pedals");
    assert_eq!(settings.len(), 2);
    assert_eq!(texts(settings[1], "pedal-alter"), ["0", "1", "0", "0", "1", "0", "0"]);
}

#[test]
fn an_organs_pedal_staff_is_outside_the_brace() {
    let organ = |set: &str, staves: usize| xml(&format!("{set} #part(organ)[ {} ]", "#staff[ c1 ]".repeat(staves)));
    let brace = |a: u8, b: u8| format!("<part-symbol top-staff=\"{a}\" bottom-staff=\"{b}\">brace</part-symbol>");
    assert_eq!(all(&organ("", 2), "part-symbol"), [brace(1, 2)]);
    let x = organ("", 3);
    assert_eq!(all(&x, "part-symbol"), [brace(1, 2)]);
    assert!(all(&x, "part-group").is_empty());
    assert_eq!(all(&organ("", 5), "part-symbol"), [brace(1, 2), brace(3, 4)]);
    assert_eq!(texts(&organ("#set barlines(connect: all)", 3), "group-barline"), ["yes"]);
    assert_eq!(all(&xml("#part(piano)[ #staff[ c1 ] #staff[ c1 ] ]"), "part-symbol"), [brace(1, 2)]);
    // An ossia staff between its manuals is within the brace.
    let x = xml("#part(organ)[ #staff[ c1 ] #staff[ #ossia[ d1 ] c1 ] #staff[ c1 ] ]");
    assert_eq!(all(&x, "part-symbol"), [brace(1, 3)]);
}

#[test]
fn texts_beside_dynamics_and_along_spanners_are_words() {
    let x = xml("#part(violin)[ c4 #dynamic(before: \"più\", after: [_dolce_])[p] #dynamic(before: \"poco\", along: (50%: \"molto\"))[<] d e f-f #line(before: \"un\", text: \"poco\", after: \"tempo\")[ c4 d e f ] ]");
    assert_eq!(texts(&x, "words"), ["poco", "più", "dolce", "molto", "un poco", "tempo"]);
}

#[test]
fn a_hand_bracket_is_named() {
    let x = xml("#set hand(labels: bracket)\n#part(piano)[ c4 lh d ]");
    assert!(x.contains("<other-technical smufl=\"keyboardPlayWithLH\">l.h.</other-technical>"), "{x}");
}

#[test]
fn a_fingering_diagram_is_a_fingering_in_words() {
    let x = xml("#part(flute)[ c''2_#fingering-diagram(\"T 12/3 gs | 1 Eb\") d ]");
    assert!(x.contains("<fingering placement=\"below\">T 12/3 G♯|1 E♭</fingering>"), "{x}");
}

#[test]
fn organ_registration_and_drawbars_are_words() {
    let x = xml("#part(organ)[ #staff[ #registration(sw: \"Gedackt 8'\", ped: \"Subbass 16'\") #manual(sw) c1 | #stops(add: \"Trumpet 8'\", off: \"Mixture IV\") d | #stops[Gen. 4] e ] #staff[ R1*3 ] #staff[ R1*3 ] ]");
    let words = texts(&x, "words");
    let line = words.join("|");
    for w in ["Gedackt 8′", "Subbass 16′", "Trumpet 8′", "Mixture IV", "Gen. 4"] {
        assert!(line.contains(w), "{w} in {line}");
    }
    // The division's name is bold, its stops are not.
    assert!(x.contains("font-weight=\"bold\">Sw.</words>"), "{line}");
    assert!(all(&x, "direction").iter().all(|d| d.contains("placement=\"above\"")));

    // One block, in a frame; the jamb's drawn knobs have a plus.
    let src = "#set registration(enclosure: box) #part(organ)[ #staff[ #registration(sw: \"Oboe 8'\", ped: \"Subbass 16'\", placement: system) c1 | #stop-jamb(sw: \"+Oboe 8', Flute 4'\", ped: \"+Subbass 16'\", couplers: \"+Sw/Ped\") c ] #staff[ R1*2 ] #staff[ R1*2 ] ]";
    let x = &export_with(src, serde_json::json!({}))[0].xml;
    let blocks = all(x, "direction");
    assert_eq!(blocks.len(), 2, "{x}");
    assert_eq!(texts(blocks[0], "words"), ["Sw.", " Oboe 8′\n", "Ped.", " Subbass 16′"]);
    assert!(blocks[0].contains("system=\"only-top\"") && blocks[0].contains("enclosure=\"rectangle\""));
    assert_eq!(texts(blocks[1], "words"), ["Sw.", " +Oboe 8′, Flute 4′\n", "Ped.", " +Subbass 16′\n", "+Sw./Ped."]);
    assert!(!blocks[1].contains("enclosure") && !blocks[1].contains("only-top"));

    let x = xml("#part(drawbar-organ)[ #staff[ #drawbars(\"88 8000 000\") c1 | #drawbars(\"00 8080 000\", manual: lower) d ] #staff[ R1*2 ] ]");
    assert_eq!(texts(&x, "words"), ["88 8000 000", "Lower: 00 8080 000"]);
}

#[test]
fn transposing_parts_are_written_or_at_concert_pitch() {
    let src = "#key(c, major) #part(clarinet)[ c4 e g b ]";
    let of = |t: &str| squash(&export_with(src, serde_json::json!({ "transpose": t }))[0].xml);
    let x = of("written");
    assert_eq!(notes(&x), "D5:1 F#5:1 A5:1 C#6:1");
    assert!(x.contains("<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>"));
    assert!(x.contains("<fifths>2</fifths>"));
    let x = of("concert");
    assert_eq!(notes(&x), "C5:1 E5:1 G5:1 B5:1");
    assert!(x.contains("<concert-score/>") && !x.contains("<transpose>"));
    assert!(x.contains("<for-part><part-transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></part-transpose></for-part>"));
}

#[test]
fn notes_have_what_is_written_on_them() {
    let x = xml("#part(violin)[ c4> d* #text[dolce] e( f) | #tuplet(3)[ g8 a b ] c4 trill c2 fermata ]");
    for part in ["<accent", "<staccato", "<slur ", "<trill-mark", "<fermata", ">dolce</words>", "<actual-notes>3</actual-notes><normal-notes>2</normal-notes>", "<tuplet type=\"start\"", "<beam number=\"1\">continue</beam>"] {
        assert!(x.contains(part), "{part}: {x}");
    }
    assert_eq!(x.matches("<slur type=\"start\"").count(), 1);
    assert_eq!(x.matches("<slur type=\"stop\"").count(), 1);
}

#[test]
fn voices_share_a_measure() {
    let x = xml("#part(piano)[ #staff[ #voices[ g'2 a ][ c4 d e f ] ] #staff[ <c, e g>1 ] ]");
    assert_eq!(x.matches("<staves>2</staves>").count(), 1);
    assert_eq!(all(&x, "backup").len(), 2);
    assert!(x.contains("<chord/>"));
    let voices = |s: &str| all(&x, "note").iter().filter(|n| n.contains(&format!("<staff>{s}</staff>"))).map(|n| texts(n, "voice")[0].clone()).collect::<std::collections::BTreeSet<_>>().len();
    assert_eq!((voices("1"), voices("2")), (2, 1));
}

#[test]
fn chord_symbols_stand_before_their_notes() {
    let x = xml("#part(guitar)[ #chords[ C s2 Am7/G s2 | N.C. s1 ] e2 e | f1 ]");
    assert_eq!(texts(&x, "kind"), ["major", "minor-seventh", "none"]);
    assert!(x.contains("<bass><bass-step>G</bass-step></bass>"));
    // The second is written between the notes, without moving in time.
    assert!(all(&x, "measure")[0].contains("</note><harmony"), "{x}");
    assert!(!all(&x, "measure")[0].contains("<forward>"));
}

#[test]
fn roman_numerals_are_numerals_in_their_keys() {
    let x = xml("#key(c, major) #part(cello)[ #numerals[ I 2 V6/5/V 2 | vi|G: ii 2 V7(b9) 2 | bVI 2 \"T\" 2 | a: viio7 1 ] c2 fs | a d, | af g | gs1 ]");
    let h = all(&x, "harmony");
    assert_eq!(h.len(), 7);
    assert_eq!(h[0], "<harmony placement=\"below\"><numeral><numeral-root text=\"I\">1</numeral-root></numeral><kind text=\"\">major</kind></harmony>");
    // An applied chord, then what it is applied to.
    assert_eq!((texts(h[1], "numeral-root"), texts(h[1], "kind"), texts(h[1], "inversion")), (vec!["5".into(), "5".into()], vec!["dominant".into(), "major".into()], vec!["1".to_string()]));
    // Both readings of a pivot chord; the new key holds after it.
    assert!(!h[2].contains("numeral-key"));
    assert!(h[3].contains("<numeral-key><numeral-fifths>1</numeral-fifths><numeral-mode>major</numeral-mode></numeral-key>"));
    assert!(h[4].contains("<numeral-key print-object=\"no\"><numeral-fifths>1<"));
    assert!(h[4].contains("<kind text=\"7(♭9)\">dominant</kind><degree print-object=\"no\"><degree-value>9</degree-value><degree-alter>-1</degree-alter><degree-type>add</degree-type></degree>"));
    assert!(h[5].contains("<numeral-root text=\"VI\">6</numeral-root><numeral-alter>-1</numeral-alter>"));
    // The raised seventh of a minor key.
    assert!(h[6].contains("<numeral-root text=\"vii\">7</numeral-root><numeral-alter print-object=\"no\">1</numeral-alter><numeral-key><numeral-fifths>0</numeral-fifths><numeral-mode>minor<"));
    assert!(h[6].contains("<kind text=\"°7\">diminished-seventh</kind>"));
    assert_eq!(texts(&x, "words"), ["T"]);
}

#[test]
fn figures_stand_before_their_notes_with_their_time() {
    let x = xml("#part(cello)[ #figured-bass[ <6 b5>2 <4>4 <3>4 | 2 <7 #>2 | <- _>1 | \"tasto solo\" 2 <6\\ (4+)>2 ] c2 d | c1 | c | c2 d ]");
    let f = all(&x, "figured-bass");
    assert_eq!(f[0], "<figured-bass placement=\"below\"><figure><figure-number>6</figure-number></figure><figure><prefix>flat</prefix><figure-number>5</figure-number></figure></figured-bass>");
    let time = |s: &str| texts(s, "duration").pop();
    assert_eq!((time(f[1]), time(f[2])), (Some("1".into()), Some("1".into())));
    // The first figures under the whole note come at its second half.
    assert!(f[3].contains("print-object=\"no\"") && time(f[3]) == Some("2".into()) && time(f[4]) == Some("2".into()), "{f:?}");
    assert!(f[4].contains("<figure-number>7</figure-number><extend type=\"start\"/>") && f[4].contains("<figure><prefix>sharp</prefix></figure>"));
    assert!(f[5].contains("<figure><extend type=\"stop\"/></figure><figure/>"));
    assert!(f[6].contains("<suffix>back-slash</suffix>") && f[6].contains("<suffix>plus</suffix><level parentheses=\"yes\"/>"));
    assert!(x.contains("<words font-style=\"italic\">tasto solo</words>"));
    assert!(!x.contains("<forward>") && !x.contains("<backup>"));
    assert!(x.contains("</figured-bass><note"));
}

#[test]
fn analysis_is_written_on_the_staff_that_shows_it() {
    let src = "#numerals[ I 1 ] #figured-bass[ <6>1 ] #part(flute)[ c1 ] #part(piano)[ #staff[ e1 ] #staff[ c1 ] ]";
    let x = xml(src);
    let parts = all(&x, "part");
    assert!(!parts[0].contains("numeral") && !parts[0].contains("figure"));
    assert!(parts[1].contains("</kind><staff>2</staff></harmony><figured-bass"), "{x}");
    assert!(xml(&format!("#show numerals: none\n#set figured-bass(system: top) {src}")).matches("placement=\"above\"").count() == 1);
}

#[test]
fn drums_are_unpitched_instruments() {
    let x = xml("#part(drums)[ hh8 hh sn4 bd2 ]");
    assert_eq!(all(&x, "unpitched").len(), 4);
    assert!(!x.contains("<pitch>"));
    assert_eq!(all(&x, "score-instrument").len(), 3);
    assert_eq!(all(&x, "midi-unpitched").len(), 3);
    assert!(x.contains("<sign>percussion</sign>"));
}

#[test]
fn tab_staves_have_strings_and_frets() {
    let x = xml("#part(guitar)[ e4 g b e ]");
    assert_eq!(all(&x, "staff-tuning").len(), 6);
    assert!(x.contains("<sign>TAB</sign>"));
    let tab: Vec<_> = all(&x, "note").into_iter().filter(|n| n.contains("<staff>2</staff>")).collect();
    assert_eq!(tab.len(), 4);
    assert!(tab.iter().all(|n| n.contains("<string>") && n.contains("<fret>")));
}

#[test]
fn repeats_and_endings_are_barlines() {
    let x = xml("#part(flute)[ |: c1 | #volta(1) d1 :| #volta(2) e1 |. ]");
    assert_eq!(all(&x, "repeat"), ["<repeat direction=\"forward\"/>", "<repeat direction=\"backward\"/>"]);
    let endings = all(&x, "ending");
    assert_eq!(endings.len(), 4, "{endings:?}");
    assert!(endings[0].contains("type=\"start\"") && endings[1].contains("type=\"stop\""));
}

#[test]
fn a_bar_that_lasts_longer_than_the_others_is_as_long_in_all() {
    // Three bars of 4/4 and four of 3/4 meet once.
    let x = xml("#part(flute)[ #meter(3/4) c4 d e | f e d | e f g | c,2. ] #part(cello)[ #meter(4/4) c1 | a, | f ]");
    assert_eq!(all(&x, "measure").len(), 2);
    assert_eq!(x.matches("<barline location=\"middle\">").count(), 3 + 2);
}

#[test]
fn movements_are_files() {
    let src = "#movement(allegro, title: \"Allegro assai\")[ #part(flute)[ c1 ] ] #movement(title: \"Adagio\")[ #part(flute)[ d1 ] ]";
    let files = export_with(src, serde_json::json!({}));
    assert_eq!(files.iter().map(MusicXmlFile::suffix).collect::<Vec<_>>(), ["-1-allegro", "-2-adagio"]);
    assert!(files[1].xml.contains("<movement-number>2</movement-number>") && files[1].xml.contains("<movement-title>Adagio</movement-title>"));
    let one = export_with(src, serde_json::json!({ "movements": ["2"] }));
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].movement, Some(2));
}

#[test]
fn part_scores_and_condensed_players_have_parts_of_their_own() {
    let src = "#set condense(enabled: true) #part(flute1, instrument: flute)[ c1 ] #part(flute2, instrument: flute)[ a1 ]";
    let of = |o| squash(&export_with(src, o)[0].xml);
    assert_eq!(all(&of(serde_json::json!({})), "score-part").len(), 2);
    assert_eq!(notes(&of(serde_json::json!({ "part": "flute2" }))), "A4:4");
}

#[test]
fn a_score_without_music_gives_no_file() {
    assert!(export_with("#set info(title: \"Soon\")", serde_json::json!({})).is_empty());
    let none = |p: &str| Err(format!("no file {p}"));
    assert!(export("#part(flute)[ c4 #nosuch ]", &none, &Options::default()).is_err());
}

/// The time each measure takes, checked note by note: no voice goes over the
/// end of the measure or before its start, and the writing ends at its end.
#[test]
fn measures_of_the_examples_add_up() {
    for (name, src) in [
        ("band", include_str!("../../../../examples/band.ras")),
        ("chorale", include_str!("../../../../examples/chorale.ras")),
        ("features", include_str!("../../../../examples/features.ras")),
        ("leadsheet", include_str!("../../../../examples/leadsheet.ras")),
        ("orchestra", include_str!("../../../../examples/orchestra.ras")),
        ("polymeter", include_str!("../../../../examples/polymeter.ras")),
        ("world", include_str!("../../../../examples/world.ras")),
    ] {
        let x = xml(src);
        let lengths = |part: &str| -> Vec<f64> {
            let mut divisions = 1.0;
            all(part, "measure")
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    if let Some(d) = texts(m, "divisions").first() {
                        divisions = d.parse().unwrap();
                    }
                    let (mut at, mut end) = (0i64, 0);
                    let mut rest = *m;
                    while let Some(d) = rest.find("<duration>") {
                        let n: i64 = rest[d + 10..].split('<').next().unwrap().parse().unwrap();
                        let before = &rest[..d];
                        at += if before.ends_with("<backup>") { -n } else if before[before.rfind("<note").unwrap_or(0)..].contains("<chord/>") { 0 } else { n };
                        assert!(at >= 0, "{name}, measure {}", i + 1);
                        end = end.max(at);
                        rest = &rest[d + 10..];
                    }
                    assert_eq!(at, end, "{name}, measure {}", i + 1);
                    end as f64 / divisions
                })
                .collect()
        };
        let parts: Vec<Vec<f64>> = all(&x, "part").into_iter().map(lengths).collect();
        assert!(parts.iter().all(|p| *p == parts[0]), "{name}: {parts:?}");
    }
}

#[test]
fn movements_name_their_files() {
    assert_eq!(movement_suffix(None, None, None), "");
    assert_eq!(movement_suffix(Some(2), None, None), "-2");
    assert_eq!(movement_suffix(Some(2), Some("adagio"), Some("Adagio")), "-2-adagio");
    assert_eq!(movement_suffix(Some(3), None, Some("Rondo: Allegro, ma non troppo")), "-3-rondo-allegro-ma-non-troppo");
}

#[test]
fn harmonics_say_what_each_notehead_is() {
    let count = |src: &str| {
        let out = xml(src);
        ["sounding-pitch", "base-pitch", "touching-pitch"].map(|p| out.matches(&format!("<{p}/>")).count())
    };
    // D7 is on an open string; C7 is a stopped note and a touched one.
    assert_eq!(count("#part(violin)[ #harmonic[c''2 d] ]"), [1, 1, 1]);
    assert_eq!(count("#part(harp)[ #staff[ #harmonic[c1] ] #staff[ R ] ]"), [0, 1, 0]);
}
