//! Players whose instruments need different kinds of staff: a percussionist
//! with triangle and glockenspiel, a flautist who also plays the piano, a
//! guitarist who takes up the mandolin (`#instrument-change(…)`).
//!
//! What happens to the staff is the score's choice (`instruments.staff`, or
//! `staff:` on one change). Either the staff itself *changes*: Gould (*Behind
//! Bars*, "Stave layout for a doubling part") gives a doubling player one
//! stave, or one braced pair, as further staves suggest further players. Or
//! each instrument has a staff *of its own*, for a player who attends to
//! several at once ("Number of staves for one player": use a second stave
//! where one would be confusing, as in fast interchange between instruments).
//!
//! The music is read as the part's staves as written; here it is dealt out.
//! The player's staves come in *slots*, one for each group of instruments
//! that shares its staves. A slot has as many rows as its instruments need
//! staves, and a row has a [`Staff`] for each kind of staff its instruments
//! use (its lines, pitched or not, tablature or not). Layout draws the staves
//! of one row in the same place, each only over its `spans`.

use crate::ast::{BarType, Span};
use crate::codes::*;
use crate::divisi::Out;
use crate::fretted::is_fretted;
use crate::instruments::{ClefKind, Instrument};
use crate::model::{bar_index, beat_rests, change_clefs, fret_staff, without_lyrics, CueReq, Ctx, EvKind, Event, Frets, FretsById, Part, Staff, StaffPlace, TabShown, TabStaff};
use crate::pitch::Frac;
use crate::style::Style;

/// What a part that changes instrument brings: the tunings and capos of its
/// fretted instruments, and how their tablature is shown.
#[derive(Clone)]
pub(crate) struct Changing {
    pub frets: FretsById,
    pub tab: TabShown,
}

/// A stretch of a part played on one instrument.
struct Stretch {
    from: Frac,
    to: Frac,
    instrument: &'static Instrument,
    slot: usize,
    rows: Vec<Row>,
}

impl Stretch {
    fn holds(&self, t: Frac) -> bool {
        self.from <= t && t < self.to
    }
}

/// A staff an instrument needs.
#[derive(Clone)]
struct Row {
    /// The staff of the part, as written, whose music it shows.
    source: usize,
    lines: u8,
    percussion: bool,
    tab: Option<TabStaff>,
    clef: ClefKind,
}

impl Row {
    /// Whether the same staff can go on for both.
    fn same(&self, o: &Row) -> bool {
        let tab = |r: &Row| r.tab.as_ref().map(|t| (t.strings, t.alone));
        (self.source, self.lines, self.percussion, tab(self)) == (o.source, o.lines, o.percussion, tab(o))
    }
}

type StaffBars = Vec<(usize, Vec<(Frac, BarType, Span)>)>;

pub(crate) fn apply(cx: &mut Ctx, parts: &mut [Part], staves: &mut Vec<Staff>, staff_bars: &mut StaffBars, cues: &mut [(usize, CueReq)], changing: Vec<Option<Changing>>, style: &Style) {
    if changing.iter().all(Option::is_none) {
        return;
    }
    let mut old = std::mem::take(staves);
    // For each staff as it was: its part and its place in it.
    let was: Vec<(usize, usize)> = old.iter().map(|s| (s.part, s.index_in_part)).collect();
    for (part, changing) in parts.iter_mut().zip(changing) {
        let first = staves.len();
        let mine = &mut old[part.staves.clone()];
        match changing.and_then(|c| deal(cx, part, mine, &c, style)) {
            Some(new) => staves.extend(new),
            None => {
                change_clefs(part, mine);
                staves.extend(mine.iter().cloned());
            }
        }
        for (k, s) in staves[first..].iter_mut().enumerate() {
            s.index_in_part = k;
        }
        part.staves = first..staves.len();
    }
    // Barlines count for the whole part, whichever staff they are written in.
    for (si, _) in staff_bars.iter_mut() {
        *si = parts[was[*si].0].staves.start;
    }
    for (si, req) in cues.iter_mut() {
        let (pi, row) = was[*si];
        *si = parts[pi].staff_at(staves, row, req.start).unwrap_or(parts[pi].staves.start);
    }
}

/// The staves of a part whose instruments need different ones; `None` if the
/// part's staves can stay as they are.
fn deal(cx: &mut Ctx, part: &mut Part, written: &mut [Staff], changing: &Changing, style: &Style) -> Option<Vec<Staff>> {
    let end = written[0].bars.last().map_or(Frac::ZERO, |b| b.end());
    let mut starts = vec![(Frac::ZERO, part.instrument, 0)];
    starts.extend(part.changes.iter().map(|c| (c.time, c.instrument, c.slot)));
    let stretches: Vec<Stretch> = (0..starts.len())
        .filter_map(|i| {
            let (from, instrument, slot) = starts[i];
            // The last instrument is in hand past the end of the music.
            let to = starts.get(i + 1).map_or(end + Frac::int(1), |s| s.0);
            (from < to).then(|| Stretch { from, to, instrument, slot, rows: rows(instrument, from, written.len(), changing, style) })
        })
        .collect();
    let one_kind = stretches.windows(2).all(|w| w[0].slot == w[1].slot && w[0].rows.len() == w[1].rows.len() && w[0].rows.iter().zip(&w[1].rows).all(|(a, b)| a.same(b)));
    let fretted = stretches.iter().any(|s| is_fretted(s.instrument.id));
    if one_kind && !fretted {
        return None;
    }
    check_staves(cx, written, &stretches);
    if fretted {
        let fr = frets(&stretches.iter().collect::<Vec<_>>(), &changing.frets);
        fret_staff(cx, &mut written[0], &fr, style);
        part.frets = Some(fr);
    }

    let mut out = vec![];
    for slot in 0..=stretches.iter().map(|s| s.slot).max().unwrap_or(0) {
        let on: Vec<&Stretch> = stretches.iter().filter(|s| s.slot == slot).collect();
        // The staves stay while the player is on another slot, and are there
        // from the start.
        let stays: Vec<(Frac, Frac)> = (0..on.len()).map(|i| (if i == 0 { Frac::ZERO } else { on[i].from }, on.get(i + 1).map_or(end, |s| s.from))).collect();
        for row in 0..on.iter().map(|s| s.rows.len()).max().unwrap_or(0) {
            let mut kinds: Vec<Row> = vec![];
            for r in on.iter().filter_map(|s| s.rows.get(row)) {
                if !kinds.iter().any(|k| k.same(r)) {
                    kinds.push(r.clone());
                }
            }
            for kind in kinds {
                let has = |i: &usize| on[*i].rows.get(row).is_some_and(|r| r.same(&kind));
                let mut spans: Vec<(Frac, Frac)> = vec![];
                for i in (0..on.len()).filter(has) {
                    match spans.last_mut() {
                        Some(s) if s.1 == stays[i].0 => s.1 = stays[i].1,
                        _ => spans.push(stays[i]),
                    }
                }
                let played: Vec<&Stretch> = (0..on.len()).filter(has).map(|i| on[i]).collect();
                // What the row's staff was right before `t`.
                let before = |t: Frac| (0..on.len()).rfind(|&i| stays[i].1 == t).and_then(|i| on[i].rows.get(row));
                let mut names: Vec<(Frac, String, String)> = vec![];
                for s in &on {
                    let (full, short) = part.names_at(s.from);
                    names.push((s.from, full.to_string(), short.to_string()));
                }
                let mut st = staff(&written[kind.source], &kind, &played, &spans, row, &before, !style.clefs.auto);
                st.place = Some(StaffPlace {
                    slot,
                    row,
                    spans,
                    instruments: played.iter().map(|s| (s.from, s.instrument)).collect(),
                    names,
                    frets: played.iter().any(|s| is_fretted(s.instrument.id)).then(|| frets(&played, &changing.frets)),
                });
                out.push(st);
            }
        }
    }
    Some(out)
}

/// The staves `inst` needs when taken up at `t`, of a part written on
/// `written` staves.
fn rows(inst: &'static Instrument, t: Frac, written: usize, changing: &Changing, style: &Style) -> Vec<Row> {
    let notation = |i: usize| Row { source: i, lines: inst.staff_lines, percussion: inst.percussion, tab: None, clef: inst.clefs[i] };
    let Some(strung) = changing.frets.iter().find(|f| f.0 == inst.id) else {
        return (0..inst.clefs.len().min(written)).map(notation).collect();
    };
    let strings = strung.1.tuning_at(t).map_or(6, |t| t.len() as u8);
    let tab = |alone: bool| Row { source: 0, lines: strings, percussion: false, tab: Some(changing.tab.staff(strings, alone, style)), clef: ClefKind::Tab };
    match changing.tab.show.as_str() {
        "notation" => vec![notation(0)],
        "tab" => vec![tab(true)],
        _ => vec![notation(0), tab(false)],
    }
}

/// Music on a staff that the instrument in hand does not have is an error.
fn check_staves(cx: &mut Ctx, written: &[Staff], stretches: &[Stretch]) {
    for s in stretches {
        for (si, st) in written.iter().enumerate().skip(1).filter(|(si, _)| !s.rows.iter().any(|r| r.source == *si)) {
            let notes = st.voices.iter().filter(|v| !v.cue).flat_map(|v| &v.events);
            if let Some(e) = notes.filter(|e| e.kind == EvKind::Note && s.holds(e.time)).min_by_key(|e| e.time) {
                let name = s.instrument.name;
                let n = s.instrument.clefs.len();
                let has = if n == 1 { "one staff".to_string() } else { format!("{n} staves") };
                cx.error(e.span, format!("{name} has {has}, and this music is on staff {}", si + 1))
                    .code(E0114)
                    .label(format!("played on {name}"))
                    .help("write spacers here, such as `S*4` for four bars, until the player takes up an instrument with this staff");
            }
        }
    }
}

/// The tunings and capos in hand over `stretches`. Each instrument keeps its
/// own from one time it is played to the next.
fn frets(stretches: &[&Stretch], by_id: &FretsById) -> Frets {
    let mut out = Frets::default();
    for (i, s) in stretches.iter().enumerate() {
        let own = by_id.iter().find(|f| f.0 == s.instrument.id).map(|f| &f.1);
        let standard = own.and_then(|f| f.standard.clone());
        if i == 0 {
            out.standard = standard.clone();
        }
        // A tuning written with the change is one the player is told of.
        let tuned = own.is_some_and(|f| f.tunings.iter().any(|t| t.0 == s.from));
        if i > 0 {
            if !tuned {
                out.tunings.push((s.from, own.and_then(|f| f.tuning_at(s.from)).unwrap_or(crate::fretted::Tuning { strings: vec![], frets: 0, extension: None })));
            }
            out.capos.push((s.from, own.map_or(0, |f| f.capo_at(s.from))));
            out.positions.push((s.from, None));
            out.taken_up.push((s.from, standard));
        }
        let Some(own) = own else { continue };
        let here = |t: Frac| s.holds(t);
        out.tunings.extend(own.tunings.iter().filter(|x| here(x.0)).cloned());
        out.capos.extend(own.capos.iter().filter(|x| here(x.0) && !(i > 0 && x.0 == s.from)).copied());
        out.positions.extend(own.positions.iter().filter(|x| here(x.0)).copied());
        out.tuning_spans.extend(own.tuning_spans.iter().filter(|x| here(x.0)).copied());
        out.capo_spans.extend(own.capo_spans.iter().filter(|x| here(x.0)).copied());
    }
    out
}

/// A staff with the music of `src` that is `played` on it: rests while it is
/// there and the player is elsewhere, and nothing where it is not there.
fn staff<'a>(src: &Staff, kind: &Row, played: &[&Stretch], spans: &[(Frac, Frac)], row: usize, before: &dyn Fn(Frac) -> Option<&'a Row>, by_hand: bool) -> Staff {
    let here = |t: Frac| played.iter().any(|s| s.holds(t));
    let mut st = src.clone();
    st.lines = kind.lines;
    st.percussion = kind.percussion;
    st.tab = kind.tab.clone();
    st.voices = (0..src.voices.len()).map(|vi| voice(src, vi, &here, spans)).collect();
    if kind.tab.as_ref().is_some_and(|t| !t.alone) {
        without_lyrics(&mut st);
    }
    // The staff's own numbers stay as they are, so what is elsewhere is
    // emptied, not removed.
    for o in st.ossia_src.iter_mut().filter(|o| !here(o.start) || kind.tab.is_some()) {
        o.end = o.start;
    }
    if !st.divisi_src.iter().all(|d| here(d.start)) {
        st.divisi_src.retain(|d| here(d.start));
        for v in &mut st.voices {
            v.divisi = None;
        }
    }
    // Clefs: each instrument's where it is taken up, and those written.
    let asked: Vec<(Frac, ClefKind)> = src.clefs.iter().skip(1).filter(|c| here(c.0)).copied().collect();
    let clef_of = |s: &Stretch| s.rows[row].clef;
    // One written at the very start is in place of the instrument's own.
    let opening = src.clefs.first().filter(|c| kind.tab.is_none() && c.0.is_zero() && here(c.0));
    let mut clefs = vec![(Frac::ZERO, opening.map_or(clef_of(played[0]), |c| c.1))];
    st.clefs_after.clear();
    if kind.tab.is_none() {
        clefs.extend(&asked);
    }
    for (i, s) in played.iter().enumerate() {
        let appears = !s.from.is_zero() && spans.iter().any(|x| x.0 == s.from);
        if appears && !before(s.from).is_some_and(|b| b.tab.is_none() && kind.tab.is_none() && b.lines == kind.lines) {
            // The lines begin at the barline, and the clef after it.
            st.clefs_after.push(s.from);
        }
        if clefs.iter().any(|c| c.0 == s.from) {
            continue;
        }
        let now = clefs.iter().filter(|c| c.0 <= s.from).max_by_key(|c| c.0).map(|c| c.1);
        let other = i > 0 && clef_of(played[i - 1]) != clef_of(s);
        if appears || other && now != Some(clef_of(s)) {
            clefs.push((s.from, clef_of(s)));
        }
    }
    clefs.sort_by_key(|c| c.0);
    st.clefs = clefs;
    // A written clef holds for the instrument it is written for.
    st.clefs_by_hand.retain(|r| here(r.0));
    for s in played {
        let from = if std::ptr::eq(*s, played[0]) { Frac::ZERO } else { s.from };
        if !st.clefs_by_hand.iter().any(|r| r.0 == from) {
            st.clefs_by_hand.push((from, by_hand));
        }
    }
    st.clefs_by_hand.sort_by_key(|r| r.0);
    st
}

/// The events of voice `vi` of `src` for which `here` holds, and rests or
/// spacers between them.
fn voice(src: &Staff, vi: usize, here: &dyn Fn(Frac) -> bool, spans: &[(Frac, Frac)]) -> crate::model::Voice {
    let v = &src.voices[vi];
    let end = src.bars.last().map_or(Frac::ZERO, |b| b.end());
    // The first voice rests for the staff.
    let rests = vi == 0 && !v.cue && v.dyn_line.is_none() && v.chords.is_none();
    let mut out = Out::default();
    let fill = |out: &mut Out, to: Frac| {
        let mut t = out.end();
        while t < to {
            let b = &src.bars[bar_index(&src.bars, t)];
            let span = spans.iter().find(|s| s.0 <= t && t < s.1);
            let edge = span.map(|s| s.1).or(spans.iter().map(|s| s.0).filter(|s| *s > t).min()).unwrap_or(to);
            let stop = b.end().min(edge).min(to);
            if stop <= t {
                break;
            }
            // What fills in is under the rules in music in effect there.
            let filler = |at: Frac, dur: Frac, log: u8, dots: u8, kind: EvKind| Event { scope: src.scope_at(at).unwrap_or(0), ..Event::new(at, dur, log, dots, kind, Span::default()) };
            if !rests || span.is_none() {
                out.push(None, filler(t, stop - t, 0, 0, EvKind::Skip));
            } else if t == b.start && stop == b.end() {
                out.push(None, filler(t, b.len, 1, 0, EvKind::MeasureRest));
            } else {
                let mut at = t;
                for (log, dots, d) in beat_rests(t - b.start, stop - b.start, &b.time) {
                    out.push(None, filler(at, d, log, dots, EvKind::Rest));
                    at = at + d;
                }
            }
            t = stop;
        }
    };
    for (ei, e) in v.events.iter().enumerate() {
        if here(e.time) {
            fill(&mut out, e.time);
            out.copy(src, (vi, ei));
        }
    }
    let to = if rests { end } else { v.events.last().map_or(Frac::ZERO, |e| e.end()) };
    fill(&mut out, to);
    let mut new = out.finish(src);
    new.cue = v.cue;
    new.dyn_line = v.dyn_line;
    new.chords = v.chords;
    new.symbols = v.symbols;
    new.divisi = v.divisi;
    new.ossia = v.ossia;
    new.slot = v.slot;
    new
}

#[cfg(test)]
mod tests {
    use crate::instruments::ClefKind;
    use crate::model::{EvKind, Score, Staff};
    use crate::pitch::Frac;
    use crate::{engrave, Options};

    fn build(src: &str) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options::default();
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let s = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        s
    }

    fn notes(st: &Staff) -> Vec<Frac> {
        st.voices.iter().flat_map(|v| &v.events).filter(|e| e.is_note()).map(|e| e.time).collect()
    }

    fn slots(s: &Score) -> Vec<(usize, usize, u8)> {
        s.staves.iter().map(|st| st.place.as_ref().map_or((9, 9, st.lines), |p| (p.slot, p.row, st.lines))).collect()
    }

    const PERC: &str = "#part(p, instrument: triangle)[ x1 | r2 #instrument-change(glockenspiel) d4 e | #instrument-change(snare-drum) x1 | #instrument-change(glockenspiel) d1 |. ]";

    #[test]
    fn a_percussionist_gets_a_staff_for_each_kind() {
        let s = build(PERC);
        // The snare shares the triangle's staff.
        assert_eq!(slots(&s), [(0, 0, 1), (1, 0, 5)]);
        assert_eq!(notes(&s.staves[0]), [Frac::ZERO, Frac::int(2)]);
        assert_eq!(notes(&s.staves[1]), [Frac::new(3, 2), Frac::new(7, 4), Frac::int(3)]);
        // Each rests, bar by bar, while the other plays.
        let rests: Vec<_> = s.staves[0].voices[0].events.iter().filter(|e| e.kind == EvKind::MeasureRest).map(|e| e.time).collect();
        assert_eq!(rests, [Frac::int(1), Frac::int(3)]);
        // Drums, then pitches from the glockenspiel's own octave.
        assert_eq!(s.staves[1].voices[0].events.iter().find(|e| e.is_note()).unwrap().heads[0].written.name(), "d5");
        assert_eq!(s.staves[1].clefs, [(Frac::ZERO, ClefKind::Treble)]);
    }

    #[test]
    fn or_one_staff_that_changes() {
        for src in [format!("#set instrument-change(staff: change)\n{PERC}"), PERC.replace("glockenspiel)", "glockenspiel, staff: change)").replace("snare-drum)", "snare-drum, staff: change)")] {
            let s = build(&src);
            assert_eq!(slots(&s), [(0, 0, 1), (0, 0, 5)]);
            let spans = |i: usize| s.staves[i].place.as_ref().unwrap().spans.clone();
            assert_eq!(spans(0), [(Frac::ZERO, Frac::int(1)), (Frac::int(2), Frac::int(3))]);
            assert_eq!(spans(1), [(Frac::int(1), Frac::int(2)), (Frac::int(3), Frac::int(4))]);
            // Both are drawn in the same place.
            let out = engrave(&src, &Options::default()).unwrap();
            assert_eq!(out.systems[0].staves[0], out.systems[0].staves[1]);
        }
    }

    #[test]
    fn a_flautist_at_the_piano_gets_its_second_staff() {
        let src = "#part(kbd, instrument: flute)[ #staff[ c''1 | #instrument-change(piano) c1 | #instrument-change(flute) c1 ] #staff[ S | c1 | S ] ]";
        let s = build(src);
        assert_eq!(slots(&s), [(0, 0, 5), (0, 1, 5)]);
        assert_eq!(s.staves[0].place.as_ref().unwrap().spans, [(Frac::ZERO, Frac::int(3))]);
        assert_eq!(s.staves[1].place.as_ref().unwrap().spans, [(Frac::int(1), Frac::int(2))]);
        assert_eq!(s.staves[1].clef_at(Frac::int(1)), ClefKind::Bass);
        // The bass staff's first note is read near its middle line.
        assert_eq!(s.staves[1].voices[0].events.iter().find(|e| e.is_note()).unwrap().heads[0].pitch.name(), "c3");
    }

    #[test]
    fn each_fretted_instrument_keeps_its_tuning_and_capo() {
        let s = build("#part(g, instrument: guitar)[ #capo(fret: 2) #tuning(preset: drop-d) g4 b d g | #instrument-change(mandolin) g4 b d g | #instrument-change(guitar) g,4 b d g |. ]");
        // The notation goes on; the tab staff changes from six strings to four.
        assert_eq!(slots(&s), [(0, 0, 5), (0, 1, 6), (0, 1, 4)]);
        let fr = s.parts[0].frets.as_ref().unwrap();
        let at = |t: i64| (fr.tuning_at(Frac::int(t)).unwrap().len(), fr.capo_at(Frac::int(t)));
        assert_eq!((at(0), at(1), at(2)), ((6, 2), (4, 0), (6, 2)));
        assert_eq!(fr.tuning_at(Frac::int(2)).unwrap().names()[0], "D");
        assert!(s.staves.iter().flat_map(|st| &st.voices).flat_map(|v| &v.events).flat_map(|e| &e.heads).all(|h| h.fret.is_some()));
    }

    #[test]
    fn clefs_and_octave_lines_suit_the_instrument_in_hand() {
        let src = "#part(p, instrument: triangle)[ x1 | x1 | #instrument-change(cello) c''1 | d | e | #instrument-change(triangle) x1 | #instrument-change(piano) c'''1 | b | a |. ]";
        let s = build(src);
        // The triangle's line never gets a clef of the others'.
        assert!(s.staves[0].clefs.iter().all(|c| c.1 == ClefKind::Percussion));
        let st = s.staves.iter().find(|st| !st.percussion).unwrap();
        assert_ne!(st.clef_at(Frac::int(3)), ClefKind::Bass);
        assert_eq!(st.clef_at(Frac::int(7)), ClefKind::Treble);
        assert_eq!(st.octave_lines.iter().map(|l| l.0).collect::<Vec<_>>(), [Frac::int(6)]);
        // A written clef holds for the instrument it is written for.
        let s = build("#part(p, instrument: piano)[ #staff[ #clef(alto) c1 | #instrument-change(flute) c''1 | d |. ] #staff[ c1 | S*2 |. ] ]");
        assert_eq!((s.staves[0].clef_at(Frac::ZERO), s.staves[0].clef_at(Frac::int(1))), (ClefKind::Alto, ClefKind::Treble));
        // The bass staff shows its clef where it appears.
        let s = build("#part(p, instrument: flute)[ #staff[ c''1 | #instrument-change(piano) c1 | c |. ] #staff[ S | c1 | c |. ] ]");
        assert_eq!(s.staves[1].clefs, [(Frac::ZERO, ClefKind::Bass), (Frac::int(1), ClefKind::Bass)]);
    }

    #[test]
    fn systems_show_the_staves_that_play() {
        let src = "#set layout(bars-per-system: 2)\n#part(p, instrument: triangle)[ x1 | #instrument-change(glockenspiel) d1 | d1 | e1 | #instrument-change(triangle) x1 |. ]\n#part(violin)[ c''1 | d | e | f | g |. ]";
        let shown = |src: &str| engrave(src, &Options::default()).unwrap().systems.iter().map(|s| s.staves.iter().filter(|y| y.is_finite()).count()).collect::<Vec<_>>();
        assert_eq!(shown(src), [3, 2, 2]);
        assert_eq!(shown(&format!("#set instrument-change(hide-unused: false)\n{src}")), [3, 3, 3]);
        // The names of the staves, in the player's part score too.
        let names = |o: &Options| engrave(src, o).unwrap().systems.iter().map(|s| s.texts.iter().filter(|t| t.role == "name").map(|t| t.text.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(names(&Options::default())[0], ["Triangle", "Glockenspiel", "Violin"]);
        assert_eq!(names(&Options { part: Some("p".into()), ..Default::default() })[..2], [vec!["Triangle", "Glockenspiel"], vec!["Glock."]]);
    }
}
