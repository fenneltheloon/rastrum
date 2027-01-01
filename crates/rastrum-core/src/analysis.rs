//! What editors need to know about a score, beyond its diagnostics: where
//! each note and rest is written, which bar it is in, its pitch and duration.
//!
//! The language server builds its inlay hints (bar numbers, pitches with
//! octaves, durations carried over from the note before) and its hovers
//! from this. It runs the parse and evaluate phases only, so it costs the
//! same as `rastrum check`.

use serde::Serialize;

use crate::ast::Span;
use crate::diagnostic::Diagnostic;
use crate::model::{EvKind, Score};
use crate::pitch::Pitch;
use crate::source::{Loader, Sources};
use crate::Options;

/// The result of [`analyze`].
#[derive(Clone, Debug, Default, Serialize)]
pub struct Analysis {
    /// The same diagnostics as [`crate::check_project_with`].
    pub diagnostics: Vec<Diagnostic>,
    /// Every note, rest and other event written in the source, in score
    /// order (movement, staff, voice, time). Events added by Rastrum (cues
    /// copied from other parts, a blank template's bars) are left out.
    pub events: Vec<EventInfo>,
}

/// One event of the score and where it is written.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EventInfo {
    /// File (relative to the main file's folder; "" for the main file).
    pub file: String,
    /// Byte range in that file.
    pub start: usize,
    pub end: usize,
    /// Line and column (in characters, from 1) of `start`.
    pub line: usize,
    pub column: usize,
    /// The movement it belongs to, from 1 (0 in a work without movements).
    pub movement: usize,
    /// The part's label (`violin1`).
    pub part: String,
    /// The staff of the part, and the voice of the staff, from 1.
    pub staff: usize,
    pub voice: usize,
    /// The bar number as printed (a pickup is bar 0).
    pub bar: i32,
    /// True for the first event of its bar in its voice.
    pub bar_start: bool,
    /// Where in the bar it starts, in beats of the time signature, from 1
    /// (`1`, `2`, `2+1/2`).
    pub beat: String,
    /// `note`, `rest`, `bar-rest`, `spacer`, `bar-repeat` or `slash`.
    pub kind: &'static str,
    /// The pitches as written in the source (concert pitch), lowest first:
    /// `F♯4`.
    pub pitches: Vec<String>,
    /// Written pitches, when the part transposes (empty when the same).
    pub written: Vec<String>,
    /// How each harmonic is played: `on C5, touched at F5, sounds C7`.
    pub harmonics: Vec<String>,
    /// The duration: `4` (quarter), `8.` (dotted eighth), `0` (breve).
    pub duration: String,
    /// The duration in words: `dotted eighth`.
    pub duration_name: String,
    /// The written note was split into tied notes (at a barline, or to show
    /// the beats); this is the first of them, and `duration` is its own.
    pub split: bool,
}

/// Parse and evaluate a project (no layout), for editors.
pub fn analyze(src: &str, loader: Loader, opts: &Options) -> Analysis {
    crate::glyphs::with_font(crate::music_font(opts), || analyze_in_font(src, loader, opts))
}

fn analyze_in_font(src: &str, loader: Loader, opts: &Options) -> Analysis {
    let parsed = crate::parse(src, loader);
    let (doc, sources, mut diags) = (&parsed.doc, &parsed.sources, parsed.diags.clone());
    if diags.iter().any(|d| d.is_error()) {
        return Analysis { diagnostics: diags, events: vec![] };
    }
    let opts = &opts.with_template(doc);
    if opts.template.as_deref() != Some("blank") {
        crate::check_no_music(doc, sources, &mut diags);
    }
    let mut events = vec![];
    if !doc.movements.is_empty() {
        for (i, score) in crate::work::scores(doc, sources, opts, &mut diags) {
            collect(&score, sources, i, &mut events);
        }
    } else {
        crate::check_outputs(doc, sources, &mut diags);
        let style = crate::resolve_style(doc, sources, opts, &mut diags);
        crate::check_music_font(doc, &style, sources, opts, &mut diags);
        let score = crate::model::build(sources, doc, opts, &style, &mut diags);
        crate::check_long_output(doc, &score, sources, opts, &mut diags);
        collect(&score, sources, 0, &mut events);
    }
    Analysis { diagnostics: diags, events }
}

fn collect(score: &Score, sources: &Sources, movement: usize, out: &mut Vec<EventInfo>) {
    // Each voice's events; a divided section's music, written on several
    // staves, once; and the divisions merged into chords.
    let mut lists: Vec<(&crate::model::Part, usize, usize, &[crate::model::Event])> = vec![];
    for st in &score.staves {
        for (vi, v) in st.voices.iter().enumerate() {
            lists.push((&score.parts[st.part], st.index_in_part, vi, &v.events));
        }
    }
    for p in &score.parts {
        if !p.divisi_merged.is_empty() {
            lists.push((p, 0, 1, &p.divisi_merged));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (part, index_in_part, vi, events) in lists {
        {
            let mut last_bar = usize::MAX;
            let mut last_span = Span::default();
            for e in events {
                if e.span == Span::default() || e.cue.is_some() {
                    continue;
                }
                if e.span != last_span && !seen.insert((e.span.start, e.span.end, e.time)) {
                    continue;
                }
                // The rest of a note split into tied notes.
                if e.span == last_span {
                    if let Some(first) = out.last_mut() {
                        first.split = true;
                    }
                    continue;
                }
                last_span = e.span;
                let kind = match e.kind {
                    EvKind::Note => "note",
                    EvKind::Rest => "rest",
                    EvKind::MeasureRest => "bar-rest",
                    EvKind::Skip => "spacer",
                    EvKind::BarRepeat { .. } => "bar-repeat",
                    EvKind::Slash => "slash",
                };
                let m = &score.measures[e.measure.min(score.measures.len().saturating_sub(1))];
                let bar_start = e.measure != last_bar;
                last_bar = e.measure;
                let (file, line, column, start, end) = sources.locate(e.span.start, e.span.end);
                let mut heads: Vec<_> = e.heads.iter().filter(|h| h.harm.as_ref().is_none_or(|m| !m.extra)).collect();
                heads.sort_by_key(|h| h.pitch.diatonic());
                let pitches: Vec<String> = heads.iter().map(|h| pitch_name(h.harm.as_ref().map_or(h.pitch, |m| m.given))).collect();
                let harmonics = heads.iter().filter_map(|h| h.harm.as_ref()).map(|m| m.describe()).collect();
                let written: Vec<String> = heads.iter().map(|h| h.harm.as_ref().map_or(h.written, |m| m.given.transpose(crate::pitch::Interval::between(h.pitch, h.written)))).map(pitch_name).collect();
                let written = if written == pitches || e.kind != EvKind::Note { vec![] } else { written };
                let den = m.time.den.max(1) as i64;
                let beat = beat_name((e.time - m.start) * crate::pitch::Frac::int(den));
                out.push(EventInfo {
                    file,
                    start,
                    end,
                    line,
                    column,
                    movement,
                    part: part.handle.clone(),
                    staff: index_in_part + 1,
                    voice: vi + 1,
                    bar: m.number,
                    bar_start,
                    beat,
                    kind,
                    pitches: if e.kind == EvKind::Note { pitches } else { vec![] },
                    written,
                    harmonics,
                    duration: duration(e.log, e.dots),
                    duration_name: duration_name(e.log, e.dots),
                    split: false,
                });
            }
        }
    }
}

/// `F♯4`: scientific pitch notation with accidental signs.
pub fn pitch_name(p: Pitch) -> String {
    const STEPS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
    let acc = match p.alter {
        -2 => "𝄫",
        -1 => "♭",
        1 => "♯",
        2 => "𝄪",
        _ => "",
    };
    format!("{}{}{}", STEPS[p.step as usize % 7], acc, p.octave)
}

/// A beat position from 0 as `1`, `2+1/2`.
fn beat_name(b: crate::pitch::Frac) -> String {
    let whole = b.n.div_euclid(b.d.max(1));
    let rest = b.n.rem_euclid(b.d.max(1));
    if rest == 0 {
        format!("{}", whole + 1)
    } else {
        let g = gcd(rest, b.d);
        format!("{}+{}/{}", whole + 1, rest / g, b.d / g)
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs().max(1) } else { gcd(b, a % b) }
}

/// A duration as written: `4.`, `0` for a breve.
pub fn duration(log: u8, dots: u8) -> String {
    let base = if log == 0 { "0".to_string() } else { (1u32 << (log - 1)).to_string() };
    format!("{base}{}", ".".repeat(dots as usize))
}

/// A duration in words: `dotted quarter`.
pub fn duration_name(log: u8, dots: u8) -> String {
    let base = match log {
        0 => "breve",
        1 => "whole",
        2 => "half",
        3 => "quarter",
        4 => "eighth",
        5 => "16th",
        6 => "32nd",
        7 => "64th",
        _ => "128th",
    };
    match dots {
        0 => base.to_string(),
        1 => format!("dotted {base}"),
        2 => format!("double-dotted {base}"),
        n => format!("{n}-dotted {base}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_know_their_bar_pitch_and_duration() {
        let src = "#key(d, major)\n#meter(3/4)\n#part(flute)[ f4 g8 a b4 | b2. | r4 <d f>2 ]";
        let a = analyze(src, &crate::source::no_loader, &Options::default());
        assert!(a.diagnostics.iter().all(|d| !d.is_error()), "{:?}", a.diagnostics);
        let notes: Vec<(&str, i32, bool, &str, String)> = a.events.iter().map(|e| (&src[e.start..e.end], e.bar, e.bar_start, e.beat.as_str(), e.pitches.join(" "))).collect();
        assert_eq!(notes[0], ("f4", 1, true, "1", "F♯4".to_string()));
        assert_eq!(notes[1].1, 1);
        assert_eq!(notes[2].3, "2+1/2");
        assert_eq!(notes[4], ("b2.", 2, true, "1", "B4".to_string()));
        assert_eq!(notes[6].4, "D5 F♯5");
        assert_eq!(a.events[2].duration, "8");
        assert_eq!(a.events[4].duration_name, "dotted half");
    }

    #[test]
    fn events_of_a_work_name_their_movement() {
        let src = "#movement(one)[ #part(flute)[ c1 ] ]\n#movement(two)[ #part(flute)[ d1 | e1 ] ]";
        let a = analyze(src, &crate::source::no_loader, &Options::default());
        assert_eq!(a.events.iter().map(|e| (e.movement, e.bar)).collect::<Vec<_>>(), vec![(1, 1), (2, 1), (2, 2)]);
    }
}

#[cfg(test)]
mod link_tests {
    use crate::Options;

    #[test]
    fn systems_link_drawn_notes_to_the_source() {
        let src = "#part(flute)[ c'4 d e f | g1 ]";
        let out = crate::engrave(src, &Options::default()).unwrap();
        let links: Vec<_> = out.systems[0].links.iter().filter(|l| l.what == crate::render::Drawn::Event).collect();
        let written: Vec<&str> = links.iter().map(|l| &src[l.start..l.end]).collect();
        assert_eq!(written, ["c'4", "d", "e", "f", "g1"]);
        assert!(links.windows(2).all(|w| w[0].bbox[0] < w[1].bbox[0]), "left to right");
        assert!(links.iter().all(|l| l.bbox[2] > l.bbox[0] && l.bbox[3] > l.bbox[1]));
    }

    #[test]
    fn links_follow_music_that_moved_in_the_source() {
        let a = "#part(flute)[ c'4 d e f ]";
        let b = "// a comment\n#part(flute)[ c'4 d e f ]";
        let _ = crate::engrave(a, &Options::default()).unwrap();
        // The layout is reused, but the links point at the new positions.
        let out = crate::engrave(b, &Options::default()).unwrap();
        let l = out.systems[0].links.iter().find(|l| l.what == crate::render::Drawn::Event).unwrap();
        assert_eq!((l.line, l.column, &b[l.start..l.end]), (2, 15, "c'4"));
    }
}

#[cfg(test)]
mod drawn_link_tests {
    use crate::render::Drawn;
    use crate::Options;

    /// What each kind of drawing links to in `src`, by kind.
    fn written(src: &str) -> Vec<(String, String)> {
        let out = crate::engrave(src, &Options::default()).unwrap();
        let mut v: Vec<(String, String)> = out.systems.iter().flat_map(|s| &s.links).filter(|l| l.what != Drawn::Event).map(|l| {
            let kind = format!("{:?}", l.what);
            (kind.split('(').next().unwrap().to_string(), src[l.start..l.end].to_string())
        }).collect();
        v.sort();
        v.dedup();
        v
    }

    #[test]
    fn signs_marks_and_text_link_to_where_they_are_written() {
        let src = "#tempo[Allegro]\n#part(flute)[ #clef(treble) #key(d, major) #meter(3/4) #mark c'4-p( d-< e) | f2.~-f^\"dolce\" | f4 #clef(bass) c, #key(f, major) d | #meter(2/4) e2 |. ]";
        let got = written(src);
        let has = |k: &str, w: &str| got.iter().any(|(a, b)| a == k && b == w);
        for (k, w) in [
            ("Clef", "#clef(treble)"),
            ("Clef", "#clef(bass)"),
            ("Key", "#key(d, major)"),
            ("Key", "#key(f, major)"),
            ("Time", "#meter(3/4)"),
            ("Time", "#meter(2/4)"),
            ("Mark", "#tempo[Allegro]"),
            ("Mark", "#mark"),
            ("Dynamic", "-p"),
            ("Dynamic", "-f"),
            ("Hairpin", "-<"),
            ("Slur", "("),
            ("Tie", "~"),
            ("Text", "^\"dolce\""),
            ("Barline", "|"),
            ("Barline", "|."),
        ] {
            assert!(has(k, w), "{k} should link to `{w}`: {got:?}");
        }
    }

    #[test]
    fn lyrics_chords_lines_and_numbers_link_to_the_source() {
        let src = "#set bar-numbers(show: all)\n#part(voice)[ #chords[ C s2 G s2 ] c'4 d #line[ e f ] | #tuplet(3)[ g8 a b ] c2 #lyrics[ la la la la so mi do re ] ]";
        let got = written(src);
        let has = |k: &str, w: &str| got.iter().any(|(a, b)| a == k && b == w);
        for (k, w) in [("ChordSymbol", "C"), ("ChordSymbol", "G"), ("Lyric", "la"), ("Lyric", "so"), ("Line", "#line[ e f ]"), ("BarNumber", "g8"), ("Clef", "voice")] {
            assert!(has(k, w), "{k} should link to `{w}`: {got:?}");
        }
        assert!(got.iter().any(|(k, _)| k == "Tuplet"), "{got:?}");
    }

    #[test]
    fn voltas_frets_instruments_ottavas_drawbars_and_cues_link_to_the_source() {
        let has = |got: &[(String, String)], k: &str, w: &str| got.iter().any(|(a, b)| a == k && b == w);
        let src = "#part(guitar)[ #tuning(preset: drop-d) #capo(fret: 2) c'4 d e f | #volta(1) #ottava(1) g1 #ottava(0) | #capo(fret: 3) c1 ]";
        let got = written(src);
        for (k, w) in [("Tuning", "#tuning(preset: drop-d)"), ("Capo", "#capo(fret: 3)"), ("Volta", "#volta(1)"), ("Ottava", "#ottava(1)")] {
            assert!(has(&got, k, w), "{k} should link to `{w}`: {got:?}");
        }
        let src = "#part(drawbar-organ)[ #staff[ #drawbars(\"88 8000 000\") c'1 ] #staff[ c1 ] ]";
        let got = written(src);
        assert!(has(&got, "Drawbars", "#drawbars(\"88 8000 000\")"), "{got:?}");
        let src = "#part(organ)[ #staff[ #stop-jamb(sw: \"+Oboe 8'\") #registration(sw: \"Oboe 8'\") c'1 ] #staff[ c1 ] #staff[ c1 ] ]";
        let got = written(src);
        assert!(has(&got, "StopJamb", "#stop-jamb(sw: \"+Oboe 8'\")"), "{got:?}");
        assert!(has(&got, "Text", "#registration(sw: \"Oboe 8'\")"), "{got:?}");
        let src = "#part(flute)[ c''1 | r1 | #instrument-change(piccolo) c1 ]";
        let got = written(src);
        assert!(got.iter().any(|(k, w)| k == "Text" && w == "#instrument-change(piccolo)"), "{got:?}");
        let src = "#part(oboe)[ c'1 | d1 ]\n#part(flute)[ #cue(@oboe)[R] | e'1 ]";
        let out = crate::engrave(src, &Options { part: Some("flute".into()), ..Options::default() }).unwrap();
        let got: Vec<&str> = out.systems.iter().flat_map(|s| &s.links).filter(|l| l.what == Drawn::CueLabel).map(|l| &src[l.start..l.end]).collect();
        assert_eq!(got, ["#cue(@oboe)[R]"]);
    }
}
