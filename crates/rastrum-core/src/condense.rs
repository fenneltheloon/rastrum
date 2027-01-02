//! Condensing: several players of the same instrument share one staff.
//!
//! Each bar of a condensed group is engraved in one of these modes, chosen by
//! comparing the players' music in that bar (following common orchestral
//! practice, as in Dorico's condensing):
//!
//! * **rest** – nobody plays: one set of rests.
//! * **solo** – one player plays: their music alone, labelled `1.` / `2.` when
//!   the player changes.
//! * **unison** – all players play the same notes: one line, labelled `a2` only
//!   straight after a solo (`condense.unison-labels`).
//! * **chords** – same rhythm, different pitches: chords on shared stems.
//! * **voices** – independent lines: player 1 stems up, player 2 stems down.
//!
//! Lines of spacers (`#dynamics[ … ]`, `#chords[ … ]`) are not voices: they come
//! along with their player's music. Where two players share a bar but their
//! dynamics disagree, the bar is in two voices, with the first player's
//! dynamics above the staff and the second's below (Gould, p. 323: dynamics
//! of independent lines go at the stem end of each part).
//!
//! Groups of more than two players are condensed only when every bar fits one
//! of the first four modes (or has at most two active players).
//!
//! Players who change instrument (`#instrument-change(…)`) share a staff only
//! while they play the same instrument: instruments with different
//! transpositions do not share one, even in a concert-pitch score (Gould,
//! p. 531). A player goes to a staff of their own, or back, at a system
//! break (Gould, p. 532, prefers that to a move inside a system). The score
//! then holds the shared staves and each player's own, and layout shows one
//! or the other per system (see [`CondensedGroup`]). While a player rests
//! between two instruments, either will do.
//!
//! Where they are apart, a player on a higher instrument goes above the
//! others (piccolo above flute), or stays in player order
//! (`condense.order`). A staff that is needed in two places is in the score
//! twice.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use crate::ast::{DynPlace, Markup};
use crate::instruments::Instrument;
use crate::tweak::{self, MarkTexts, Obj};
use crate::model::{used_transposition, CondensedGroup, Dir, EvKind, Event, Hairpin, Holding, InstrumentChange, Line, Measure, Part, Score, SharedStaff, Staff, Tuplet, VLine, Voice};
use crate::pitch::Frac;
use crate::style::Style;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Rest,
    Solo(usize),
    Unison,
    Chord,
    Voices(usize, usize),
    /// The players are on different instruments, each on their own staff.
    Apart,
}

/// Players to put on shared staves.
struct Group {
    /// Part indices, in score order.
    players: Vec<usize>,
    /// Named in `condense.groups`.
    explicit: bool,
}

pub fn condense(score: &mut Score, style: &Style) {
    let groups = find_groups(score, style);
    let sections = sections(score, style, &groups);
    if groups.is_empty() && sections.is_empty() {
        return;
    }
    let old_parts = std::mem::take(&mut score.parts);
    let old_staves = std::mem::take(&mut score.staves);
    let mut done = vec![false; old_parts.len()];
    for pi in 0..old_parts.len() {
        if done[pi] {
            continue;
        }
        let players = sections.iter().find(|s| s[0] == pi).cloned().unwrap_or_else(|| vec![pi]);
        for &p in &players {
            done[p] = true;
        }
        let holds = holdings(&players, &groups, &old_parts, &old_staves, score, style);
        // The staves two or more players share in some system.
        let mut shared: HashMap<Vec<usize>, Merged> = HashMap::new();
        for set in runs(&holds).iter().flat_map(|h| h.sets()).filter(|set| set.len() > 1).collect::<BTreeSet<_>>() {
            let members: Vec<usize> = set.iter().map(|&k| players[k]).collect();
            let alike = groups.iter().find(|g| g.players.contains(&members[0])).map_or(vec![], |g| alike(g, &old_parts, score.concert));
            let here: Vec<bool> = holds.iter().map(|h| set.iter().all(|&k| h.together[k] == h.together[set[0]])).collect();
            if let Some(m) = merge(&old_parts, &old_staves, &members, &alike, style, &score.measures, &here, score.concert) {
                shared.insert(set, m);
            }
        }
        // Every order of staves that some system needs, and the staves that
        // hold them all: a system shows some of them, in this order.
        let mut orders: Vec<Vec<Vec<usize>>> = runs(&holds).iter().map(|h| h.staves(&|set| shared.contains_key(set))).collect();
        orders.sort_by_key(|o| (o.len(), !o.is_sorted(), o.clone()));
        orders.dedup();
        let mut rows: Vec<Vec<usize>> = vec![];
        for order in &orders {
            let mut from = 0;
            for set in order {
                match rows[from..].iter().position(|r| r == set) {
                    Some(at) => from += at + 1,
                    None => {
                        rows.push(set.clone());
                        from = rows.len();
                    }
                }
            }
        }
        let mut staves = vec![];
        for set in rows {
            let new_index = score.parts.len();
            let first = score.staves.len();
            let (mut part, own, labels) = match shared.get(&set) {
                Some(m) => (m.part.clone(), vec![Arc::new(m.staff.clone())], m.labels.clone()),
                None => {
                    let p = &old_parts[players[set[0]]];
                    (p.clone(), old_staves[p.staves.clone()].to_vec(), vec![])
                }
            };
            for mut st in own {
                if st.part != new_index {
                    Arc::make_mut(&mut st).part = new_index;
                }
                // A key change that no player's own staff has there.
                for b in st.bars.iter().filter(|b| b.key_change) {
                    let mi = score.measure_at(b.start);
                    if score.measures[mi].start == b.start {
                        score.measures[mi].key_change = true;
                    }
                }
                score.staves.push(st);
            }
            part.staves = first..score.staves.len();
            score.parts.push(part);
            staves.push(SharedStaff { players: set, part: new_index, labels });
        }
        if orders.len() > 1 {
            score.condensed.push(CondensedGroup { holds, staves });
        }
    }
}

/// The players whose staves are put in order together, as part indices: each
/// group, and with it its neighbours who start on the same instrument if any
/// of them changes instrument (a third flute who takes the piccolo goes above
/// the staff of the first two).
fn sections(score: &Score, style: &Style, groups: &[Group]) -> Vec<Vec<usize>> {
    let parts = &score.parts;
    let mut id: Vec<usize> = (0..parts.len()).collect();
    let join = |id: &mut Vec<usize>, a: usize, b: usize| {
        let (to, from) = (id[a].min(id[b]), id[a].max(id[b]));
        id.iter_mut().filter(|x| **x == from).for_each(|x| *x = to);
    };
    for g in groups {
        g.players.iter().for_each(|&p| join(&mut id, g.players[0], p));
    }
    if style.condense.pair_same_instruments {
        let alone = |p: &Part| excluded(p, style) || p.staves.len() != 1;
        for run in (0..parts.len()).collect::<Vec<_>>().chunk_by(|&a, &b| !alone(&parts[a]) && !alone(&parts[b]) && parts[a].instrument.id == parts[b].instrument.id) {
            if run.iter().any(|&p| !parts[p].changes.is_empty()) {
                run.iter().for_each(|&p| join(&mut id, run[0], p));
            }
        }
    }
    (0..parts.len()).map(|k| (0..parts.len()).filter(|&p| id[p] == k).collect::<Vec<_>>()).filter(|s| s.len() > 1).collect()
}

/// What each of `players` holds in each measure.
fn holdings(players: &[usize], groups: &[Group], parts: &[Part], staves: &[Arc<Staff>], score: &Score, style: &Style) -> Vec<Holding> {
    // Lowest notes stand for how high an instrument is.
    let register = |i: &Instrument| i.range.map(|r| r.0).filter(|_| style.condense.order != "players");
    let mut out: Vec<Holding> = score
        .measures
        .iter()
        .map(|m| Holding { together: (0..players.len()).collect(), highest: vec![None; players.len()], held: players.iter().map(|&p| register(parts[p].instrument_at(m.start))).collect() })
        .collect();
    for (k, &p) in players.iter().enumerate() {
        for e in staves[parts[p].staves.clone()].iter().flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events).filter(|e| sounds(e)) {
            let h = &mut out[e.measure].highest[k];
            *h = (*h).max(register(parts[p].instrument_at(e.time)));
        }
    }
    for g in groups.iter().filter(|g| players.contains(&g.players[0])) {
        let at: Vec<usize> = g.players.iter().map(|p| players.iter().position(|q| q == p).unwrap()).collect();
        let together = Hands::of(g, &alike(g, parts, score.concert), parts, staves, score).together(score.measures.len());
        for (h, ids) in out.iter_mut().zip(together) {
            for (i, &id) in ids.iter().enumerate() {
                h.together[at[i]] = at[id];
            }
        }
    }
    out
}

/// What players hold over every run of measures, any of which a system can
/// hold: each different one once.
fn runs(holds: &[Holding]) -> BTreeSet<Holding> {
    let mut all = BTreeSet::new();
    let mut ending: BTreeSet<Holding> = BTreeSet::new();
    for h in holds {
        ending = ending.iter().map(|e| e.then(h)).chain([h.clone()]).collect();
        all.extend(ending.iter().cloned());
    }
    all
}

/// What the players of a group hold and play.
struct Hands {
    /// Per player and measure: the instruments played in it (each with the
    /// time it is taken up, inside the measure).
    plays: Vec<Vec<Vec<(Frac, &'static str)>>>,
    /// Per player and measure without notes: the instruments they may be
    /// taken to hold, from the one last played to the one played next.
    may: Vec<Vec<Vec<&'static str>>>,
}

impl Hands {
    fn of(group: &Group, alike: &[&'static str], parts: &[Part], staves: &[Arc<Staff>], score: &Score) -> Hands {
        let name = |i| counts_as(i, alike);
        let (mut plays, mut may) = (vec![], vec![]);
        for &p in &group.players {
            let part = &parts[p];
            let mut mine: Vec<Vec<(Frac, &'static str)>> = vec![vec![]; score.measures.len()];
            let mut events: Vec<&Event> = staves[part.staves.clone()].iter().flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events).filter(|e| sounds(e)).collect();
            events.sort_by_key(|e| e.time);
            for e in events {
                let id = name(part.instrument_at(e.time));
                let here = &mut mine[e.measure];
                if here.last().is_none_or(|l| l.1 != id) {
                    here.push((if here.is_empty() { Frac::ZERO } else { e.time }, id));
                }
            }
            let mut holds = vec![];
            for (m, meas) in score.measures.iter().enumerate() {
                let end = meas.start + meas.len;
                let before = mine[..m].iter().rev().find_map(|x| x.last()).map(|x| x.1);
                let after = mine[m..].iter().find_map(|x| x.first()).map(|x| x.1);
                let mut any = vec![before.unwrap_or(name(part.instrument_at(Frac::ZERO)))];
                any.push(name(part.instrument_at(meas.start)));
                any.extend(part.changes.iter().rfind(|c| c.time < end).map(|c| name(c.instrument)));
                any.extend(after);
                any.sort();
                any.dedup();
                holds.push(any);
            }
            plays.push(mine);
            may.push(holds);
        }
        Hands { plays, may }
    }

    /// For each of `n` measures, a number per player: the same for players
    /// who can share a staff there.
    fn together(&self, n: usize) -> Vec<Vec<usize>> {
        let count = self.plays.len();
        (0..n)
            .map(|m| {
                let playing: Vec<&Vec<(Frac, &str)>> = self.plays.iter().map(|p| &p[m]).collect();
                let resting = |k: usize| playing[k].is_empty();
                let keys: Vec<Vec<(Frac, &str)>> = (0..count)
                    .map(|k| {
                        if !resting(k) {
                            return playing[k].clone();
                        }
                        // The instrument that puts them with the most others,
                        // first of all with someone who plays.
                        let with = |id: &str| {
                            let play = playing.iter().filter(|p| p.len() == 1 && p[0].1 == id).count();
                            let rest = (0..count).filter(|&o| resting(o) && self.may[o][m].contains(&id)).count();
                            (play, rest)
                        };
                        let best = self.may[k][m].iter().copied().rev().max_by_key(|id| with(id)).unwrap_or_default();
                        vec![(Frac::ZERO, best)]
                    })
                    .collect();
                keys.iter().map(|k| keys.iter().position(|o| o == k).unwrap()).collect()
            })
            .collect()
    }
}

fn sounds(e: &Event) -> bool {
    matches!(e.kind, EvKind::Note | EvKind::Slash | EvKind::BarRepeat { .. })
}

/// Instruments that count as one: for an explicit group, its players'
/// starting instruments, if they are written alike (tuba and bass trombone).
fn alike(group: &Group, parts: &[Part], concert: bool) -> Vec<&'static str> {
    if !group.explicit {
        return vec![];
    }
    let written = |i: &Instrument| {
        let t = used_transposition(i, concert);
        // Octaves apart, the notes and the key signature are written alike.
        (t.steps.rem_euclid(7), t.semis.rem_euclid(12))
    };
    let starts = || group.players.iter().map(|&p| parts[p].instrument);
    let first = written(parts[group.players[0]].instrument);
    starts().filter(|i| written(i) == first).map(|i| i.id).collect()
}

/// What an instrument counts as, given the ones [`alike`].
fn counts_as(i: &'static Instrument, alike: &[&'static str]) -> &'static str {
    if alike.contains(&i.id) { alike[0] } else { i.id }
}

/// Whether a part's family is never condensed automatically.
fn excluded(p: &Part, style: &Style) -> bool {
    let fam = format!("{:?}", p.family).to_lowercase();
    style.condense.exclude_families.iter().any(|f| f.eq_ignore_ascii_case(&fam) || (f == "plucked-strings" && fam == "pluckedstrings"))
}

/// The players to condense, in groups of two or more.
fn find_groups(score: &Score, style: &Style) -> Vec<Group> {
    let cs = &style.condense;
    let parts = &score.parts;
    let mut used = vec![false; parts.len()];
    let mut groups: Vec<Group> = vec![];
    // Explicit groups first.
    for g in &cs.groups {
        let mut idx: Vec<usize> = g
            .iter()
            .filter_map(|id| {
                parts.iter().enumerate().position(|(i, p)| {
                    !used[i] && (p.name == *id || p.short == *id || p.instrument.id == id.as_str() || i.to_string() == *id)
                })
            })
            .collect();
        idx.sort();
        idx.dedup();
        if idx.len() > 1 {
            for &i in &idx {
                used[i] = true;
            }
            groups.push(Group { players: idx, explicit: true });
        }
    }
    if !cs.pair_same_instruments {
        return groups;
    }
    let mut add = |used: &mut Vec<bool>, players: Vec<usize>| {
        players.iter().for_each(|&i| used[i] = true);
        groups.push(Group { players, explicit: false });
    };
    // Runs of players who start on the same instrument.
    let max = cs.max_players.max(2) as usize;
    let mut i = 0;
    while i < parts.len() {
        if used[i] || excluded(&parts[i], style) || parts[i].staves.len() != 1 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < parts.len() && !used[j + 1] && parts[j + 1].instrument.id == parts[i].instrument.id && parts[j + 1].staves.len() == 1 {
            j += 1;
        }
        let run: Vec<usize> = (i..=j).collect();
        if run.len() > 1 {
            if run.len() == 4 && parts[i].instrument.id == "horn" && cs.horn_pairing.replace(' ', "") == "1.3,2.4" {
                add(&mut used, vec![run[0], run[2]]);
                add(&mut used, vec![run[1], run[3]]);
            } else {
                for chunk in run.chunks(max).filter(|c| c.len() > 1) {
                    add(&mut used, chunk.to_vec());
                }
            }
        }
        i = j + 1;
    }
    // Players left over who are both on some instrument, though they start on
    // different ones: clarinets in A and B♭.
    let played: Vec<Vec<&str>> = parts.iter().map(|p| played_instruments(p, &score.staves)).collect();
    let free = |used: &[bool], i: usize| !used[i] && !excluded(&parts[i], style) && parts[i].staves.len() == 1;
    let mut i = 0;
    while i < parts.len() {
        let mut run = vec![i];
        while free(&used, i) && run.len() < max && i + run.len() < parts.len() {
            let next = i + run.len();
            if !free(&used, next) || !run.iter().all(|&r| played[r].iter().any(|id| played[next].contains(id))) {
                break;
            }
            run.push(next);
        }
        i += run.len();
        if run.len() > 1 {
            add(&mut used, run);
        }
    }
    groups
}

/// The instruments a player has notes on.
fn played_instruments(part: &Part, staves: &[Arc<Staff>]) -> Vec<&'static str> {
    let mut ids: Vec<&str> = staves[part.staves.clone()].iter().flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events).filter(|e| sounds(e)).map(|e| part.instrument_at(e.time).id).collect();
    ids.sort();
    ids.dedup();
    ids
}

fn measure_events(v: &Voice, m: usize) -> Vec<usize> {
    v.events.iter().enumerate().filter(|(_, e)| e.measure == m).map(|(i, _)| i).collect()
}

fn rhythm(v: &Voice, idx: &[usize]) -> Vec<(Frac, Frac, bool, Option<usize>)> {
    idx.iter()
        .filter(|&&i| v.events[i].kind != EvKind::Skip)
        .map(|&i| {
            let e = &v.events[i];
            (e.time, e.dur, e.kind == EvKind::Note, e.tuplet.map(|_| 1))
        })
        .collect()
}

fn pitches(v: &Voice, idx: &[usize]) -> Vec<Vec<i32>> {
    idx.iter().map(|&i| v.events[i].heads.iter().map(|h| h.written.semitones()).collect()).collect()
}

/// Players on one staff.
struct Merged {
    part: Part,
    staff: Staff,
    /// See [`SharedStaff::labels`].
    labels: Vec<Option<String>>,
}

/// Merge the parts of `group` into one part with one staff, or `None` if the
/// music cannot be condensed. `here`: the measures where the players are on
/// the same instrument; the others are left empty.
fn merge(parts: &[Part], staves: &[Arc<Staff>], group: &[usize], alike: &[&'static str], style: &Style, measures: &[Measure], here: &[bool], concert: bool) -> Option<Merged> {
    let nmeasures = measures.len();
    // One notation staff each. A tab staff is one player's hands: two players'
    // fret numbers would land on the same strings, so tab alone is never
    // shared, and a linked tab staff is left out of a shared staff.
    let mut players: Vec<&Staff> = vec![];
    for &p in group {
        let mut notation = staves[parts[p].staves.clone()].iter().filter(|s| s.tab.is_none());
        players.push(notation.next()?);
        if notation.next().is_some() {
            return None;
        }
        // Nor one that is there only for some of the player's instruments
        // (see [`crate::doubling`]).
        let bars = &players.last()?.bars;
        let (from, to) = (bars.first()?.start, bars.last()?.end());
        if players.last()?.place.as_ref().is_some_and(|x| x.spans != [(from, to)]) {
            return None;
        }
    }
    // Strung alike: with another tuning or capo, the written notes of one
    // player are not the other's.
    // Only where they play on the shared staff: a player on the mandolin
    // elsewhere can still share with one who stays on the guitar.
    let strung = |p: usize, t: Frac| (parts[p].frets.as_ref().map(|f| (f.tuning_at(t), f.capo_at(t))), parts[p].read_as(t, concert, style));
    for (st, &p) in players.iter().zip(group) {
        let mut played = st.voices.iter().filter(|v| !v.cue).flat_map(|v| &v.events).filter(|e| here[e.measure] && sounds(e));
        if played.any(|e| strung(p, e.time) != strung(group[0], e.time)) {
            return None;
        }
    }
    let bar_starts: Vec<Frac> = players[0].bars.iter().map(|b| b.start).collect();
    if players.iter().any(|s| s.bars.iter().map(|b| b.start).collect::<Vec<_>>() != bar_starts) {
        return None;
    }
    // Octave lines added for one player are not the other's: read in place,
    // then chosen again for the shared staff.
    // The warnings and names of instrument changes are added at the end.
    let mut changes: Vec<ChangeText> = vec![];
    let players: Vec<Staff> = players
        .into_iter()
        .enumerate()
        .map(|(player, s)| {
            let mut s = s.clone();
            crate::clefs::without_lines(&mut s);
            for e in s.voices.iter_mut().flat_map(|v| &mut v.events) {
                let (time, measure) = (e.time, e.measure);
                let of_change = |t: &Markup| matches!(t.role, "instrument-change" | "instrument-label");
                changes.extend(e.texts.iter().filter(|t| of_change(t) && here[measure]).map(|t| ChangeText { player, time, measure, text: t.clone() }));
                e.texts.retain(|t| !of_change(t));
            }
            s
        })
        .collect();
    // Each player's music, and the lines of spacers beside it.
    let (mut voices, mut lines): (Vec<&Voice>, Vec<Vec<&Voice>>) = (vec![], vec![]);
    for s in &players {
        let (music, beside) = music_and_lines(s)?;
        voices.push(music);
        lines.push(beside);
    }
    let marks: Vec<Marks> = voices.iter().zip(&lines).map(|(v, l)| Marks::of(v, l)).collect();

    if !voices.iter().any(|v| v.events.iter().any(|e| here[e.measure] && sounds(e))) {
        return None;
    }

    // Choose a mode per measure.
    let mut modes = vec![];
    // Bars where the players' dynamics disagree.
    let mut disagree = vec![];
    for m in 0..nmeasures {
        if !here[m] {
            modes.push(Mode::Apart);
            disagree.push(false);
            continue;
        }
        let idx: Vec<Vec<usize>> = voices.iter().map(|v| measure_events(v, m)).collect();
        let playing: Vec<usize> = (0..voices.len()).filter(|&p| idx[p].iter().any(|&i| voices[p].events[i].kind == EvKind::Note)).collect();
        let span = idx[0].first().zip(idx[0].last()).map(|(&a, &b)| (voices[0].events[a].time, voices[0].events[b].end()));
        let differ = span.is_some_and(|(from, to)| playing.iter().enumerate().any(|(k, &a)| playing[k + 1..].iter().any(|&b| marks[a].disagree(&marks[b], from, to))));
        disagree.push(differ);
        let mode = match playing.len() {
            0 => Mode::Rest,
            1 => Mode::Solo(playing[0]),
            n => {
                let r0 = rhythm(voices[playing[0]], &idx[playing[0]]);
                let same_rhythm = playing.iter().all(|&p| rhythm(voices[p], &idx[p]) == r0) && n == voices.len() && !differ;
                let p0 = pitches(voices[playing[0]], &idx[playing[0]]);
                if same_rhythm && playing.iter().all(|&p| pitches(voices[p], &idx[p]) == p0) {
                    Mode::Unison
                } else if same_rhythm && style.condense.chords && no_crossing(&voices, &idx, &playing) {
                    Mode::Chord
                } else if n == 2 {
                    Mode::Voices(playing[0], playing[1])
                } else {
                    return None;
                }
            }
        };
        modes.push(mode);
    }

    let labels: Vec<String> = group.iter().enumerate().map(|(k, &p)| player_number(&parts[p].name).unwrap_or(k + 1).to_string()).collect();
    let mut out = vec![Voice::default(), Voice::default()];
    // (player, src event) → (dst voice, dst event)
    let mut map: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    let mut prev_label: Option<String> = None;
    let mut after_some = false;
    let mut in_force: Vec<Option<String>> = vec![None; nmeasures];
    for (m, mode) in modes.iter().enumerate() {
        let idx: Vec<Vec<usize>> = voices.iter().map(|v| measure_events(v, m)).collect();
        let Some(&first) = idx[0].first() else { continue };
        let m_start = voices[0].events[first].time;
        let m_end = idx[0].last().map(|&i| voices[0].events[i].end()).unwrap_or(m_start);
        let empty = || {
            let mut s = Event::new(m_start, m_end - m_start, 1, 0, EvKind::Skip, Default::default());
            s.measure = m;
            s.bar = voices[0].events[first].bar;
            s.scope = voices[0].events[first].scope;
            s
        };
        if *mode == Mode::Apart {
            out.iter_mut().for_each(|v| v.events.push(empty()));
            (prev_label, after_some) = (None, false);
            continue;
        }
        let (label, primary, secondary): (Option<String>, usize, Option<usize>) = match *mode {
            Mode::Rest | Mode::Apart => (None, 0, None),
            Mode::Solo(p) => (style.condense.player_labels.then(|| format!("{}.", labels[p])), p, None),
            Mode::Unison => (Some(unison_label(&style.condense.unison_label, labels.len())), 0, None),
            Mode::Chord => (Some(labels.join(".") + "."), 0, None),
            // Two of three or more: which two.
            Mode::Voices(a, b) if labels.len() > 2 => (style.condense.player_labels.then(|| format!("{}.{}.", labels[a], labels[b])), a, Some(b)),
            Mode::Voices(a, b) => (Some(labels.join(".") + "."), a, Some(b)),
        };
        // Copy the primary player's events into voice 0.
        let mut first_copied = None;
        for &i in &idx[primary] {
            let mut e = voices[primary].events[i].clone();
            e.stem = if secondary.is_some() { Some(Dir::Up) } else { None };
            if secondary.is_some() && disagree[m] {
                e.dyn_above = Some(true);
            }
            if *mode == Mode::Chord {
                for (p, pidx) in idx.iter().enumerate() {
                    if p == primary {
                        continue;
                    }
                    if let Some(&j) = pidx.iter().find(|&&j| voices[p].events[j].time == e.time) {
                        let other = &voices[p].events[j];
                        for h in &other.heads {
                            if !e.heads.iter().any(|x| x.written == h.written) {
                                e.heads.push(h.clone());
                            }
                        }
                        take_dynamics(&mut e, other);
                        e.sounding.extend(other.sounding.iter().cloned());
                        for t in &other.techniques {
                            if !e.techniques.iter().any(|x| x.0 == t.0) {
                                e.techniques.push(t.clone());
                            }
                        }
                        for a in &other.arts {
                            if !e.arts.contains(a) {
                                e.arts.push(*a);
                            }
                        }
                        crate::tweak::merge_marks(&mut e.tweaks, &other.tweaks);
                        map.insert((p, j), (0, out[0].events.len()));
                    }
                }
                e.heads.sort_by_key(|h| h.pos);
            }
            map.insert((primary, i), (0, out[0].events.len()));
            first_copied.get_or_insert(out[0].events.len());
            out[0].events.push(e);
        }
        if *mode == Mode::Unison {
            for (p, pidx) in idx.iter().enumerate() {
                for (k, &j) in pidx.iter().enumerate() {
                    if p != primary {
                        if let Some(&(_, d)) = idx[primary].get(k).and_then(|&pi| map.get(&(primary, pi))) {
                            map.insert((p, j), (0, d));
                            take_dynamics(&mut out[0].events[d], &voices[p].events[j]);
                        }
                    }
                }
            }
        }
        // Voice 1: the second player, or an invisible spacer.
        match secondary {
            Some(b) => {
                for &i in &idx[b] {
                    let mut e = voices[b].events[i].clone();
                    e.stem = Some(Dir::Down);
                    // The same dynamic is printed once.
                    if disagree[m] {
                        e.dyn_above = Some(false);
                    } else if let Some(a) = out[0].events.iter().rev().find(|x| x.time == e.time) {
                        let keep: Vec<bool> = dynamics_of(&e).iter().map(|d| !dynamics_of(a).contains(d)).collect();
                        let mut k = keep.iter();
                        e.dynamics.retain(|_| *k.next().unwrap());
                        if e.dynamic_spans.len() == keep.len() {
                            let mut k = keep.iter();
                            e.dynamic_spans.retain(|_| *k.next().unwrap());
                        }
                    }
                    map.insert((b, i), (1, out[1].events.len()));
                    out[1].events.push(e);
                }
            }
            None => out[1].events.push(empty()),
        }
        // Labels say which players play when some rest. When all play, the
        // staff's name says so; only one line straight after such a passage
        // would read as going on with fewer players, so it is marked `a2`.
        if *mode != Mode::Rest {
            let some_rest = matches!(mode, Mode::Solo(_)) || matches!(mode, Mode::Voices(..)) && labels.len() > 2;
            in_force[m] = Some(label.clone().filter(|_| some_rest).unwrap_or_default());
            let changed = match (&label, &prev_label) {
                (Some(l), Some(p)) => l != p,
                (Some(_), None) => some_rest || *mode == Mode::Unison,
                _ => false,
            };
            let show = changed
                && match style.condense.unison_labels.as_str() {
                    _ if some_rest => true,
                    "always" => true,
                    "never" => false,
                    _ => *mode == Mode::Unison && after_some && prev_label.is_some(),
                };
            if let (true, Some(l), Some(fc)) = (show, &label, first_copied) {
                out[0].events[fc].labels.push(l.clone());
            }
            after_some = some_rest;
            prev_label = label;
        }
    }

    // Spans: keep those whose ends land in the same voice.
    for (p, v) in voices.iter().enumerate() {
        for &(a, b) in &v.slurs {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, a)), map.get(&(p, b))) {
                if va == vb && ea < eb && !out[va].slurs.contains(&(ea, eb)) {
                    out[va].slurs.push((ea, eb));
                }
            }
        }
        for h in &v.hairpins {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, h.start)), map.get(&(p, h.end))) {
                if va == vb && ea < eb && !out[va].hairpins.iter().any(|x| x.start == ea && x.end == eb) {
                    out[va].hairpins.push(Hairpin { start: ea, end: eb, cresc: h.cresc, span: h.span, look: h.look.clone(), tweak: h.tweak.clone() });
                }
            }
        }
        for l in &v.lines {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, l.start)), map.get(&(p, l.end))) {
                if va == vb && ea <= eb && !out[va].lines.iter().any(|x| x.start == ea && x.end == eb && x.spec == l.spec) {
                    out[va].lines.push(Line { start: ea, end: eb, spec: l.spec.clone(), span: l.span, tweak: l.tweak.clone() });
                }
            }
        }
        for l in &v.vlines {
            if let Some(&(va, ea)) = map.get(&(p, l.at)) {
                if !out[va].vlines.iter().any(|x| x.at == ea) {
                    out[va].vlines.push(VLine { at: ea, spec: l.spec.clone(), span: l.span, tweak: l.tweak.clone() });
                }
            }
        }
        for (ti, t) in v.tuplets.iter().enumerate() {
            let mapped: Vec<(usize, usize)> = (t.first..=t.last).filter_map(|i| map.get(&(p, i)).copied()).collect();
            if mapped.len() != t.last - t.first + 1 || mapped.iter().any(|m| m.0 != mapped[0].0) {
                continue;
            }
            let dv = mapped[0].0;
            let (f, l) = (mapped[0].1, mapped.last().unwrap().1);
            if out[dv].tuplets.iter().any(|x| x.first == f) {
                continue;
            }
            let nt = out[dv].tuplets.len();
            out[dv].tuplets.push(Tuplet { num: t.num, den: t.den, first: f, last: l, span: t.span, tweak: t.tweak.clone() });
            for e in &mut out[dv].events[f..=l] {
                if e.tuplet.is_some() {
                    e.tuplet = Some(nt);
                }
            }
            let _ = ti;
        }
    }
    // Events whose tuplet was not carried over lose their tuplet reference.
    for v in &mut out {
        let valid: Vec<(usize, usize)> = v.tuplets.iter().map(|t| (t.first, t.last)).collect();
        for (i, e) in v.events.iter_mut().enumerate() {
            if e.tuplet.is_some() && !valid.iter().any(|&(f, l)| i >= f && i <= l) {
                e.tuplet = None;
            }
        }
    }

    // The lines of spacers, after the music.
    for (p, beside) in lines.iter().enumerate() {
        for line in beside {
            if let Some(v) = shared_line(line, p, &modes, &disagree, &out) {
                out.push(v);
            }
        }
    }

    let line = place_change_texts(changes, &labels, &modes, &mut out, style);
    out.extend(line);

    let mut staff = players[0].clone();
    staff.voices = out;
    // The shared part's names, not the first player's.
    staff.place = None;
    let leads = leads(&staff, group, parts, &players, measures, here, alike);
    follow(&mut staff, &players, &leads);
    let part = shared_part(&staff, group, parts, &labels, &leads);
    crate::clefs::choose_again(&mut staff, &part, concert, style);
    Some(Merged { part, staff, labels: in_force })
}

/// The player each bar of a shared staff takes its instrument from: its key,
/// clef and names. A player who rests may already hold another instrument.
fn leads(staff: &Staff, group: &[usize], parts: &[Part], players: &[Staff], measures: &[Measure], here: &[bool], alike: &[&'static str]) -> Vec<usize> {
    let mut lead = 0;
    let mut out = vec![];
    for (bi, b) in staff.bars.iter().enumerate() {
        let shared = measures.iter().zip(here).any(|(m, h)| *h && m.start < b.end() && m.start + m.len > b.start);
        let note = |k: usize| players[k].voices.iter().flat_map(|v| &v.events).find(|e| e.bar == bi && here[e.measure] && sounds(e)).map(|e| e.time);
        if let Some((k, t)) = (0..players.len()).find_map(|k| note(k).map(|t| (k, t))).filter(|_| shared) {
            let on = |k: usize| counts_as(parts[group[k]].instrument_at(t), alike);
            if on(lead) != on(k) {
                lead = k;
            }
        }
        out.push(lead);
    }
    out
}

/// Give a shared staff, a copy of the first player's, the keys and clefs of
/// the player who leads in each bar.
fn follow(staff: &mut Staff, players: &[Staff], leads: &[usize]) {
    if leads.iter().all(|&l| l == 0) {
        return;
    }
    let runs: Vec<(Frac, Frac, usize)> = staff.bars.iter().zip(leads).map(|(b, &l)| (b.start, b.end(), l)).collect();
    fn splice<T: Clone>(runs: &[(Frac, Frac, usize)], of: impl Fn(usize) -> Vec<(Frac, T)>) -> Vec<(Frac, T)> {
        let mut out: Vec<(Frac, T)> = vec![];
        for (i, &(from, to, k)) in runs.iter().enumerate() {
            let list = of(k);
            if i == 0 || runs[i - 1].2 != k {
                out.extend(list.iter().rev().find(|x| x.0 <= from).map(|x| (from, x.1.clone())));
            } else {
                out.extend(list.iter().filter(|x| x.0 == from).cloned());
            }
            out.extend(list.iter().filter(|x| x.0 > from && x.0 < to).cloned());
        }
        out
    }
    staff.clefs = splice(&runs, |k| players[k].clefs.clone());
    staff.clefs.dedup_by(|b, a| a.1 == b.1);
    staff.clefs_by_hand = splice(&runs, |k| players[k].clefs_by_hand.clone());
    staff.chord_transposition = splice(&runs, |k| players[k].chord_transposition.clone());
    staff.inner_keys = runs.iter().flat_map(|&(from, to, k)| players[k].inner_keys.iter().filter(move |x| x.0 > from && x.0 < to)).cloned().collect();
    for (bi, &k) in leads.iter().enumerate() {
        staff.keys[bi] = players[k].keys[bi];
        staff.bars[bi] = players[k].bars[bi].clone();
        if bi > 0 && leads[bi - 1] != k {
            let (before, now) = (staff.end_key(bi - 1), staff.keys[bi]);
            staff.bars[bi].key_change = (before.fifths(), before.mode) != (now.fifths(), now.mode);
        }
    }
}

/// The part of a shared staff: the instruments and names of the players who
/// lead, with everyone's numbers.
fn shared_part(staff: &Staff, group: &[usize], parts: &[Part], labels: &[String], leads: &[usize]) -> Part {
    let at = |k: usize, t: Frac| {
        let p = &parts[group[k]];
        let (name, short) = p.names_at(t);
        (p.instrument_at(t), shared_name(name, k, labels), shared_name(short, k, labels))
    };
    let base = &parts[group[0]];
    let (mut instrument, mut name, mut short) = at(leads.first().copied().unwrap_or(0), Frac::ZERO);
    let mut part = Part { instrument, name: name.clone(), short: short.clone(), changes: vec![], players: group.iter().flat_map(|&p| parts[p].players.clone()).collect(), ..base.clone() };
    for (b, &k) in staff.bars.iter().zip(leads) {
        let inside = parts[group[k]].changes.iter().map(|c| c.time).filter(|t| *t > b.start && *t < b.end());
        for time in std::iter::once(b.start).chain(inside) {
            let now = at(k, time);
            if now.0.id != instrument.id || (&now.1, &now.2) != (&name, &short) {
                (instrument, name, short) = now;
                let (scope, span) = parts[group[k]].changes.iter().rfind(|c| c.time <= time).map(|c| (c.scope, c.span)).unwrap_or_default();
                part.changes.push(InstrumentChange { time, instrument, staff: None, slot: 0, name: name.clone(), short: short.clone(), label: name.clone(), label_short: short.clone(), written: time, scope, span, tweak: None });
            }
        }
    }
    part
}

/// Player `k`'s name with everyone's numbers: `Flute 1` and `Cl. 1 (A)` of
/// players 1 and 2 become `Flute 1.2` and `Cl. 1.2 (A)`.
fn shared_name(name: &str, k: usize, labels: &[String]) -> String {
    let nums = labels.join(".");
    let words: Vec<&str> = name.split(' ').collect();
    match words.iter().position(|w| w.trim_end_matches('.') == labels[k]) {
        Some(at) if player_number(name).is_none() => words.iter().enumerate().map(|(i, w)| if i == at { nums.as_str() } else { w }).collect::<Vec<_>>().join(" "),
        _ => format!("{} {}", strip_number(name), nums),
    }
}

/// The warning before a player's instrument change, or the name after it.
struct ChangeText {
    player: usize,
    time: Frac,
    measure: usize,
    text: Markup,
}

/// Put the texts of instrument changes on a shared staff: once if every
/// player has it, else with the player's number (`2. To Flute`: Gould,
/// p. 532). Returns a line of spacers for those with no note or rest there.
fn place_change_texts(texts: Vec<ChangeText>, labels: &[String], modes: &[Mode], out: &mut [Voice], style: &Style) -> Option<Voice> {
    let mut placed: Vec<(Frac, Markup)> = vec![];
    for c in &texts {
        let everyone = (0..labels.len()).all(|p| texts.iter().any(|o| (o.player, o.time) == (p, c.time) && (o.text.role, &o.text.text) == (c.text.role, &c.text.text)));
        let mut text = c.text.clone();
        if everyone {
            if c.player > 0 {
                continue;
            }
        } else if !(c.text.role == "instrument-label" && style.condense.player_labels && modes[c.measure] == Mode::Solo(c.player)) {
            // (A solo is labelled with the player's number already.)
            text.text = if text.markup { format!("{}\\. {}", labels[c.player], text.text) } else { format!("{}. {}", labels[c.player], text.text) };
        }
        placed.push((c.time, text));
    }
    let mut spacers = vec![];
    for (time, text) in placed {
        match out.iter_mut().flat_map(|v| &mut v.events).find(|e| e.time == time && e.kind != EvKind::Skip) {
            Some(e) => e.texts.push(text),
            None => spacers.push((time, text)),
        }
    }
    if spacers.is_empty() {
        return None;
    }
    // One spacer per measure, divided where a text goes.
    let mut line = Voice::default();
    for whole in out[0].events.chunk_by(|a, b| a.measure == b.measure) {
        let (start, end) = (whole[0].time, whole[whole.len() - 1].end());
        let mut times: Vec<Frac> = std::iter::once(start).chain(spacers.iter().map(|s| s.0).filter(|t| *t > start && *t < end)).collect();
        times.sort();
        times.dedup();
        for (i, &t) in times.iter().enumerate() {
            let mut e = Event::new(t, times.get(i + 1).copied().unwrap_or(end) - t, 1, 0, EvKind::Skip, Default::default());
            (e.measure, e.bar, e.scope) = (whole[0].measure, whole[0].bar, whole[0].scope);
            e.texts = spacers.iter().filter(|s| s.0 == t).map(|s| s.1.clone()).collect();
            line.events.push(e);
        }
    }
    Some(line)
}

/// The label of a unison of `n` players: `a2` for two, `a3` for three.
fn unison_label(label: &str, n: usize) -> String {
    label.strip_suffix('2').map_or(label.to_string(), |a| format!("{a}{n}"))
}

/// A dynamic that only one player has holds for the others.
fn take_dynamics(e: &mut Event, other: &Event) {
    if e.dynamics.is_empty() {
        e.dynamics = other.dynamics.clone();
        e.dynamic_spans = other.dynamic_spans.clone();
        for (o, t) in other.tweaks.iter().filter(|t| matches!(t.0, Obj::Dynamic(_)) && !e.tweaks.iter().any(|x| x.0 == t.0)).cloned().collect::<Vec<_>>() {
            e.tweaks.push((o, t));
        }
    }
}

/// A staff's one voice of music and its lines of spacers, or `None` if it has
/// several voices of music.
fn music_and_lines(staff: &Staff) -> Option<(&Voice, Vec<&Voice>)> {
    let is_line = |v: &Voice| v.dyn_line.is_some() || v.chords.is_some() || v.events.iter().all(|e| e.kind == EvKind::Skip);
    let mut music = staff.voices.iter().enumerate().filter(|(_, v)| !is_line(v)).map(|(i, _)| i);
    let main = music.next().unwrap_or(0);
    if music.next().is_some() {
        return None;
    }
    let lines = staff.voices.iter().enumerate().filter(|(i, _)| *i != main).map(|(_, v)| v).collect();
    Some((staff.voices.get(main)?, lines))
}

/// A dynamic and the texts beside it.
type Dynamic<'a> = (&'a str, Option<&'a MarkTexts>);

/// A hairpin: start, end, crescendo and the texts along it.
type HairpinMark<'a> = (Frac, Frac, bool, Option<&'a MarkTexts>);

fn dynamics_of(e: &Event) -> Vec<Dynamic<'_>> {
    e.dynamics.iter().map(|d| (d.as_str(), tweak::texts(e.tweaks.iter().find(|t| matches!(t.0, Obj::Dynamic(n) if n == d)).map(|t| &t.1)))).collect()
}

/// A player's dynamics and hairpins, on notes and in dynamics lines.
struct Marks<'a> {
    dynamics: Vec<(Frac, Vec<Dynamic<'a>>)>,
    hairpins: Vec<HairpinMark<'a>>,
}

impl<'a> Marks<'a> {
    fn of(music: &'a Voice, lines: &[&'a Voice]) -> Self {
        let voices = || std::iter::once(music).chain(lines.iter().copied());
        Marks {
            dynamics: voices().flat_map(|v| &v.events).filter(|e| !e.dynamics.is_empty()).map(|e| (e.time, dynamics_of(e))).collect(),
            hairpins: voices().flat_map(|v| v.hairpins.iter().map(|h| hairpin_times(v, h))).collect(),
        }
    }

    /// Do the marks of two players contradict each other between `from` and
    /// `to`? A mark that only one of them has holds for both.
    fn disagree(&self, other: &Marks, from: Frac, to: Frac) -> bool {
        let here = |t: Frac| t >= from && t < to;
        let inside = |a: &Marks, b: &Marks| a.dynamics.iter().any(|(t, _)| here(*t) && b.hairpins.iter().any(|h| h.0 < *t && *t < h.1));
        self.dynamics.iter().any(|(t, d)| here(*t) && other.dynamics.iter().any(|(u, e)| t == u && d != e))
            || inside(self, other)
            || inside(other, self)
            || self.hairpins.iter().any(|a| a.0 < to && a.1 > from && other.hairpins.iter().any(|b| b.0 < to && b.1 > from && a != b && a.0 < b.1 && b.0 < a.1))
    }
}

fn hairpin_times<'a>(v: &Voice, h: &'a Hairpin) -> HairpinMark<'a> {
    (v.events[h.start].time, v.events[h.end].time, h.cresc, tweak::texts(h.tweak.as_deref()))
}

/// Player `p`'s line of spacers for the shared staff: without the bars where
/// the player's music is not shown, and without what is already on the staff
/// (`out`). `None` if nothing is left of it.
fn shared_line(line: &Voice, p: usize, modes: &[Mode], disagree: &[bool], out: &[Voice]) -> Option<Voice> {
    let shown = |m: usize| match modes.get(m) {
        Some(Mode::Apart) => false,
        Some(Mode::Solo(q)) => p == *q,
        Some(Mode::Voices(a, b)) => p == *a || p == *b,
        _ => true,
    };
    // Both players' dynamics are printed in full, on either side.
    let apart = |m: usize| disagree.get(m) == Some(&true) && matches!(modes.get(m), Some(Mode::Voices(..)));
    let mut v = line.clone();
    for e in &mut v.events {
        if !shown(e.measure) {
            let mut blank = Event::new(e.time, e.dur, e.log, e.dots, EvKind::Skip, e.span);
            (blank.measure, blank.bar, blank.tuplet, blank.scope) = (e.measure, e.bar, e.tuplet, e.scope);
            *e = blank;
            continue;
        }
        let printed: Vec<&Event> = out.iter().flat_map(|o| &o.events).filter(|x| x.time == e.time).collect();
        if apart(e.measure) {
            if line.dyn_line.is_none_or(|place| place == DynPlace::Auto) {
                e.dyn_above = Some(matches!(modes[e.measure], Mode::Voices(a, _) if a == p));
            }
        } else if printed.iter().any(|x| dynamics_of(x) == dynamics_of(e)) {
            e.dynamics.clear();
            e.dynamic_spans.clear();
        }
        e.texts.retain(|t| !printed.iter().any(|x| x.texts.iter().any(|u| u.text == t.text)));
        if out.iter().filter(|o| o.symbols == line.symbols).flat_map(|o| &o.events).any(|x| x.time == e.time && x.chord_symbol == e.chord_symbol) {
            e.chord_symbol = None;
        }
        if printed.iter().any(|x| x.pedal == e.pedal) {
            e.pedal = None;
        }
    }
    let starts = |i: usize| shown(line.events[i].measure);
    let time = |v: &Voice, i: usize| v.events[i].time;
    v.hairpins.retain(|h| {
        let t = hairpin_times(line, h);
        starts(h.start) && (apart(line.events[h.start].measure) || !out.iter().any(|o| o.hairpins.iter().any(|x| hairpin_times(o, x) == t)))
    });
    v.lines.retain(|l| {
        let t = (time(line, l.start), time(line, l.end));
        starts(l.start) && !out.iter().any(|o| o.lines.iter().any(|x| x.spec == l.spec && tweak::texts(x.tweak.as_deref()) == tweak::texts(l.tweak.as_deref()) && (time(o, x.start), time(o, x.end)) == t))
    });
    v.text_lines.retain(|l| starts(l.start) && !out.iter().any(|o| o.text_lines.iter().any(|x| x.label == l.label && tweak::texts(x.tweak.as_deref()) == tweak::texts(l.tweak.as_deref()) && time(o, x.start) == time(line, l.start))));
    v.vlines.retain(|l| starts(l.at));
    v.counts.retain(|n| !out.iter().any(|o| o.counts.iter().any(|x| (x.start, x.end) == (n.start, n.end))));
    let spans = v.hairpins.len() + v.lines.len() + v.text_lines.len() + v.vlines.len() + v.counts.len();
    let marked = |e: &Event| {
        !(e.dynamics.is_empty() && e.texts.is_empty() && e.labels.is_empty() && e.arts.is_empty() && e.drawbars.is_empty() && e.stop_jambs.is_empty()) || e.chord_symbol.is_some() || e.pedal.is_some() || e.harp_pedals.is_some()
    };
    (spans > 0 || v.events.iter().any(marked)).then_some(v)
}

/// The players' pitches never cross (each player at or below the previous).
fn no_crossing(voices: &[&Voice], idx: &[Vec<usize>], playing: &[usize]) -> bool {
    for w in playing.windows(2) {
        let (a, b) = (w[0], w[1]);
        for (&i, &j) in idx[a].iter().zip(idx[b].iter()) {
            let lo_a = voices[a].events[i].heads.iter().map(|h| h.written.semitones()).min();
            let hi_b = voices[b].events[j].heads.iter().map(|h| h.written.semitones()).max();
            if let (Some(x), Some(y)) = (lo_a, hi_b) {
                if y > x {
                    return false;
                }
            }
        }
    }
    true
}

fn player_number(name: &str) -> Option<usize> {
    name.rsplit(' ').next()?.trim_end_matches('.').parse().ok()
}

fn strip_number(name: &str) -> String {
    match name.rsplit_once(' ') {
        Some((head, tail)) if tail.trim_end_matches('.').parse::<usize>().is_ok() => head.to_string(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{engrave, Options};
    use serde_json::json;

    fn condensed(src: &str) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options { style: json!({"condense.enabled": true}), ..Default::default() };
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        crate::model::build(&sources, &doc, &opts, &style, &mut diags)
    }

    #[test]
    fn players_whose_staff_changes_kind() {
        let run = |a: &str, b: &str| {
            let src = format!("#set condense(enabled: true)\n#set tab(show: \"notation\")\n{a}\n{b}\n#part(oboe)[ g1 | g | g |. ]");
            engrave(&src, &Options::default()).unwrap().systems[0].clone()
        };
        let names = |s: &crate::render::SystemOut| s.texts.iter().filter(|t| t.role == "name").map(|t| t.text.clone()).collect::<Vec<_>>();
        // Guitars that take up the mandolin, together or not: the notation
        // goes on, and is shared as for any other doubling.
        let gtr = |n: u8| format!("#part(guitar{n})[ e4 g b e | #instrument-change(mandolin) g4 b d g | b a g f |. ]");
        assert_eq!(names(&run(&gtr(1), &gtr(2))), ["Guitar 1.2", "Oboe"]);
        // They share where both are on the guitar, though one leaves it.
        let sys = |k: usize| {
            let src = format!("#set condense(enabled: true)\n#set tab(show: \"notation\")\n{}\n#part(guitar2)[ c4 e g c | c e g c |. ]\n#part(oboe)[ g1 | g |. ]", "#part(guitar1)[ e4 g b e | #break #instrument-change(mandolin) g4 b d g |. ]");
            names(&engrave(&src, &Options::default()).unwrap().systems[k])
        };
        assert_eq!((sys(0), sys(1).len()), (vec!["Guitar 1.2".to_string(), "Oboe".to_string()], 3));
        // A flautist with a staff for the triangle is on staves of their own.
        for staff in ["new", "change"] {
            let second = format!("#part(flute2)[ e'4 f g a | #instrument-change(triangle, staff: {staff}) x4 x x x | x1 |. ]");
            let sys = run("#part(flute1)[ g'4 a b c | d1 | c |. ]", &second);
            assert_eq!(names(&sys).iter().filter(|n| *n == "Flute").count(), 2, "{:?}", names(&sys));
        }
    }

    #[test]
    fn pairs_merge_with_modes() {
        let s = condensed(
            "#part(horn1, name: \"Horn 1\")[ c4 d e f | g1 | c4 d e f | R | ]\n\
             #part(horn2, name: \"Horn 2\")[ c4 d e f | R  | a,4 b c d | e1 | ]\n\
             #part(trumpet)[ c1 | d | e | f | ]",
        );
        assert_eq!(s.parts.len(), 2);
        assert_eq!(s.parts[0].name, "Horn 1.2");
        let v0 = &s.staves[0].voices[0];
        // Only the solos are labelled.
        let labels: Vec<_> = v0.events.iter().flat_map(|e| e.labels.clone()).collect();
        assert_eq!(labels, vec!["1.", "2."]);
        // Chords in bar 3: two heads per event.
        let bar3: Vec<_> = v0.events.iter().filter(|e| e.measure == 2).collect();
        assert!(bar3.iter().all(|e| e.heads.len() == 2));
    }

    #[test]
    fn independent_lines_become_voices() {
        let s = condensed("#part(flute1, name: \"Flute 1\")[ c'4 d e f ]\n#part(flute2, name: \"Flute 2\")[ a2 g ]");
        assert_eq!(s.staves.len(), 1);
        assert_eq!(s.staves[0].voices[1].events.len(), 2);
        assert!(s.staves[0].voices[1].events.iter().all(|e| e.stem == Some(crate::model::Dir::Down)));
    }

    /// The dynamics on the first staff: (time in quarters, dynamic, side).
    fn dynamics(s: &crate::model::Score) -> Vec<(f64, String, Option<bool>)> {
        let mut all: Vec<_> = s.staves[0].voices.iter().flat_map(|v| &v.events).flat_map(|e| e.dynamics.iter().map(|d| (e.time.f64() * 4.0, d.clone(), e.dyn_above))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all
    }

    fn flutes(one: &str, two: &str) -> crate::model::Built {
        condensed(&format!("#part(flute1, name: \"Flute 1\")[ {one} ]\n#part(flute2, name: \"Flute 2\")[ {two} ]"))
    }

    #[test]
    fn lines_of_spacers_are_not_voices() {
        let d = |t: f64, s: &str, side| (t, s.to_string(), side);
        let hairpins = |s: &crate::model::Score| s.staves[0].voices.iter().map(|v| v.hairpins.len()).sum::<usize>();
        // The same line for both players is printed once.
        let line = "#dynamics[ 2-p 2-< | 1-f ]";
        let s = flutes(&format!("{line} c1 | d1"), &format!("{line} c1 | d1"));
        assert_eq!((s.staves.len(), hairpins(&s)), (1, 1));
        assert_eq!(dynamics(&s), [d(0.0, "p", None), d(4.0, "f", None)]);
        // One player's line holds for both, and the same mark on a note and in a line is one mark.
        let s = flutes(&format!("{line} c1 | d1"), "c1-p | d1-f");
        assert_eq!((s.staves.len(), hairpins(&s)), (1, 1));
        assert_eq!(dynamics(&s).len(), 2);
        let s = flutes("c1 | d1", "c1-p | b1-f");
        assert_eq!(dynamics(&s).len(), 2);
        // Only the marks of the player shown in a solo bar.
        let s = flutes("#dynamics[ 1-p | 1-f ] c1 | R", "#dynamics[ 1-mf | 1-f ] R | d1");
        assert_eq!(dynamics(&s), [d(0.0, "p", None), d(4.0, "f", None)]);
        // Chord symbols and voices of spacers do not count either.
        assert_eq!(flutes("#chords[ C 1 ] c1", "c1").staves.len(), 1);
        assert_eq!(flutes("#voices[ c1 ][ s1 ]", "c1").staves.len(), 1);
        // Two voices of music still do.
        assert_eq!(flutes("#voices[ e1 ][ c1 ]", "c1").staves.len(), 2);
    }

    #[test]
    fn labels_when_all_play() {
        let labels = |set: &str, one: &str, two: &str| -> Vec<String> {
            let s = condensed(&format!("{set}\n#part(flute1)[ {one} ]\n#part(flute2)[ {two} ]"));
            assert_eq!(s.staves.len(), 1);
            s.staves[0].voices[0].events.iter().flat_map(|e| e.labels.clone()).collect()
        };
        let always = "#set condense(unison-labels: always)";
        let never = "#set condense(unison-labels: never)";
        // Unison, chord, unison: the staff's name says that both play.
        let (one, two) = ("c1 | e | c", "c1 | c | c");
        assert!(labels("", one, two).is_empty());
        assert_eq!(labels(always, one, two), ["a2", "1.2.", "a2"]);
        // One line after a solo would read as the solo going on, across rests too.
        let (one, two) = ("c1 | R | c", "R | R | c1");
        assert_eq!(labels("", one, two), ["1.", "a2"]);
        assert_eq!(labels(never, one, two), ["1."]);
        // Two notes after a solo speak for themselves.
        assert_eq!(labels("", "c1 | e | c", "R | c1 | c"), ["1."]);
        // Three players: which two play.
        let s = condensed("#set condense(max-players: 3)\n#part(flute1)[ e1 | c ]\n#part(flute2)[ R | c1 ]\n#part(flute3)[ c1 | c ]");
        let all: Vec<String> = s.staves[0].voices[0].events.iter().flat_map(|e| e.labels.clone()).collect();
        assert_eq!(all, ["1.3.", "a3"]);
    }

    #[test]
    fn dynamics_that_disagree_go_on_either_side() {
        let d = |t: f64, s: &str, side| (t, s.to_string(), side);
        for (one, two) in [("#dynamics[ 1-p | 1-f ] c1 | d1", "#dynamics[ 1-mf | 1-f ] c1 | d1"), ("c1-p | d1-f", "c1-mf | d1-f")] {
            let s = flutes(one, two);
            assert_eq!(dynamics(&s), [d(0.0, "p", Some(true)), d(0.0, "mf", Some(false)), d(4.0, "f", None)], "{one}");
            assert_eq!(s.staves[0].voices[1].events[0].kind, crate::model::EvKind::Note);
        }
        let s = flutes("#dynamics[ 2-< 2-f ] c1", "#dynamics[ 2-> 2-p ] c1");
        assert_eq!(s.staves[0].voices.iter().map(|v| v.hairpins.len()).sum::<usize>(), 2);
        // Three players who disagree keep their staves.
        let s = condensed(
            "#set condense(max-players: 3)\n#part(flute1)[ #dynamics[ 1-p ] c1 ]\n#part(flute2)[ #dynamics[ 1-f ] c1 ]\n#part(flute3)[ c1 ]",
        );
        assert_eq!(s.staves.len(), 3);
    }

    #[test]
    fn fretted_parts_share_notation_only() {
        let two = |tab: &str, more: &str| {
            condensed(&format!(
                "{more}\n#part(guitar1, name: \"Guitar 1\")[ {tab} e4 g b e ]\n#part(guitar2, name: \"Guitar 2\")[ {tab} c4 e g c ]"
            ))
        };
        let group = "#set condense(groups: [[\"Guitar 1\", \"Guitar 2\"]])";
        // Notation is shared as for any instrument; tab never is.
        assert_eq!(two("#tab(show: notation)", "").staves.len(), 1);
        assert_eq!(two("#tab(show: tab)", "").staves.len(), 2);
        assert_eq!(two("#tab(show: tab)", group).staves.len(), 2);
        // Linked staves stay as they are, unless asked: then without the tab.
        assert_eq!(two("", "").staves.len(), 4);
        let s = two("", group);
        assert_eq!((s.parts.len(), s.staves.len()), (1, 1));
        assert!(s.staves[0].tab.is_none());
        // Players with different tunings or capos do not share a staff.
        let s = condensed("#part(guitar1)[ #tab(show: notation) e4 g b e ]\n#part(guitar2)[ #tab(show: notation) #capo(fret: 2) e4 g b e ]");
        assert_eq!(s.staves.len(), 2);
    }

    #[test]
    fn strings_are_not_condensed() {
        let s = condensed("#part(violin1)[ c1 ]\n#part(violin2)[ c1 ]");
        assert_eq!(s.staves.len(), 2);
        let out = engrave("#set condense(enabled: true)\n#part(violin1)[ c1 ]\n#part(violin2)[ c1 ]", &Options::default()).unwrap();
        assert_eq!(out.systems[0].staves.len(), 2);
    }

    /// The parts shown in each system of `src`, divided at its `#break`s.
    fn systems(s: &crate::model::Score) -> Vec<Vec<String>> {
        let mut out = vec![];
        let mut first = 0;
        for (m, meas) in s.measures.iter().enumerate() {
            if meas.break_after || m + 1 == s.measures.len() {
                let hidden: Vec<usize> = s.condensed.iter().flat_map(|g| {
                    let shown: Vec<usize> = g.shown(first, m).iter().map(|x| x.part).collect();
                    g.staves.iter().map(|x| x.part).filter(move |p| !shown.contains(p))
                }).collect();
                let t = meas.start;
                out.push(s.parts.iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, p)| p.names_at(t).0.to_string()).collect());
                first = m + 1;
            }
        }
        out
    }

    const PICCOLO: &str = "#part(flute1, name: \"Flute 1\")[ g'1 | a | #break a | g | #break g | a ]\n\
        #part(flute2, name: \"Flute 2\")[ e'1 | r1 | #instrument-change(piccolo) c1 | r1 | #instrument-change(flute) r1 | d,1 ]";

    #[test]
    fn a_doubling_player_leaves_the_shared_staff() {
        let s = condensed(PICCOLO);
        assert_eq!(systems(&s), [vec!["Flute 1.2"], vec!["Piccolo", "Flute 1"], vec!["Flute 1.2"]]);
        // The shared staff is empty where the players are apart.
        let shared = &s.staves[0].voices[0];
        assert!(shared.events.iter().filter(|e| e.measure == 2).all(|e| e.kind == crate::model::EvKind::Skip));
        // Who changes instrument is said on it.
        let texts: Vec<&str> = s.staves[0].voices.iter().flat_map(|v| &v.events).flat_map(|e| &e.texts).map(|t| t.text.as_str()).collect();
        // ("To Flute" is in a system where they are apart, unless it ends sooner.)
        assert_eq!(texts, ["2\\. To Piccolo", "2\\. To Flute", "2. Flute"]);
        // Players who never part keep only the shared staff.
        assert!(condensed("#part(flute1)[ c'1 ]\n#part(flute2)[ a1 ]").condensed.is_empty());
    }

    #[test]
    fn labels_are_said_again_on_the_shared_staff() {
        // Flute 1 is alone from bar 2; its label is in a system on two staves.
        let src = format!("#set condense(enabled: true)\n{PICCOLO}\n#part(oboe)[ c1 | c | c | c | c | c ]");
        let out = engrave(&src, &Options::default()).unwrap();
        let labels = |i: usize| -> Vec<&str> { out.systems[i].texts.iter().filter(|t| t.role == "label").map(|t| t.text.as_str()).collect() };
        assert_eq!(out.systems.iter().map(|s| s.staves.iter().filter(|y| y.is_finite()).count()).collect::<Vec<_>>(), [2, 3, 2]);
        assert_eq!((labels(0), labels(1), labels(2)), (vec!["1."], vec![], vec!["1."]));
    }

    #[test]
    fn clarinets_meet_on_one_instrument() {
        let s = condensed(
            "#key(d, major)\n\
             #part(clarinet1, name: \"Clarinet 1\")[ d1 | r1 | #break #instrument-change(clarinet-a) d1 | e | r1 | r1 | #instrument-change(clarinet) d1 ]\n\
             #part(clarinet2, name: \"Clarinet 2\", instrument: clarinet-a)[ d1 | r1 | r1 | c | #instrument-change(clarinet) r1 | r1 | b1 ]",
        );
        assert_eq!(systems(&s), [vec!["Clarinet 1", "Clarinet 2"], vec!["Clarinet 1.2"]]);
        let staff = &s.staves[0];
        assert_eq!(s.parts[0].instrument_at(crate::pitch::Frac::int(2)).id, "clarinet-a");
        // In F major on A clarinets, and in E major on B♭ clarinets.
        let fifths: Vec<i32> = staff.keys.iter().map(|k| k.fifths() as i32).collect();
        assert_eq!((fifths[2], fifths[3], fifths[6]), (-1, -1, 4));
        // Players who never play the same instrument are not paired.
        assert_eq!(condensed("#part(clarinet1)[ c1 ]\n#part(clarinet2, instrument: clarinet-a)[ c1 ]").parts.len(), 2);
        // Nor on a staff written for one of them, if asked to share it.
        let group = "#set condense(groups: [[\"0\", \"1\"]])\n";
        assert_eq!(condensed(&format!("{group}#part(clarinet1)[ c1 ]\n#part(clarinet2, instrument: clarinet-a)[ c1 ]")).staves.len(), 2);
        assert_eq!(condensed(&format!("{group}#part(tuba)[ c,1 ]\n#part(bass-trombone)[ c,1 ]")).staves.len(), 1);
    }

    #[test]
    fn a_shared_staff_follows_the_player_who_plays() {
        // Clarinet 1 rests, still on the B♭ clarinet, when clarinet 2 comes in on the A clarinet.
        let s = condensed(
            "#key(d, major)\n\
             #part(clarinet1, name: \"Clarinet 1\")[ d1 | r1 | r1 | #instrument-change(clarinet-a) d1 ]\n\
             #part(clarinet2, name: \"Clarinet 2\")[ d1 | #instrument-change(clarinet-a) d1 | d1 | d1 ]",
        );
        assert!(s.condensed.is_empty());
        let st = &s.staves[0];
        assert_eq!(st.keys.iter().map(|k| k.fifths() as i32).collect::<Vec<_>>(), [4, -1, -1, -1]);
        assert_eq!(st.bars.iter().map(|b| b.key_change).collect::<Vec<_>>(), [false, true, false, false]);
    }

    #[test]
    fn two_of_three_share_a_staff() {
        let s = condensed(
            "#set condense(max-players: 3)\n\
             #part(flute1, name: \"Flute 1\")[ c'1 | #break c | #break c ]\n\
             #part(flute2, name: \"Flute 2\")[ e1 | e | #break e ]\n\
             #part(flute3, name: \"Flute 3\")[ c1 | #instrument-change(piccolo) c | #instrument-change(flute) c ]",
        );
        assert_eq!(systems(&s), [vec!["Flute 1.2.3"], vec!["Piccolo", "Flute 1.2"], vec!["Flute 1.2.3"]]);
    }

    #[test]
    fn names_of_shared_staves() {
        let two = ["1".to_string(), "2".to_string()];
        assert_eq!(super::shared_name("Flute 2", 1, &two), "Flute 1.2");
        assert_eq!(super::shared_name("Cl. 2 (A)", 1, &two), "Cl. 1.2 (A)");
        assert_eq!(super::shared_name("Clarinet in A", 0, &two), "Clarinet in A 1.2");
    }

    #[test]
    fn higher_instruments_go_above() {
        // The third flute is not on the first two's staff, but in their section.
        let three = |set: &str, id: &str| {
            condensed(&format!(
                "{set}\n#part(flute1, name: \"Flute 1\")[ c'1 | #break c | #break c ]\n#part(flute2, name: \"Flute 2\")[ g1 | g | g ]\n\
                 #part(flute3, name: \"Flute 3\")[ e1 | #instrument-change({id}) e | #instrument-change(flute) e ]\n#part(oboe)[ c1 | c | c ]"
            ))
        };
        let middle = |set: &str, id: &str| systems(&three(set, id))[1].clone();
        assert_eq!(systems(&three("", "piccolo")), [vec!["Flute 1.2", "Flute 3", "Oboe"], vec!["Piccolo", "Flute 1.2", "Oboe"], vec!["Flute 1.2", "Flute 3", "Oboe"]]);
        assert_eq!(middle("#set condense(order: players)", "piccolo"), ["Flute 1.2", "Piccolo", "Oboe"]);
        assert_eq!(middle("", "alto-flute"), ["Flute 1.2", "Alto Flute", "Oboe"]);
        // A higher first player's neighbour goes above when the first goes low.
        let s = condensed("#part(clarinet1, name: \"Clarinet 1\")[ #instrument-change(bass-clarinet) c1 | #break #instrument-change(clarinet) c ]\n#part(clarinet2, name: \"Clarinet 2\")[ c1 | c ]");
        assert_eq!(systems(&s), [vec!["Clarinet 2", "Bass Clarinet"], vec!["Clarinet 1.2"]]);
        // Clarinets in A and B♭ are as high as each other.
        let s = condensed("#part(clarinet1, name: \"Clarinet 1\")[ #instrument-change(clarinet-a) c1 | #break #instrument-change(clarinet) c ]\n#part(clarinet2, name: \"Clarinet 2\")[ c1 | c ]");
        assert_eq!(systems(&s)[0], ["Clarinet in A", "Clarinet 2"]);
    }
}
