use super::*;
use crate::midi::export;
use crate::Options;

/// A file with a track of these events, at 480 ticks a quarter.
fn file(tracks: &[Vec<(u64, Vec<u8>)>]) -> Vec<u8> {
    let mut out = b"MThd\0\0\0\x06\0\x01".to_vec();
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend(480u16.to_be_bytes());
    for t in tracks {
        let mut events = t.clone();
        events.sort_by_key(|e| e.0);
        let mut body = vec![];
        let mut now = 0;
        for (at, bytes) in events {
            let d = at - now;
            body.extend([0x80 | (d >> 14 & 0x7f) as u8, 0x80 | (d >> 7 & 0x7f) as u8, (d & 0x7f) as u8]);
            body.extend(bytes);
            now = at;
        }
        body.extend([0, 0xff, 0x2f, 0]);
        out.extend(b"MTrk");
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
    }
    out
}

/// Notes as `(start, length, key)` in ticks.
fn notes(channel: u8, notes: &[(u64, u64, u8)]) -> Vec<(u64, Vec<u8>)> {
    notes.iter().flat_map(|&(at, len, key)| [(at, vec![0x90 | channel, key, 80]), (at + len, vec![0x80 | channel, key, 0])]).collect()
}

fn meta(at: u64, kind: u8, data: &[u8]) -> (u64, Vec<u8>) {
    (at, [&[0xff, kind, data.len() as u8], data].concat())
}

fn problems(src: &str) -> Vec<String> {
    match crate::engrave_project(src, &crate::source::no_loader, &Options::default()) {
        Ok(o) => o.diagnostics.iter().map(|d| d.message.clone()).collect(),
        Err(d) => d.iter().map(|d| d.message.clone()).collect(),
    }
}

/// The source of a file, which must engrave without warnings.
fn read_file(bytes: &[u8]) -> Imported {
    let out = import(bytes).unwrap();
    assert_eq!(problems(&out.source), Vec::<String>::new(), "{}", out.source);
    out
}

fn there_and_back(src: &str) -> String {
    let files = export(src, &crate::source::no_loader, &Options::default()).unwrap().files;
    let out = read_file(&files[0].bytes);
    // It sounds the same again.
    let again = export(&out.source, &crate::source::no_loader, &Options::default()).unwrap().files;
    let sounds = |b: &[u8]| {
        let mut v: Vec<(u64, u8, bool)> = read(b).unwrap().tracks.into_iter().flatten().filter_map(|(t, e)| match e {
            Event::On { key, .. } => Some((t, key, true)),
            // Strokes of drums have no length of their own.
            Event::Off { key, channel } if channel != PERCUSSION => Some((t, key, false)),
            _ => None,
        }).collect();
        v.sort();
        v
    };
    assert!(sounds(&files[0].bytes) == sounds(&again[0].bytes), "{}", out.source);
    out.source
}

/// The source of the parts alone.
fn music(src: &str) -> String {
    src[src.find("#part").unwrap()..].split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_score_comes_back_from_its_file() {
    let src = there_and_back("#set info(title: [Song]) #key(D) #meter(3/4) #tempo(4=90) #part(flute)[ d4 e8 f g4 | a4. b8 c4 | d2.~ | d4 r2 |. ]");
    assert_eq!(src, "#set info(title: [Song])\n#set page(paper: \"a4\")\n#key(D)\n#meter(3/4)\n#tempo(4=90)\n\n#part(flute)[\n  d4 e8 f g4 | a4. b8 c4 | d2.~ | d4 r r |.\n]\n");
}

#[test]
fn tuplets_come_back() {
    let tuplets = |m: &str| music(&there_and_back(&format!("#key(C) #part(flute)[ {m} ]")));
    assert!(tuplets("#tuplet(3)[ c8 d e ] c4 #tuplet(3)[ c4 d e ]").contains("#tuplet(3)[c8 d e] c4 #tuplet(3)[c d e] |."));
    assert!(tuplets("#tuplet(5)[ c16 d e f g ] c4 #tuplet(3, unit: 16)[ c16 d e ] c8 c4").contains("#tuplet(5)[c16 d e f g] c4 #tuplet(3)[c16 d e] c8 c4"));
    assert!(tuplets("#tuplet(3)[ c4 d8 ] #tuplet(3)[ r8 e c ] c2").contains("#tuplet(3)[c4 d8] #tuplet(3)[r e c] c2"));
    tuplets("#tuplet(3)[ c2 d e ] | #tuplet(7:4)[ c16 d e f g a b ] c2.");
    // Across the beats of a bar in 6/8.
    there_and_back("#key(C) #meter(6/8) #part(flute)[ c8 d16 e f8 #tuplet(3, unit: 16)[ g16 a b ] c4 | c4.~ c8 d e ]");
}

#[test]
fn voices_and_hands() {
    let src = there_and_back("#key(C) #part(violin)[ #voices[ e'4 f g a ][ c,1 ] | c1 ]");
    assert!(src.contains("#voices[") && src.contains("e'4 f g a"), "{src}");
    let src = there_and_back("#key(C) #part(piano)[ #staff[ c'4 d <e g> c | c1 ] #staff[ c2 g | <c, g'>1 ] ]");
    assert_eq!(src.matches("#staff[").count(), 2);
    assert!(!src.contains("#voices"), "{src}");
}

#[test]
fn a_pickup_and_other_meters() {
    let src = there_and_back("#key(G) #meter(3/4) #part(oboe)[ #partial(4) d4 | g a b | #meter(6/8) c8 b a g4. | g2. ]");
    assert!(src.contains("#meter(3/4)\n#partial(4)\n"), "{src}");
    assert!(src.contains("#meter(6/8)"), "{src}");
}

#[test]
fn dynamics_that_were_written() {
    let src = there_and_back("#key(C) #part(oboe)[ c4-p d e f | g1-f ]");
    assert!(src.contains("c4-p d e f | g1-f"), "{src}");
    let src = there_and_back("#key(C) #part(piano)[ #staff[ c'1 | d ] #dynamics[ 1-pp | 1-ff ] #staff[ c1 | d ] ]");
    assert!(src.contains("#dynamics["), "{src}");
    // One velocity all through says nothing.
    assert!(!there_and_back("#key(C) #part(oboe)[ c4 d e f ]").contains("-m"));
}

#[test]
fn drums_have_hands_and_feet() {
    let src = music(&read_file(&file(&[notes(9, &[(0, 60, 36), (0, 60, 42), (240, 60, 42), (480, 60, 38), (480, 60, 42), (720, 60, 42), (960, 60, 36), (960, 60, 42), (1200, 60, 42), (1440, 60, 38), (1440, 60, 42), (1680, 60, 42)])])).source);
    assert_eq!(src, "#part(drums)[ #voices[ hh8 hh <sn hh> hh hh hh <sn hh> hh |. ][ bd4 r bd r |. ] ]");
    let out = read_file(&file(&[notes(9, &[(0, 60, 36), (480, 60, 80)])]));
    assert!(out.notes.iter().any(|n| n.contains("General MIDI key 80")), "{:?}", out.notes);
}

#[test]
fn played_music_is_rounded() {
    let mut late = [11i64, -14, 9, 20, -8, 13, -19, 6].iter().cycle();
    let mut n = vec![];
    for (i, key) in [60, 62, 64, 65, 67, 65, 64, 62, 60, 64, 67, 72].iter().enumerate() {
        let len = if i < 8 { 240 } else { 480 };
        let at = if i < 8 { i as i64 * 240 } else { 1920 + (i as i64 - 8) * 480 };
        n.push(((at + 24 + late.next().unwrap()) as u64, (len as f64 * 0.83) as u64, *key));
    }
    let out = read_file(&file(&[notes(0, &n)]));
    assert!(out.notes.iter().any(|n| n.contains("played")));
    assert!(out.notes.iter().any(|n| n.contains("C major")), "{:?}", out.notes);
    assert!(out.source.contains("c,8 d e f g f e d | c4 e g c |."), "{}", out.source);
}

#[test]
fn phrased_notes_have_their_whole_length() {
    // Three fifths of an eighth, four fifths of a quarter.
    let mut n = vec![(0, 384, 67), (720, 144, 62), (960, 384, 67), (1680, 144, 62)];
    n.extend([67, 62, 67, 71, 74].iter().enumerate().map(|(i, k)| (1920 + i as u64 * 240, if i < 4 { 144 } else { 384 }, *k)));
    let src = music(&read_file(&file(&[notes(0, &n)])).source);
    assert!(src.contains("g4 r8 d g4 r8 d | g8 d g b d4 r |."), "{src}");
}

#[test]
fn what_programs_write_by_themselves() {
    // C major over music in D, a marker for every beat, and a tempo that
    // never rests.
    let mut t: Vec<(u64, Vec<u8>)> = vec![meta(0, 0x59, &[0, 0])];
    let line = [62u8, 66, 69, 74, 73, 69, 66, 64];
    t.extend(notes(0, &(0..64).map(|i| (i * 480, 480, line[i as usize % 8])).collect::<Vec<_>>()));
    for i in 0..16u32 {
        t.push(meta(i as u64 * 1920, 6, b"D"));
        t.push(meta(i as u64 * 1920, 0x51, &(500_000 + i % 3 * 9000).to_be_bytes()[1..]));
    }
    let out = read_file(&file(&[t]));
    assert!(out.source.contains("#key(D)"), "{}", out.source);
    assert_eq!((out.source.matches("#mark").count(), out.source.matches("#tempo").count()), (0, 1), "{}", out.source);
    assert_eq!(out.notes.len(), 3, "{:?}", out.notes);
}

#[test]
fn hands_on_channels_of_their_own() {
    let hand = |channel, key| {
        let mut t = notes(channel, &[(0, 1920, key), (1920, 1920, key + 2)]);
        t.push(meta(0, 3, b"Piano"));
        t.push((0, vec![0xc0 | channel, 0]));
        t
    };
    assert_eq!(music(&read_file(&file(&[hand(0, 72), hand(1, 48)])).source).matches("#part").count(), 1);
    // Two pianists in the same range are two.
    assert_eq!(music(&read_file(&file(&[hand(0, 72), hand(1, 71)])).source).matches("#part").count(), 2);
}

#[test]
fn accidentals_lead_on() {
    let line = |keys: &[u8], sig: &[u8]| {
        let mut t = notes(0, &keys.iter().enumerate().map(|(i, k)| (i as u64 * 480, 480, *k)).collect::<Vec<_>>());
        t.push((0, vec![0xc0, 73]));
        t.push(meta(0, 0x59, sig));
        music(&read_file(&file(&[t])).source)
    };
    assert_eq!(line(&[72, 73, 74, 75], &[0, 0]), "#part(flute)[ c4 cs d ef |. ]");
    assert_eq!(line(&[74, 73, 72, 71], &[0, 0]), "#part(flute)[ d4 df c b |. ]");
    // The leading note of A minor, and the third of D flat major.
    assert_eq!(line(&[81, 80, 81, 81], &[0, 1]), "#part(flute)[ a'4 gs a a |. ]");
    assert_eq!(line(&[73, 77, 80, 73], &[0xfb, 0]), "#part(flute)[ d4 f a d, |. ]");
}

#[test]
fn instruments_by_name_and_sound() {
    let named = |name: &str, program: Option<u8>| {
        let mut t = notes(0, &[(0, 1920, 60)]);
        t.extend(program.map(|p| (0, vec![0xc0, p])));
        t.push(meta(0, 3, name.as_bytes()));
        let s = read_file(&file(&[t])).source;
        s[s.find("#part").unwrap()..s.find("[\n").unwrap()].to_string()
    };
    assert_eq!(named("Violin II", Some(40)), "#part(violin, name: \"Violin II\")");
    assert_eq!(named("Track 3", Some(68)), "#part(oboe)");
    assert_eq!(named("Alto", Some(0)), "#part(alto)");
    assert_eq!(named("Bass", Some(33)), "#part(bass-guitar)");
    assert_eq!(named("", Some(48)), "#part(viola)");
    assert_eq!(named("Clarinet in Bb", None), "#part(clarinet, name: \"Clarinet in Bb\")");
}

#[test]
fn every_program_has_an_instrument() {
    for p in PROGRAMS {
        assert!(matches!(p, "strings" | "choir" | "brass") || instruments::lookup(p).is_some_and(|i| i.id == p), "{p}");
    }
    for key in 0..128 {
        if let Some(d) = drum(key) {
            assert!(instruments::lookup_drum(d, 5).is_some(), "{d}");
        }
    }
}

#[test]
fn words_are_sung() {
    let mut t = notes(0, &[(0, 480, 72), (480, 480, 74), (960, 480, 76), (1440, 480, 77)]);
    t.extend([(0, "Hal-"), (480, "le-"), (1440, "lu")].map(|(at, s)| meta(at, 5, s.as_bytes())));
    t.push((0, vec![0xc0, 52]));
    assert!(read_file(&file(&[t])).source.contains("#lyrics[\n    Hal- le- _ lu |\n  ]"));
    // Karaoke files have the words in a track of their own.
    let tune = notes(0, &[(0, 480, 72), (480, 480, 74), (960, 960, 76)]);
    let words = [(0, "\\Good "), (480, "mor"), (960, "ning ")].map(|(at, s)| meta(at, 5, s.as_bytes())).to_vec();
    assert!(read_file(&file(&[words, tune])).source.contains("Good mor- ning |"));
}

#[test]
fn tempos_that_last() {
    let tempo = |at: u64, bpm: u32| meta(at, 0x51, &(60_000_000 / bpm).to_be_bytes()[1..]);
    let mut t = vec![tempo(0, 100), tempo(1920, 80), tempo(2400, 60), tempo(3840, 100), tempo(5760, 132)];
    t.extend(notes(0, &[(0, 1920, 60), (1920, 1920, 60), (3840, 1920, 60), (5760, 1920, 60)]));
    let out = read_file(&file(&[t]));
    assert!(out.source.contains("#tempo(4=100)\n") && out.source.contains("#tempo(4=132)") && !out.source.contains("=60)"), "{}", out.source);
    assert!(out.notes.iter().any(|n| n.contains("ritardandos")));
}

#[test]
fn files_without_music_say_so() {
    assert!(import(&file(&[vec![]])).unwrap_err().contains("no notes"));
    assert!(import(b"RIFFxxxxWAVE").is_err());
    let far = (0..8).map(|i| meta(i << 20, 0x58, &[1, 5, 24, 8])).chain(notes(0, &[((1 << 21) - 1, 10, 60)])).collect::<Vec<_>>();
    assert!(import(&file(&[far])).unwrap_err().contains("bars"));
}

#[test]
fn examples_come_back() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["band", "chorale", "condensed", "features", "leadsheet", "minuet", "orchestra", "polymeter"] {
        // The published crate has no examples beside it.
        let Ok(src) = std::fs::read_to_string(dir.join(name).with_extension("ras")) else { return };
        there_and_back(&src);
    }
}

/// Numbers that are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[test]
fn any_notes_are_written() {
    let mut d = Dice(7);
    for round in 0..100 {
        let grid = [1, 40, 60, 80, 96, 120, 160, 240][d.roll(8) as usize];
        let mut tracks = vec![vec![]];
        for t in 0..1 + d.roll(3) {
            let channel = if d.roll(5) == 0 { 9 } else { t as u8 };
            let mut n = vec![];
            for _ in 0..1 + d.roll(60) {
                n.push((d.roll(9600 / grid) * grid, (1 + d.roll(1 + 1920 / grid)) * grid, 24 + d.roll(80) as u8));
            }
            let mut t = notes(channel, &n);
            t.push((0, vec![0xc0 | channel, d.roll(128) as u8]));
            tracks.push(t);
        }
        for i in 0..d.roll(4) {
            let (num, den) = [(4, 2), (3, 2), (6, 3), (5, 3), (2, 1), (7, 3), (9, 4)][d.roll(7) as usize];
            tracks[0].push((i * 1440, vec![0xff, 0x58, 4, num, den, 24, 8]));
        }
        tracks[0].push(meta(d.roll(5) * 480, 0x59, &[(d.roll(15) as i8 - 7) as u8, d.roll(2) as u8]));
        let bytes = file(&tracks);
        let out = import(&bytes).unwrap();
        // Whether they can be played is another matter.
        let playing = ["outside the usual range", "cannot be played with this tuning", "cuts off a note", "needs the"];
        let p: Vec<String> = problems(&out.source).into_iter().filter(|p| !playing.iter().any(|x| p.contains(x))).collect();
assert!(p.is_empty(), "round {round}: {p:?}\n{}", out.source);
    }
}

#[test]
fn broken_files_are_refused() {
    let good = export("#key(C) #part(flute)[ c4-p d e f #lyrics[ a b c d ] ]", &crate::source::no_loader, &Options::default()).unwrap().files.remove(0).bytes;
    let mut d = Dice(3);
    for _ in 0..3000 {
        let mut b = good.clone();
        for _ in 0..1 + d.roll(4) {
            let at = d.roll(b.len() as u64) as usize;
            b[at] = d.roll(256) as u8;
        }
        b.truncate(b.len() - d.roll(3) as usize * d.roll(30) as usize);
        let _ = import(&b);
    }
    for b in [&b""[..], b"MThd", b"RIFF", b"MThd\0\0\0\x06\0\0\0\x01\0\0"] {
        assert!(import(b).is_err());
    }
}
