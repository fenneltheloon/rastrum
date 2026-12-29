//! Which notes go together: the hands of a keyboard player, the voices of a
//! staff, and their chords.

use super::{Bar, Timed};
use crate::pitch::Frac;

/// The most voices a staff is given.
const VOICES: usize = 4;

/// Notes struck and let go together, from the lowest.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Chord {
    pub start: Frac,
    pub end: Frac,
    pub keys: Vec<u8>,
    pub marks: Vec<String>,
}

/// Divide a keyboard player's notes between the right hand and the left.
/// Each hand stays near where it was and spans no more than a tenth.
pub(super) fn hands(notes: &[Timed]) -> (Vec<Timed>, Vec<Timed>) {
    let (mut right, mut left) = (vec![], vec![]);
    let (mut high, mut low) = (72.0, 48.0);
    let mut i = 0;
    while i < notes.len() {
        let n = notes[i..].iter().take_while(|x| x.start == notes[i].start).count();
        let mut group: Vec<Timed> = notes[i..i + n].to_vec();
        group.sort_by_key(|x| x.key);
        i += n;
        // The lowest `k` are the left hand's.
        let cost = |k: usize| {
            let of = |hand: &[Timed], at: f64, middle: f64| {
                let Some((a, b)) = hand.first().zip(hand.last()) else { return 0.0 };
                let span = (b.key - a.key) as f64;
                // Middle C is where the staves meet.
                let over: f64 = hand.iter().map(|x| ((60.0 - x.key as f64) * middle).max(0.0)).sum();
                hand.iter().map(|x| (x.key as f64 - at).abs()).sum::<f64>() + 4.0 * (span - 16.0).max(0.0) * hand.len() as f64 + over
            };
            of(&group[..k], low, -1.0) + of(&group[k..], high, 1.0)
        };
        let k = (0..=group.len()).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
        let mean = |h: &[Timed]| h.iter().map(|x| x.key as f64).sum::<f64>() / h.len() as f64;
        if k > 0 {
            low = 0.7 * low + 0.3 * mean(&group[..k]);
        }
        if k < group.len() {
            high = 0.7 * high + 0.3 * mean(&group[k..]);
        }
        left.extend(&group[..k]);
        right.extend(&group[k..]);
    }
    (right, left)
}

/// Notes that start and end together, by time and from the highest.
fn chords(notes: &[Timed]) -> Vec<Chord> {
    let mut sorted = notes.to_vec();
    sorted.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)).then(a.key.cmp(&b.key)));
    let mut out: Vec<Chord> = vec![];
    for n in sorted {
        match out.last_mut() {
            Some(c) if (c.start, c.end) == (n.start, n.end) => {
                if c.keys.last() != Some(&n.key) {
                    c.keys.push(n.key);
                }
            }
            _ => out.push(Chord { start: n.start, end: n.end, keys: vec![n.key], marks: vec![] }),
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start).then(b.keys.cmp(&a.keys)));
    out
}

/// Divide notes into voices, none of which has two chords at once. Music for
/// one voice is all in the first; where there are more, the first is the
/// highest.
pub(super) fn separate(notes: &[Timed]) -> Vec<Vec<Chord>> {
    let all = chords(notes);
    let mut lanes: Vec<Vec<Chord>> = vec![vec![]];
    let free = |lanes: &[Vec<Chord>], v: usize, t: Frac| lanes.get(v).and_then(|l| l.last()).is_none_or(|c| c.end <= t);
    for (i, c) in all.iter().enumerate() {
        // What sounds at the same time, before it or after.
        let over = |o: &&Chord| o.start < c.end && o.end > c.start;
        let before = all[..i].iter().rev().take(64).filter(over);
        let after = all[i + 1..].iter().take_while(|o| o.start < c.end).filter(over);
        let others: Vec<&Chord> = before.chain(after).collect();
        let above = others.iter().filter(|o| o.keys.last() > c.keys.last()).count();
        let wanted = above.min(VOICES - 1);
        let nearest = (0..VOICES).filter(|&v| free(&lanes, v, c.start)).min_by_key(|&v| (v.abs_diff(wanted), v));
        let v = nearest.unwrap_or_else(|| {
            // More than there are voices for: the lowest is cut short.
            let l = lanes[VOICES - 1].last_mut().expect("every voice is taken");
            l.end = c.start;
            VOICES - 1
        });
        if lanes.len() <= v {
            lanes.resize(v + 1, vec![]);
        }
        if lanes[v].last().is_some_and(|l| l.end <= l.start) {
            // It started together with this one.
            let mut l = lanes[v].pop().expect("there is one");
            l.keys.extend(&c.keys);
            l.keys.sort();
            l.keys.dedup();
            l.end = c.end;
            lanes[v].push(l);
        } else {
            lanes[v].push(c.clone());
        }
    }
    lanes
}

/// A drummer's hands and feet, as two voices. Drums are written with the
/// time to the next stroke, up to a beat.
pub(super) fn hands_and_feet(notes: &[Timed], bars: &[Bar], feet: impl Fn(u8) -> bool) -> Vec<Vec<Chord>> {
    let mut lanes: Vec<Vec<Chord>> = vec![vec![], vec![]];
    let mut sorted = notes.to_vec();
    sorted.sort_by(|a, b| a.start.cmp(&b.start).then(a.key.cmp(&b.key)));
    for n in sorted {
        let lane = &mut lanes[feet(n.key) as usize];
        match lane.last_mut() {
            Some(c) if c.start == n.start => {
                if !c.keys.contains(&n.key) {
                    c.keys.push(n.key);
                }
            }
            _ => lane.push(Chord { start: n.start, end: n.start, keys: vec![n.key], marks: vec![] }),
        }
    }
    for lane in &mut lanes {
        for i in 0..lane.len() {
            let start = lane[i].start;
            let bar = &bars[bars.partition_point(|b| b.start <= start).saturating_sub(1)];
            let beats = bar.time.beats();
            let end = bar.start + bar.len;
            // The end of the beat it is in.
            let beat = beats.iter().map(|b| bar.start + *b).find(|b| *b > start).unwrap_or(end).min(end);
            let next = lane.get(i + 1).map_or(beat, |n| n.start);
            lane[i].end = next.min(beat);
        }
    }
    if lanes[0].is_empty() {
        lanes.remove(0);
    }
    lanes
}
