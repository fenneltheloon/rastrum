//! Where the player can turn the page (`layout.page-turns`): how long the
//! rests are around the end of a system. Gould (*Behind Bars*, pp. 559–561)
//! plans page turns around the longest rests, in seconds rather than bars,
//! and Ross (p. A-4) ends the page with the rest. Of a keyboard part, one
//! hand is enough (Ross, p. A-5).

use super::Engraver;
use crate::midi::performance::{tempo_marks, DEFAULT_TEMPO};
use crate::model::EvKind;
use crate::pitch::Frac;

/// Time enough to turn a page, in seconds (Gould, p. 560).
pub(super) const SECONDS: f64 = 4.0;

/// The longest rest worth telling apart, in seconds.
const LONGEST: f64 = 60.0;

/// What [`Engraver::turn_after`] reads of the whole score.
pub(super) struct Turns {
    /// Per part and staff: from when to when it plays, in order, with no
    /// overlaps.
    busy: Vec<Vec<Vec<(Frac, Frac)>>>,
    tempos: Vec<(Frac, f64)>,
}

impl Engraver<'_> {
    /// The rests to turn pages in, when this output's pages end at them.
    pub(super) fn turns(&self) -> Option<&Turns> {
        let wanted = self.page.height_mm.is_some()
            && self.o.line_width_mm.is_none()
            && match self.st.layout.page_turns.as_str() {
                "rests" => true,
                "none" => false,
                _ => self.o.is_part_score(),
            };
        wanted.then(|| self.turn_rests.get_or_init(|| self.read_turns()))
    }

    fn read_turns(&self) -> Turns {
        let busy = |si: usize| {
            let music = self.s.staves[si].voices.iter().filter(|v| !v.cue && v.dyn_line.is_none() && v.chords.is_none());
            let mut plays: Vec<(Frac, Frac)> = music.flat_map(|v| &v.events).filter(|e| matches!(e.kind, EvKind::Note | EvKind::BarRepeat { .. } | EvKind::Slash)).map(|e| (e.time, e.end())).collect();
            plays.sort();
            let mut merged: Vec<(Frac, Frac)> = vec![];
            for (from, to) in plays {
                match merged.last_mut() {
                    Some(last) if from <= last.1 => last.1 = last.1.max(to),
                    _ => merged.push((from, to)),
                }
            }
            merged
        };
        let parts = self.s.parts.iter().map(|p| p.staves.clone().filter(|&si| self.s.staves[si].ossia.is_none()).map(busy).collect());
        Turns { busy: parts.collect(), tempos: tempo_marks(self.s) }
    }

    /// Seconds to turn the page in after unit `k`: the rests that end and
    /// start there. Of a part's staves, the one that rests longest counts; of
    /// several players who share the music, the one who rests least. 0 where
    /// pages do not end at rests.
    pub(super) fn turn_after(&self, k: usize) -> f64 {
        let Some(turns) = self.turns() else { return 0.0 };
        let last = &self.s.measures[self.units[k].last];
        let t = last.start + last.len;
        let end = self.s.measures.last().map_or(t, |m| m.start + m.len);
        let free = |staff: &Vec<(Frac, Frac)>| {
            let next = staff.partition_point(|b| b.0 < t);
            let from = next.checked_sub(1).map_or(Frac::ZERO, |i| staff[i].1);
            let to = staff.get(next).map_or(end, |b| b.0);
            if from > t { 0.0 } else { (to - from).f64() }
        };
        let wholes = turns.busy.iter().filter(|p| !p.is_empty()).map(|p| p.iter().map(free).fold(0.0, f64::max)).fold(f64::INFINITY, f64::min);
        let quarters = turns.tempos.iter().rev().find(|m| m.0 <= t).map_or(DEFAULT_TEMPO, |m| m.1);
        let seconds = (wholes * 4.0 * 60.0 / quarters).min(LONGEST);
        (seconds * 100.0).round() / 100.0
    }
}
