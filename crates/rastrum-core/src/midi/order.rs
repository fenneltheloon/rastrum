//! The order in which the music is played: repeats, endings and jumps
//! (*D.C.*, *D.S.*, *Fine*, *To Coda*) followed.

use crate::ast::BarType;
use crate::model::{Mark, Measure, Score};
use crate::musicxml::part::endings;
use crate::musicxml::text::plain;
use crate::pitch::Frac;

/// A stretch of the score that is played without a jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stretch {
    /// Score time.
    pub from: Frac,
    pub to: Frac,
    /// When it is played.
    pub at: Frac,
    /// Which time through a repeat it is, from 1.
    pub pass: u32,
}

impl Stretch {
    /// When score time `t` of this stretch is played.
    pub fn played(&self, t: Frac) -> Frac {
        self.at + (t - self.from)
    }
}

/// An ending: its first and last measures and the times it is for.
struct Ending {
    first: usize,
    last: usize,
    times: Vec<u32>,
}

/// The endings of the score. Those that follow each other are one group,
/// which has the same `group` number.
fn endings_of(ms: &[Measure]) -> Vec<(usize, Ending)> {
    let mut out: Vec<(usize, Ending)> = vec![];
    let mut group = 0;
    for first in (0..ms.len()).filter(|&i| ms[i].volta.is_some()) {
        let stops = |i: usize| matches!(ms[i].bar_end, BarType::RepeatEnd | BarType::RepeatBoth | BarType::Final | BarType::Double) || i + 1 == ms.len() || ms[i + 1].volta.is_some();
        let last = (first..ms.len()).find(|&i| stops(i)).unwrap_or(first);
        let follows = out.last().filter(|(_, e)| e.last + 1 == first).map(|(_, e)| e.times.iter().copied().max().unwrap_or(0));
        if follows.is_none() {
            group += 1;
        }
        let mut times = endings(ms[first].volta.as_deref().unwrap_or(""));
        if times.is_empty() {
            times.push(follows.unwrap_or(0) + 1);
        }
        out.push((group, Ending { first, last, times }));
    }
    out
}

/// Where the jumps are, by measure.
#[derive(Default)]
struct Jumps {
    /// After these measures, back to the measure given.
    back: Vec<(usize, usize)>,
    /// The music ends after these, once it has jumped back.
    fine: Vec<usize>,
    /// After these, on to the coda, once it has jumped back.
    to_coda: Vec<usize>,
    coda: Option<usize>,
}

/// The measure at whose end something written at `t` happens. What is
/// written on a barline is for the bar before it if that is where a section
/// ends, else for the bar after.
fn ends_with(score: &Score, t: Frac) -> usize {
    let mi = score.measure_at(t);
    let m = &score.measures[mi];
    let closes = |k: BarType| matches!(k, BarType::Double | BarType::Final | BarType::RepeatEnd | BarType::RepeatBoth);
    if m.start == t && mi > 0 && closes(score.measures[mi - 1].bar_end) && !closes(m.bar_end) { mi - 1 } else { mi }
}

fn jumps(score: &Score) -> Jumps {
    let mut out = Jumps::default();
    let mut segno = None;
    let mut codas: Vec<Frac> = vec![];
    let mut back: Vec<(usize, bool)> = vec![];
    for (t, mark) in &score.marks {
        match mark {
            Mark::Segno => segno = segno.or(Some(score.measure_at(*t))),
            Mark::Coda => codas.push(*t),
            Mark::Text(m) => {
                let ends = || m.bar.map_or_else(|| ends_with(score, *t), |b| score.bar_text_measure(*t, b.start));
                let text = plain(&m.text, m.markup).to_lowercase();
                let starts = |names: &[&str]| names.iter().any(|n| text.starts_with(n));
                if starts(&["d.c.", "d. c.", "dc al", "da capo"]) {
                    back.push((ends(), false));
                } else if starts(&["d.s.", "d. s.", "ds al", "dal segno"]) {
                    back.push((ends(), true));
                } else if starts(&["to coda", "al coda"]) {
                    out.to_coda.push(ends());
                } else if text.trim_end_matches('.') == "fine" {
                    out.fine.push(ends());
                }
            }
            _ => {}
        }
    }
    codas.sort();
    // Two coda signs: the first says where to leave, the last where to go.
    if codas.len() > 1 && out.to_coda.is_empty() {
        let mi = score.measure_at(codas[0]);
        out.to_coda.push(if score.measures[mi].start == codas[0] { mi.saturating_sub(1) } else { mi });
    }
    out.coda = codas.last().map(|t| score.measure_at(*t));
    out.back = back.into_iter().filter_map(|(mi, to_segno)| Some((mi, if to_segno { segno? } else { 0 }))).collect();
    out
}

/// The measures as they are played, as stretches that follow each other.
pub(super) fn played(score: &Score) -> Vec<Stretch> {
    let ms = &score.measures;
    let endings = endings_of(ms);
    let jumps = jumps(score);
    let mut out: Vec<Stretch> = vec![];
    let mut at = Frac::ZERO;
    let (mut mi, mut start, mut pass) = (0, 0, 1);
    // Set once the music has jumped back: repeats are not played again.
    let mut jumped = false;
    let mut taken: Vec<usize> = vec![];
    // More than any score asks for, should its repeats not make sense.
    let most = ms.len().saturating_mul(100);
    for _ in 0..most {
        let Some(m) = ms.get(mi) else { break };
        let opens = m.repeat_start || mi > 0 && matches!(ms[mi - 1].bar_end, BarType::RepeatStart | BarType::RepeatBoth);
        if opens && mi != start {
            (start, pass) = (mi, 1);
        }
        let ending = endings.iter().find(|(_, e)| (e.first..=e.last).contains(&mi));
        let repeats = |i: usize| matches!(ms[i].bar_end, BarType::RepeatEnd | BarType::RepeatBoth);
        // The times the music before the endings is played, and whether this
        // is the last of its endings.
        let (total, last) = match ending {
            None => (2, true),
            Some((g, e)) => {
                let group: Vec<&Ending> = endings.iter().filter(|x| x.0 == *g).map(|x| &x.1).collect();
                let most = group.iter().flat_map(|e| &e.times).copied().max().unwrap_or(1);
                // An only ending is left out the last time.
                (if group.len() == 1 && repeats(e.last) { most + 1 } else { most }, group.last().is_some_and(|l| l.first == e.first))
            }
        };
        if let Some((_, e)) = ending.filter(|(_, e)| e.first == mi) {
            let skip = if jumped { repeats(e.last) && total > 1 } else { !e.times.contains(&pass) };
            if skip {
                mi = e.last + 1;
                if last && !jumped {
                    (start, pass) = (mi, 1);
                }
                continue;
            }
        }

        match out.last_mut() {
            Some(s) if s.to == m.start && s.pass == pass => s.to = m.start + m.len,
            _ => out.push(Stretch { from: m.start, to: m.start + m.len, at, pass }),
        }
        at = at + m.len;

        if repeats(mi) && !jumped {
            if pass < total {
                pass += 1;
                mi = start;
                continue;
            }
            (start, pass) = (mi + 1, 1);
        } else if ending.is_some_and(|(_, e)| e.last == mi) && last {
            (start, pass) = (mi + 1, 1);
        }
        if jumped && jumps.fine.contains(&mi) {
            break;
        }
        if let Some(coda) = jumps.coda.filter(|c| jumped && *c > mi && jumps.to_coda.contains(&mi)) {
            mi = coda;
            continue;
        }
        if let Some(&(_, to)) = jumps.back.iter().find(|b| b.0 == mi && !taken.contains(&mi)) {
            taken.push(mi);
            jumped = true;
            (mi, start, pass) = (to, to, 1);
            continue;
        }
        mi += 1;
    }
    out
}
