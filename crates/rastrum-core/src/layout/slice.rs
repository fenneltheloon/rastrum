//! Drawing systems one at a time, each from its own slice of the score.
//!
//! Drawing takes most of the layout's time, and an edit changes few systems.
//! So each system is drawn by a memoized function (see [`crate::incremental`])
//! whose only input is a [`Slice`]: the system's plan and a small score that
//! holds just the music the system shows. In it
//!
//! - events, bars, measures and units count from the start of the slice, so
//!   music added or taken away earlier leaves the slice as it was as long as
//!   the system's bars are at the same time and break in the same place;
//! - a slur or hairpin that goes on in another system brings the notes it
//!   covers with it, and a line is cut at the edge of the slice;
//! - what depends on the rest of the score (lanes, which staves are shown,
//!   labels said again) was worked out before, once, and comes along as a
//!   result ([`Around`], [`WholeVoice`]).
//!
//! The drawing code sees an [`Engraver`] over that small score and cannot
//! reach the rest, so a system can never be reused where it should have been
//! drawn again: what it was not given, it cannot have drawn. What it was
//! given too little of shows as a difference from drawing it out of the whole
//! score, which the tests here compare.
//!
//! What a drawing links to is numbered within the slice too; [`Origin`] turns
//! those numbers back into the score's after the cache.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use super::{mark_measure, notes_under, object_texts, Around, BeamGroup, ChordDrawn, Engraver, Shape, SystemPlan, Unit, WholeVoice};
use crate::instruments::ClefKind;
use crate::model::{CondensedGroup, Event, Part, Score, Staff, StaffSources, Voice};
use crate::pitch::Frac;
use crate::render::{Drawn, PageOut, SourceLink, SystemOut};
use crate::style::Style;
use crate::tweak::{self, Obj};
use crate::Options;

/// Measures kept before the first of the system. Two, so that no measure of
/// a later system can be taken for the first or second of the score.
const MEASURES_BEFORE: usize = 2;
/// Events kept before the first of the system: a tie, slide or bend comes from
/// the event before, which on tab looks at the one before it.
const EVENTS_BEFORE: usize = 2;

/// Draw every system, reusing those whose slice was drawn before.
pub(super) fn draw_systems(e: &Engraver, plans: &[SystemPlan]) -> Vec<SystemOut> {
    if crate::incremental::bypassed() {
        return plans.iter().map(|p| e.draw_system(p)).collect();
    }
    // The measured extents reach the drawing as a tracked argument instead
    // (see `incremental::system`), so that a system depends only on its own.
    let opts = Options { text_extents: BTreeMap::new(), ..e.o.clone() };
    let settings = crate::incremental::content_hash(&(e.st, e.page, &opts));
    plans
        .iter()
        .map(|plan| {
            let (slice, origin) = e.slice(plan);
            let key = crate::incremental::hash128(&(settings, &slice));
            let mut out = crate::incremental::system(key, || slice.with_events().draw(e.st, e.page, &opts));
            out.links.iter_mut().for_each(|l| origin.restore(l));
            out
        })
        .collect()
}

/// All that a system is drawn from, besides the style, page and options.
///
/// Most systems are looked up in the cache and found, and copying the music
/// for each would take longer than all else. So a slice is made without its
/// events and their shapes, only with where they are (`events`), and hashes
/// them in place as they will be in it. A system that is drawn gets them from
/// [`Slice::with_events`].
pub(super) struct Slice<'a> {
    score: Score,
    plan: SystemPlan,
    events: Vec<Vec<EventSlice<'a>>>,
    shapes: Vec<Vec<Vec<Shape>>>,
    beams: Vec<Vec<Vec<BeamGroup>>>,
    units: Vec<Unit>,
    unit_of_measure: Vec<usize>,
    cue_up: Vec<Vec<Option<bool>>>,
    chords: BTreeMap<(usize, usize, usize), (ChordDrawn, Option<ChordDrawn>)>,
    system_chord_bass: Vec<bool>,
    system_analysis: Vec<Option<ChordDrawn>>,
    whole: Vec<Vec<WholeVoice>>,
    octave_reach: Vec<Vec<Option<(usize, usize)>>>,
}

/// The events of a voice in a slice, where they are in the score.
struct EventSlice<'a> {
    events: &'a [Event],
    shapes: &'a [Shape],
    /// The number in the score of the first one, of the first beam group and
    /// of the first bar of the slice.
    event: usize,
    beam: usize,
    bar: usize,
    /// The slice's first measure and the one after the system's last.
    measures: (usize, usize),
}

impl EventSlice<'_> {
    /// A measure's number in the slice. Measures before and after the slice
    /// become ones that are before and after the system.
    fn measure(&self, e: &Event) -> usize {
        e.measure.clamp(self.measures.0, self.measures.1) - self.measures.0
    }
    fn bar(&self, e: &Event) -> usize {
        e.bar.saturating_sub(self.bar)
    }
    /// An event's number in the slice, or for one beyond it, that of the last
    /// event on that side.
    fn near(&self, i: usize) -> usize {
        i.clamp(self.event, self.event + self.events.len() - 1) - self.event
    }
    fn beam(&self, sh: &Shape) -> Option<usize> {
        sh.beam.map(|g| g - self.beam)
    }

    /// The events and shapes as they are in the slice.
    fn copy(&self) -> (Vec<Event>, Vec<Shape>) {
        let event = |e: &Event| {
            let mut e = Event { measure: self.measure(e), bar: self.bar(e), tuplet: None, ..e.clone() };
            for l in e.lyrics.iter_mut().flatten() {
                l.extend_until = l.extend_until.map(|i| self.near(i));
            }
            e
        };
        (self.events.iter().map(event).collect(), self.shapes.iter().map(|sh| Shape { beam: self.beam(sh), ..sh.clone() }).collect())
    }
}

/// The hash of what [`EventSlice::copy`] makes.
impl Hash for EventSlice<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.events.len().hash(state);
        for e in self.events {
            // Tuplets of events are for beams and spacing, which are done.
            e.hash_as(self.measure(e), self.bar(e), None, |i| self.near(i), state);
        }
        for sh in self.shapes {
            sh.hash_as(self.beam(sh), state);
        }
    }
}

impl Slice<'_> {
    /// Copy the events into the slice, to draw it.
    fn with_events(mut self) -> Self {
        for (si, voices) in self.events.iter().enumerate() {
            for (vi, v) in voices.iter().enumerate() {
                let (events, shapes) = v.copy();
                debug_assert_eq!(crate::incremental::hash128(v), {
                    let own = EventSlice { events: &events, shapes: &shapes, event: 0, beam: 0, bar: 0, measures: (0, usize::MAX) };
                    crate::incremental::hash128(&own)
                });
                std::sync::Arc::make_mut(&mut self.score.staves[si]).voices[vi].events = events;
                self.shapes[si].push(shapes);
            }
        }
        self
    }

    fn draw(self, st: &Style, page: &PageOut, o: &Options) -> SystemOut {
        let Slice { score, plan, events: _, shapes, beams, units, unit_of_measure, cue_up, chords, system_chord_bass, system_analysis, whole, octave_reach } = self;
        let e = Engraver {
            s: &score,
            st,
            page,
            o,
            ed: crate::glyphs::defaults(st),
            shapes,
            beams,
            units,
            unit_of_measure,
            // Only for the shapes and the spacing, which are done.
            active: vec![],
            system_chord_widths: vec![],
            name_widths: Default::default(),
            turn_rests: Default::default(),
            cue_up,
            hs: st.notes.notehead_scale,
            cur: Default::default(),
            finger_edges: Default::default(),
            finger_at: Default::default(),
            chords,
            system_chord_bass,
            system_analysis,
            whole,
            octave_reach,
        };
        e.draw_system(&plan)
    }
}

/// Where a slice's numbers start in the score.
struct Origin {
    measure: usize,
    /// Of each mark and system-wide chord symbol of the slice, its number.
    marks: Vec<usize>,
    chords: Vec<usize>,
    voices: Vec<Vec<VoiceOrigin>>,
}

#[derive(Default)]
struct VoiceOrigin {
    event: usize,
    slurs: Vec<usize>,
    hairpins: Vec<usize>,
    lines: Vec<usize>,
    vlines: Vec<usize>,
    text_lines: Vec<usize>,
    tuplets: Vec<usize>,
    counts: Vec<usize>,
}

impl Origin {
    /// Make a link into the slice one into the score.
    fn restore(&self, l: &mut SourceLink) {
        let voice = self.voices.get(l.staff).and_then(|v| v.get(l.voice));
        let of = |list: fn(&VoiceOrigin) -> &Vec<usize>, n: usize| voice.map_or(n, |v| list(v)[n]);
        l.what = match l.what {
            Drawn::Slur(n) => Drawn::Slur(of(|v| &v.slurs, n)),
            Drawn::Hairpin(n) => Drawn::Hairpin(of(|v| &v.hairpins, n)),
            Drawn::Line(n) => Drawn::Line(of(|v| &v.lines, n)),
            Drawn::VLine(n) => Drawn::VLine(of(|v| &v.vlines, n)),
            Drawn::TextLine(n) => Drawn::TextLine(of(|v| &v.text_lines, n)),
            Drawn::Tuplet(n) => Drawn::Tuplet(of(|v| &v.tuplets, n)),
            Drawn::Count(n) => Drawn::Count(of(|v| &v.counts, n)),
            Drawn::Volta(m) => Drawn::Volta(m + self.measure),
            Drawn::BarNumber(m) => Drawn::BarNumber(m + self.measure),
            Drawn::Mark(n) => Drawn::Mark(self.marks[n]),
            Drawn::SystemChord(n) => Drawn::SystemChord(self.chords[n]),
            what @ (Drawn::Event
            | Drawn::Dynamic(_)
            | Drawn::Text(_)
            | Drawn::Lyric(_)
            | Drawn::ChordSymbol
            | Drawn::Pedal
            | Drawn::Tie
            | Drawn::Technique(_)
            | Drawn::HarpPedals
            | Drawn::HarpLevers
            | Drawn::Drawbars(_)
            | Drawn::StopJamb(_)
            | Drawn::Ottava
            | Drawn::CueLabel) => {
                l.event += voice.map_or(0, |v| v.event);
                what
            }
            what @ (Drawn::Clef(_) | Drawn::Key(_) | Drawn::Time(_) | Drawn::Barline(_) | Drawn::Part | Drawn::Tuning(_) | Drawn::Capo(_)) => what,
        };
    }
}

/// The part of the score a slice holds.
struct Window {
    /// The system's first and last measure, and the first of the slice.
    m_first: usize,
    m_last: usize,
    base: usize,
    /// When the slice and the system start, and when the system ends.
    from: Frac,
    start: Frac,
    end: Frac,
}

impl Window {
    /// A measure's number in the slice. Measures before and after the slice
    /// become ones that are before and after the system.
    fn measure(&self, m: usize) -> usize {
        m.clamp(self.base, self.m_last + 1) - self.base
    }
    fn has(&self, m: usize) -> bool {
        m >= self.m_first && m <= self.m_last
    }
    /// The entries of a list of changes in effect at some time in the system.
    fn in_effect<T: Clone>(&self, list: &[(Frac, T)]) -> Vec<(Frac, T)> {
        let first = list.iter().rposition(|x| x.0 <= self.start).unwrap_or(0);
        list[first.min(list.len())..].iter().filter(|x| x.0 <= self.end).cloned().collect()
    }
}

/// The items that `f` keeps, and their places in the list.
fn keep<T, U>(list: &[T], f: impl Fn(usize, &T) -> Option<U>) -> (Vec<U>, Vec<usize>) {
    list.iter().enumerate().filter_map(|(i, x)| Some((f(i, x)?, i))).unzip()
}

impl<'a> Engraver<'a> {
    /// What system `plan` is drawn from, and where that is in the score.
    fn slice(&self, plan: &SystemPlan) -> (Slice<'_>, Origin) {
        let s = self.s;
        let (m_first, m_last) = self.measures_of(plan);
        let base = m_first.saturating_sub(MEASURES_BEFORE);
        let w = Window { m_first, m_last, base, from: s.measures[base].start, start: s.measures[m_first].start, end: s.measures[m_last].start + s.measures[m_last].len };

        let mut slice = Slice {
            score: Score {
                header: vec![],
                parts: s.parts.iter().map(|p| Part { divisi_merged: vec![], ..p.clone() }).collect(),
                staves: vec![],
                measures: s.measures[base..(m_last + 2).min(s.measures.len())].to_vec(),
                marks: vec![],
                concert: s.concert,
                auto_marks: 0,
                chords: vec![],
                chord_kinds: vec![],
                mark_spans: vec![],
                chord_spans: vec![],
                chord_scopes: vec![],
                tweaks: s.tweaks.iter().filter(|x| x.0 >= w.from && x.0 <= w.end).cloned().collect(),
                // Who is shown is worked out; only that there are such players.
                condensed: s.condensed.iter().map(|_| CondensedGroup { holds: vec![], staves: vec![] }).collect(),
            },
            plan: SystemPlan {
                units: 0..plan.units.len(),
                around: Around { restated: plan.around.restated.iter().map(|r| r.as_ref().map(|(m, l)| (w.measure(*m), l.clone()))).collect(), ..plan.around.clone() },
                ..plan.clone()
            },
            events: vec![],
            shapes: vec![],
            beams: vec![],
            // With the one after, which its last barline can ask about.
            units: self.units[plan.units.start..(plan.units.end + 1).min(self.units.len())]
                .iter()
                // Where the notes go is in the plan.
                .map(|u| Unit { first: w.measure(u.first), last: w.measure(u.last), multirest: u.multirest, cols: vec![], width: 0.0, change_width: u.change_width, springs: None, stretch: 1.0 })
                .collect(),
            unit_of_measure: vec![],
            cue_up: vec![],
            chords: BTreeMap::new(),
            system_chord_bass: vec![],
            system_analysis: vec![],
            whole: vec![],
            octave_reach: vec![],
        };
        slice.unit_of_measure = (base..base + slice.score.measures.len()).map(|m| self.unit_of_measure[m].clamp(plan.units.start, plan.units.end) - plan.units.start).collect();

        let mut origin = Origin { measure: base, marks: vec![], chords: vec![], voices: vec![] };
        (slice.score.marks, origin.marks) = keep(&s.marks, |_, m| w.has(mark_measure(s, m)).then(|| m.clone()));
        (slice.score.chords, origin.chords) = keep(&s.chords, |_, c| w.has(s.measure_at(c.0)).then(|| c.clone()));
        slice.score.chord_scopes = origin.chords.iter().map(|&n| s.chord_scopes.get(n).copied().unwrap_or(0)).collect();
        slice.score.chord_kinds = origin.chords.iter().map(|&n| s.chord_kinds[n]).collect();
        slice.system_analysis = origin.chords.iter().map(|&n| self.system_analysis[n].clone()).collect();
        slice.system_chord_bass = origin.chords.iter().map(|&n| self.system_chord_bass[n]).collect();

        for si in 0..s.staves.len() {
            origin.voices.push(self.slice_staff(&mut slice, si, &w));
        }
        (slice, origin)
    }

    /// Add staff `si` to a slice. Of a staff that is not shown, only the
    /// signs, which the others make room for.
    fn slice_staff<'b>(&'b self, slice: &mut Slice<'b>, si: usize, w: &Window) -> Vec<VoiceOrigin> {
        let st = &self.s.staves[si];
        let shown = slice.plan.around.vis[si];
        // With the bar before, whose key a change cancels.
        let first_bar = st.bar_at(w.from).saturating_sub(1);
        let last_bar = (st.bar_at(w.end) + 1).min(st.bars.len().saturating_sub(1));
        let bars = st.bars.get(first_bar..=last_bar).unwrap_or(&[]).to_vec();
        let from = bars.first().map_or(w.from, |b| b.start).min(w.from);
        let inside = |t: Frac| t >= from && t <= w.end;

        let (mut voices, mut origins) = (vec![], vec![]);
        let (mut events, mut beams, mut whole) = (vec![], vec![], vec![]);
        for vi in 0..if shown { st.voices.len() } else { 0 } {
            let v = self.slice_voice(si, vi, w, first_bar, from);
            for (&(_, _, ei), c) in self.chords.range((si, vi, v.origin.event)..(si, vi, v.origin.event + v.events.events.len())) {
                slice.chords.insert((si, vi, ei - v.origin.event), c.clone());
            }
            voices.push(v.voice);
            events.push(v.events);
            beams.push(v.beams);
            whole.push(v.whole);
            origins.push(v.origin);
        }
        slice.events.push(events);
        // Filled in with the events.
        slice.shapes.push(vec![]);
        slice.beams.push(beams);
        slice.whole.push(whole);
        slice.cue_up.push(self.cue_up[si].get(w.base..=w.m_last).unwrap_or(&[]).to_vec());

        // Octave lines, cut to the system, and whether they go beyond it.
        let (mut octave_lines, mut reach) = (vec![], vec![]);
        for (line, r) in st.octave_lines.iter().zip(&self.octave_reach[si]).filter(|_| shown) {
            let near = r.is_some_and(|(a, b)| a <= w.m_last && b >= w.m_first);
            if near && notes_under(st, *line).any(|n| w.has(n.3)) {
                octave_lines.push((line.0.max(w.start), line.1.min(w.end + Frac::int(1)), line.2));
                reach.push(r.map(|(a, b)| (w.measure(a.max(w.m_first.saturating_sub(1))), w.measure(b))));
            }
        }
        slice.octave_reach.push(reach);

        let clefs: Vec<(Frac, ClefKind)> = w.in_effect(&st.clefs);
        slice.score.staves.push(std::sync::Arc::new(Staff {
            part: st.part,
            index_in_part: st.index_in_part,
            lines: st.lines,
            percussion: st.percussion,
            clefs,
            // For the editor, not for drawing: this, where the signs are
            // written, and what the evaluation has dealt with.
            clefs_by_hand: vec![],
            sources: StaffSources::default(),
            divisi_src: vec![],
            ossia_src: vec![],
            // Used up by the shapes.
            voice_blocks: vec![],
            octave_lines,
            keys: st.keys.get(first_bar..=last_bar.min(st.keys.len().saturating_sub(1))).unwrap_or(&[]).to_vec(),
            bars,
            inner_bars: st.inner_bars.iter().filter(|b| inside(b.0)).cloned().collect(),
            inner_keys: st.inner_keys.iter().filter(|k| inside(k.0)).cloned().collect(),
            chord_transposition: w.in_effect(&st.chord_transposition),
            voices,
            verses: st.verses,
            clefs_after: st.clefs_after.iter().filter(|t| inside(**t)).copied().collect(),
            tab: st.tab.clone(),
            divisi: st.divisi,
            ossia: st.ossia.clone(),
            place: st.place.clone(),
            tweaks: st.tweaks.iter().filter(|x| inside(x.0)).cloned().collect(),
        }));
        origins
    }

    /// The events `lo..hi` of a voice that a system is drawn from: its own,
    /// those next to them, and all that its slurs, hairpins and beams cover.
    fn events_for(&self, si: usize, vi: usize, w: &Window) -> (usize, usize) {
        let v = &self.s.staves[si].voices[vi];
        let ev = &v.events;
        debug_assert!(ev.windows(2).all(|p| p[0].measure <= p[1].measure), "events are in time order");
        let first = ev.partition_point(|e| e.measure < w.m_first);
        let after = ev.partition_point(|e| e.measure <= w.m_last);
        // At least one, if the voice has any: a voice with music counts as
        // one after its music ends.
        let mut lo = first.saturating_sub(EVENTS_BEFORE);
        let mut hi = (after + 1).min(ev.len());
        let spans = v.slurs.iter().copied().chain(v.hairpins.iter().map(|h| (h.start, h.end)));
        // Texts along a line are placed by the time of all of it.
        let lines = v.lines.iter().map(|l| (l.start, l.end, &l.tweak)).chain(v.text_lines.iter().map(|l| (l.start, l.end, &l.tweak)));
        let spread = v.lines.iter().filter(|l| l.spec.spread.is_some()).map(|l| (l.start, l.end));
        let spans = spans.chain(spread).chain(lines.filter(|l| tweak::texts(l.2.as_deref()).is_some()).map(|l| (l.0, l.1)));
        let pedal = Engraver::pedals_held(v, w.m_first).map(|a| (a, object_texts::pedal_end(v, a)));
        let pressed = (first..after).filter(|&i| ev[i].pedal == Some(true) && tweak::texts(ev[i].tweak(Obj::Pedal)).is_some_and(|t| !t.along.is_empty())).map(|a| (a, object_texts::pedal_end(v, a)));
        let spans = spans.chain(pedal).chain(pressed);
        for (a, b) in spans.filter(|&(a, b)| touches(ev, w, a, b)) {
            lo = lo.min(a);
            hi = hi.max(b + 1);
        }
        // So are those of an octave line, whose options are at its start.
        if ev.iter().any(|e| e.tweak(Obj::Ottava).is_some()) {
            let goes_on = |i: usize| ev[i].ottava != 0 && ev[i].ottava_by_hand == Some(true) && ev[i].ottava == ev[i - 1].ottava && ev[i - 1].ottava_by_hand == Some(true);
            while lo > 0 && lo < ev.len() && goes_on(lo) {
                lo -= 1;
            }
            while hi > 0 && hi < ev.len() && goes_on(hi) {
                hi += 1;
            }
        }
        let bent = |e: &Event| e.heads.iter().any(|h| h.bent > 0);
        let groups = &self.beams[si][vi];
        loop {
            let was = (lo, hi);
            for g in groups {
                let (Some(&a), Some(&b)) = (g.events.first(), g.events.last()) else { continue };
                if b >= lo && a < hi {
                    lo = lo.min(a);
                    hi = hi.max(b + 1);
                }
            }
            // How high the arrow of a bend goes adds up over the bends before.
            while lo > 0 && lo < ev.len() && bent(&ev[lo]) && bent(&ev[lo - 1]) {
                lo -= 1;
            }
            if was == (lo, hi) {
                return (lo, hi);
            }
        }
    }

    fn slice_voice(&self, si: usize, vi: usize, w: &Window, first_bar: usize, bars_from: Frac) -> VoiceSlice<'_> {
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let ev = &v.events;
        let (lo, hi) = self.events_for(si, vi, w);
        let whole = &self.whole[si][vi];
        let mut origin = VoiceOrigin { event: lo, ..Default::default() };

        // The groups in the slice are next to each other: none is cut.
        let (beams, groups) = keep(&self.beams[si][vi], |_, g| {
            (g.events.first()? >= &lo && g.events.last()? < &hi).then(|| BeamGroup { events: g.events.iter().map(|i| i - lo).collect(), dir: g.dir })
        });
        let events = EventSlice {
            events: &ev[lo..hi],
            shapes: &self.shapes[si][vi][lo..hi],
            event: lo,
            beam: groups.first().copied().unwrap_or(0),
            bar: first_bar,
            measures: (w.base, w.m_last + 1),
        };
        let near = |i: usize| events.near(i);

        let mut voice = Voice {
            events: vec![],
            tuplets: vec![],
            slurs: vec![],
            hairpins: vec![],
            lines: vec![],
            vlines: vec![],
            cue: v.cue,
            dyn_line: v.dyn_line,
            chords: v.chords,
            symbols: v.symbols,
            text_lines: vec![],
            counts: vec![],
            divisi: v.divisi,
            ossia: v.ossia,
            slot: v.slot,
        };
        // All slurs inside the slice, for those that others go over.
        (voice.slurs, origin.slurs) = keep(&v.slurs, |_, &(a, b)| (a >= lo && b < hi).then(|| (a - lo, b - lo)));
        (voice.hairpins, origin.hairpins) = keep(&v.hairpins, |_, h| {
            touches(ev, w, h.start, h.end).then(|| {
                let mut h = h.clone();
                (h.start, h.end) = (h.start - lo, h.end - lo);
                h
            })
        });
        (voice.lines, origin.lines) = keep(&v.lines, |_, l| {
            touches(ev, w, l.start, l.end).then(|| {
                let mut l = l.clone();
                (l.start, l.end) = (near(l.start), near(l.end));
                l
            })
        });
        (voice.text_lines, origin.text_lines) = keep(&v.text_lines, |_, l| {
            touches(ev, w, l.start, l.end).then(|| {
                let mut l = l.clone();
                (l.start, l.end) = (near(l.start), near(l.end));
                l
            })
        });
        (voice.vlines, origin.vlines) = keep(&v.vlines, |_, l| {
            w.has(ev[l.at].measure).then(|| {
                let mut l = l.clone();
                l.at -= lo;
                l
            })
        });
        (voice.tuplets, origin.tuplets) = keep(&v.tuplets, |_, t| {
            (w.has(ev[t.first].measure) && w.has(ev[t.last].measure)).then(|| {
                let mut t = t.clone();
                (t.first, t.last) = (t.first - lo, t.last - lo);
                t
            })
        });
        // Bar counts start at the slice's first bar, with its number.
        (voice.counts, origin.counts) = keep(&v.counts, |_, c| {
            (c.start < w.end && c.end > w.start).then(|| {
                let mut c = c.clone();
                if tweak::texts(c.tweak.as_deref()).is_some() {
                    c.whole = Some((c.from, st.bars.iter().filter(|b| b.start >= c.start && b.start < c.end).count() as u32));
                }
                c.from += st.bars[..first_bar].iter().filter(|b| b.start >= c.start && b.start < c.end).count() as u32;
                c.start = c.start.max(bars_from);
                c.end = c.end.min(w.end);
                c
            })
        });
        let whole = WholeVoice {
            hairpin_lanes: origin.hairpins.iter().map(|&i| whole.hairpin_lanes[i]).collect(),
            line_lanes: origin.lines.iter().map(|&i| whole.line_lanes[i]).collect(),
            spacers: whole.spacers,
        };
        VoiceSlice { voice, events, beams, whole, origin }
    }
}

struct VoiceSlice<'a> {
    /// Without its events.
    voice: Voice,
    events: EventSlice<'a>,
    beams: Vec<BeamGroup>,
    whole: WholeVoice,
    origin: VoiceOrigin,
}

/// Whether what goes from event `a` to event `b` is in the system.
fn touches(ev: &[Event], w: &Window, a: usize, b: usize) -> bool {
    ev[b].measure >= w.m_first && ev[a].measure <= w.m_last
}

// ── hashing ─────────────────────────────────────────────────────────────
//
// By content, floats by their bits. Each pattern names every field, so a
// field added later must be added here too.

fn hash_f64s<H: Hasher>(values: &[f64], state: &mut H) {
    values.len().hash(state);
    for v in values {
        v.to_bits().hash(state);
    }
}

impl Hash for Slice<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // `shapes` come with the events.
        let Slice { score, plan, events, shapes: _, beams, units, unit_of_measure, cue_up, chords, system_chord_bass, system_analysis, whole, octave_reach } = self;
        score.hash(state);
        plan.hash(state);
        events.hash(state);
        beams.hash(state);
        units.hash(state);
        unit_of_measure.hash(state);
        cue_up.hash(state);
        chords.hash(state);
        system_chord_bass.hash(state);
        system_analysis.hash(state);
        whole.hash(state);
        octave_reach.hash(state);
    }
}

impl Hash for SystemPlan {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let SystemPlan { units, first, prefix, indent, scale, unit_x, cols, widths, around } = self;
        units.hash(state);
        first.hash(state);
        hash_f64s(&[*prefix, *indent, *scale], state);
        hash_f64s(unit_x, state);
        cols.len().hash(state);
        for c in cols {
            c.len().hash(state);
            for (t, x, left) in c {
                t.hash(state);
                hash_f64s(&[*x, *left], state);
            }
        }
        hash_f64s(widths, state);
        around.hash(state);
    }
}

impl Hash for Unit {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // The rest is for spacing: a slice leaves it empty.
        let Unit { first, last, multirest, change_width, cols: _, width: _, springs: _, stretch: _ } = self;
        (first, last, multirest).hash(state);
        change_width.to_bits().hash(state);
    }
}

impl Hash for BeamGroup {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let BeamGroup { events, dir } = self;
        events.hash(state);
        dir.hash(state);
    }
}

impl Shape {
    /// Hash it with another number for its beam group.
    fn hash_as<H: Hasher>(&self, beam: Option<usize>, state: &mut H) {
        let Shape { stem, shared, hidden, head_dx, acc_dx, left, right, dot_x, rest_pos, beam: _, head_w, x_off, split, gap_acc, finger_left, finger_right, hands, sounding, levers, vline_left } = self;
        (stem, shared, hidden, rest_pos, beam, split, gap_acc).hash(state);
        hash_f64s(head_dx, state);
        acc_dx.len().hash(state);
        for x in acc_dx {
            x.map(f64::to_bits).hash(state);
        }
        hands.map(f64::to_bits).hash(state);
        hash_f64s(&[*left, *right, *dot_x, *head_w, *x_off, *finger_left, *finger_right, *sounding, *levers, *vline_left], state);
    }
}

impl Hash for ChordDrawn {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let ChordDrawn { markup, plain, width, top, bottom, glyphs, root_width, kind, lead, rows } = self;
        (markup, plain, glyphs, kind).hash(state);
        hash_f64s(&[*width, *top, *bottom, *root_width, *lead], state);
        rows.len().hash(state);
        for crate::figured_bass::Row { y, glyphs, right, hold, held } in rows {
            (hold, held, glyphs.len()).hash(state);
            hash_f64s(&[*y, *right], state);
            for (g, x) in glyphs {
                g.hash(state);
                x.to_bits().hash(state);
            }
        }
    }
}
