use super::performance::{Note, Performance, UNSWELLED};
use super::*;
use crate::pitch::Frac;

fn play(src: &str) -> Performance {
    let none = |p: &str| Err(format!("no file {p}"));
    match performances(src, &none, &Options::default()) {
        Ok((mut p, _)) => p.remove(0).3,
        Err(d) => panic!("{:?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()),
    }
}

fn notes(p: &Performance) -> Vec<Note> {
    p.tracks[0].notes.clone()
}

/// `key@start+length`, in quarters.
fn show(p: &Performance) -> String {
    let q = |f: Frac| (f * Frac::int(4)).to_string();
    notes(p).iter().map(|n| format!("{}@{}+{}", n.key, q(n.start), q(n.end - n.start))).collect::<Vec<_>>().join(" ")
}

fn keys(p: &Performance) -> Vec<u8> {
    notes(p).iter().map(|n| n.key).collect()
}

fn velocities(p: &Performance) -> Vec<u8> {
    notes(p).iter().map(|n| n.velocity).collect()
}

#[test]
fn notes_sound_at_concert_pitch() {
    assert_eq!(show(&play("#part(clarinet)[ c4 d <e g>2 ]")), "72@0+1 74@1+1 76@2+2 79@2+2");
    assert_eq!(keys(&play("#part(clarinet)[ c4 ]")), keys(&play("#part(violin)[ c4 ]")));
    // Written an octave higher than they sound.
    assert_eq!(keys(&play("#part(guitar)[ e2 ]")), keys(&play("#part(guitar)[ #ottava(1) e2 ]")));
}

#[test]
fn ties_and_tuplets() {
    assert_eq!(show(&play("#part(flute)[ c4 d2.~ | d2 #tuplet(3)[ c4 d e ] ]")), "72@0+1 74@1+5 72@6+2/3 74@20/3+2/3 76@22/3+2/3");
    // Only the note that is tied goes on.
    assert_eq!(show(&play("#part(piano)[ <c e~>2 <c e> ]")), "72@0+2 76@0+4 72@2+2");
}

#[test]
fn repeats_and_endings() {
    assert_eq!(keys(&play("#part(flute)[ c1 |: d | #volta(1) e :| #volta(2) f | g ]")), [72, 74, 76, 74, 77, 79]);
    assert_eq!(keys(&play("#part(flute)[ c1 :| d |: e :| f ]")), [72, 72, 74, 76, 76, 77]);
    assert_eq!(keys(&play("#part(flute)[ c1 | #volta[1.–3.] d :| #volta(4) e ]")), [72, 74, 72, 74, 72, 74, 72, 76]);
    // A tie into both endings.
    assert_eq!(show(&play("#part(flute)[ |: c1~ | #volta(1) c :| #volta(2) c |. ]")), "72@0+8 72@8+8");
}

#[test]
fn jumps() {
    let of = |global: &str| keys(&play(&format!("#global[ {global} ] #part(flute)[ c1 | d | e | f | g ]")));
    assert_eq!(of("1*2 \"Fine\" 1*3 \"D.C. al Fine\""), [72, 74, 76, 77, 79, 72, 74, 76]);
    assert_eq!(of("1 1^\"Fine\" 1*2 1^\"D.C. al Fine\""), [72, 74, 76, 77, 79, 72, 74]);
    assert_eq!(of("1 #segno 1^\"To Coda\" 1 1^\"D.S. al Coda\" #coda 1"), [72, 74, 76, 77, 74, 79]);
}

#[test]
fn meters_follow_the_bars_as_played() {
    // The pickup, and the bar that the repeat divides.
    let p = play("#meter(3/4) #part(flute)[ #partial(4) c4 | d e f | g2 :| a4 | b2. | #meter(2/2) c1 ]");
    assert_eq!(p.meters[0], (Frac::ZERO, 1, 4));
    assert_eq!(p.meters[1], (Frac::new(1, 4), 3, 4));
    assert_eq!(p.meters.last().unwrap().1, 2);
}

#[test]
fn loudness() {
    assert_eq!(velocities(&play("#part(piano)[ c4 d-p e f-f ]")), [80, 49, 49, 96]);
    assert_eq!(velocities(&play("#part(piano)[ c4-p-< d e f | g1-f ]")), [49, 61, 73, 84, 96]);
    assert_eq!(velocities(&play("#part(piano)[ c4-p d> e-sfz f ]")), [49, 65, 96, 49]);
    // Both hands go by dynamics written in one.
    let p = play("#part(piano)[ #staff[ c1-p ] #staff[ c1 ] ]");
    assert_eq!(velocities(&p), [49, 49]);
    let p = play("#part(piano)[ #staff[ c1 | d ] #dynamics[ 1-pp | 1-ff ] #staff[ c1 | d ] ]");
    assert_eq!(velocities(&p), [33, 33, 112, 112]);
}

#[test]
fn held_notes_swell() {
    let t = &play("#part(violin)[ c1-p-< | d1-f | e ]").tracks[0];
    let loud = |i: usize, level: u8| t.notes[i].velocity as f64 * level as f64 / UNSWELLED as f64;
    assert!((loud(0, t.swells[0].1) - 49.0).abs() < 1.0);
    let last = t.swells.iter().rev().find(|s| s.0 < Frac::int(1)).unwrap();
    assert!(loud(0, last.1) > 92.0);
    assert_eq!(t.swells.last().unwrap(), &(Frac::int(1), UNSWELLED));
    assert_eq!(t.notes[1].velocity, 96);
    // A piano's notes die away by themselves.
    assert!(play("#part(piano)[ c1-p-< | d1-f ]").tracks[0].swells.is_empty());
    assert!(play("#part(violin)[ c1-p | d1-f ]").tracks[0].swells.is_empty());
}

#[test]
fn articulations_and_ornaments() {
    assert_eq!(show(&play("#part(flute)[ c4* d_ e staccatissimo f ]")), "72@0+1/2 74@1+1 76@2+1/4 77@3+1");
    assert_eq!(show(&play("#key(d) #part(flute)[ d4 mordent e prall ]")), "74@0+1/8 72@1/8+1/8 74@1/4+3/4 76@1+1/8 77@9/8+1/8 76@5/4+3/4");
    let p = play("#part(flute)[ c4 #trill(upper: sharp) ]");
    assert_eq!(keys(&p), [72, 75, 72, 75, 72, 75, 72]);
    assert_eq!(p.tracks[0].notes.last().unwrap().end, Frac::new(1, 4));
    // Grace notes are on the beat.
    assert_eq!(show(&play("#part(flute)[ #grace[ d8 ] c2 ]")), "74@0+1/2 72@1/2+3/2");
}

#[test]
fn tempos_and_fermatas() {
    let p = play("#tempo(4.=60) #meter(6/8) #part(flute)[ c4. d fermata | #tempo[Allegro] e2. ]");
    assert_eq!(p.tempos, [(Frac::ZERO, 90.0), (Frac::new(3, 8), 45.0), (Frac::new(3, 4), 198.0)]);
}

#[test]
fn drums_and_programs() {
    let p = play("#part(drums)[ <bd hh>4 sn ]");
    assert_eq!(p.tracks[0].notes.iter().map(|n| (n.key, n.percussion)).collect::<Vec<_>>(), [(36, true), (42, true), (38, true)]);
    assert!(p.tracks[0].programs.is_empty());
    let p = play("#part(violin)[ c4 d^\"pizz.\" e f^\"arco\" ]");
    assert_eq!(p.tracks[0].programs, [(Frac::ZERO, 40), (Frac::new(1, 4), 45), (Frac::new(3, 4), 40)]);
    let p = play("#part(flute)[ c1 | #instrument-change(piccolo) d1 ]");
    assert_eq!(p.tracks[0].programs, [(Frac::ZERO, 73), (Frac::int(1), 72)]);
}

#[test]
fn pedals_and_verses() {
    let p = play("#part(piano)[ c4 ped d ped e pedup f ]");
    let q = |n, d| Frac::new(n, d);
    assert_eq!(p.tracks[0].pedals, [(q(0, 1), true), (q(1, 4), false), (q(9, 32), true), (q(1, 2), false)]);
    let p = play("#part(soprano)[ c2 d :| #lyrics[ La- la ] #lyrics[ Do re ] ]");
    assert_eq!(p.tracks[0].lyrics.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["La-", "la", "Do", "re"]);
}

#[test]
fn only_what_is_played_sounds() {
    // Neither cues, ossias, the tablature under the notes nor slashes.
    let p = play("#part(oboe)[ #cue(@flute)[R] c1 ] #part(flute)[ e1 | d ]");
    assert_eq!(keys(&p), [72]);
    assert_eq!(keys(&play("#part(guitar)[ #tab(show: both) e4 /2. ]")).len(), 1);
    // Bar repeats do.
    assert_eq!(keys(&play("#part(flute)[ c1 | bar-repeat | d ]")), [72, 72, 74]);
}

#[test]
fn files_are_read_as_written() {
    use super::file::{read, Event, TICKS};
    let none = |p: &str| Err(format!("no file {p}"));
    let src = "#set info(title: [Duo]) #key(ef) #tempo(4=100) #part(flute)[ e4 f g2 ] #part(drums)[ sn4 ]";
    let files = export(src, &none, &Options::default()).unwrap().files;
    let c = read(&files[0].bytes).unwrap();
    assert_eq!((c.format, c.ticks, c.tracks.len()), (1, TICKS as u32, 3));
    let has = |t: usize, at: u64, e: Event| assert!(c.tracks[t].contains(&(at, e.clone())), "{e:?} in {:?}", c.tracks[t]);
    has(0, 0, Event::Tempo(600_000));
    has(0, 0, Event::Meter(4, 4));
    has(0, 0, Event::Key { fifths: -6, minor: true });
    has(0, 0, Event::Text { kind: 3, text: "Duo".into() });
    has(1, 0, Event::Program { channel: 0, program: 73 });
    has(1, 960, Event::On { channel: 0, key: 77, velocity: 80 });
    has(1, 1920, Event::Off { channel: 0, key: 77 });
    has(2, 0, Event::On { channel: 9, key: 38, velocity: 80 });
}

#[test]
fn large_scores_share_channels() {
    use super::file::{read, Event};
    let ids = ["flute", "piccolo", "oboe", "clarinet", "bassoon", "horn", "trumpet", "trombone", "tuba", "timpani", "harp", "violin", "viola", "cello", "double-bass"];
    let part = |id: &str| format!("#part({id})[ c1 ]\n");
    let src: String = ids.iter().map(|i| part(i)).chain(["violin2".to_string(), "flute2".into()].iter().map(|i| part(i))).collect();
    let none = |p: &str| Err(format!("no file {p}"));
    let c = read(&export(&src, &none, &Options::default()).unwrap().files[0].bytes).unwrap();
    let channel = |t: usize| c.tracks[t].iter().find_map(|e| if let Event::On { channel, .. } = e.1 { Some(channel) } else { None }).unwrap();
    assert_eq!(channel(1), channel(17));
    assert_eq!(channel(12), channel(16));
    assert!((1..=15).all(|t| channel(t) != 9));
    assert!(!c.tracks.iter().flatten().any(|e| matches!(e.1, Event::Port(_))));
}
