//! What a file shows that the engraving of its import does not.

use std::collections::HashMap;

use super::build::{Looks, NoteKey, Shown};
use crate::instruments::ClefKind;

impl Looks {
    pub fn is_empty(&self) -> bool {
        self.forced.is_empty() && self.beams.is_empty() && self.clefs.is_empty() && self.ottavas.is_empty()
    }
}

/// What has to be written for the engraving to look as the file does.
pub(super) fn looks(file: &[Shown], ours: &[Shown]) -> Looks {
    let mut out = Looks::default();
    for (pi, (f, o)) in file.iter().zip(ours).enumerate() {
        for (key, n) in &f.notes {
            if n.accidental && o.notes.get(key).is_some_and(|m| !m.accidental) {
                out.forced.insert(*key);
            }
        }
        beams(f, o, &mut out);
        let tab = |c: &[(_, ClefKind)]| c.iter().all(|c| c.1 == ClefKind::Tab);
        for (k, c) in f.clefs.iter().enumerate() {
            if !c.is_empty() && !tab(c) && o.clefs.get(k).is_some_and(|x| x != c) {
                out.clefs.insert((pi, k));
            }
        }
        for (k, l) in f.ottavas.iter().enumerate() {
            // Ends may stand a little apart: what counts is where they start.
            let starts = |v: &[(_, _, i32)]| v.iter().map(|o| (o.0, o.2)).collect::<Vec<(crate::pitch::Frac, i32)>>();
            if o.ottavas.get(k).is_some_and(|x| starts(x) != starts(l) || x.iter().zip(l).any(|(a, b)| a.1 != b.1)) {
                out.ottavas.insert((pi, k));
            }
        }
    }
    out
}

/// How many notes of the file are not in the engraving. (It may have more:
/// a length that no value makes up is of several notes tied.)
pub(super) fn missing(file: &[Shown], ours: &[Shown]) -> usize {
    file.iter().enumerate().filter(|(_, p)| !p.percussion).map(|(i, p)| p.notes.keys().filter(|k| !k.4 && ours.get(i).is_none_or(|o| !o.notes.contains_key(k))).count()).sum()
}

/// The beamed groups of a part, each by the first notes of its chords, and
/// the notes with flags.
fn groups(p: &Shown) -> (Vec<Vec<NoteKey>>, Vec<NoteKey>) {
    let mut notes: Vec<(&NoteKey, &super::build::Note)> = p.notes.iter().filter(|(k, n)| !k.4 && n.first && n.place.0 != usize::MAX).collect();
    notes.sort_by_key(|(k, n)| (k.1, n.place));
    let mut out: Vec<Vec<NoteKey>> = vec![];
    let mut open: HashMap<(usize, usize), Vec<NoteKey>> = HashMap::new();
    let mut flags = vec![];
    for (k, n) in notes {
        let lane = (k.1, n.place.0);
        match n.beam.as_deref() {
            Some("begin") => {
                open.insert(lane, vec![*k]);
            }
            Some("continue") => open.entry(lane).or_default().push(*k),
            Some("end") => {
                let mut g = open.remove(&lane).unwrap_or_default();
                g.push(*k);
                if g.len() > 1 {
                    out.push(g);
                }
            }
            _ if n.flagged => flags.push(*k),
            _ => {}
        }
    }
    (out, flags)
}

fn beams(f: &Shown, o: &Shown, out: &mut Looks) {
    let (theirs, flags) = groups(f);
    // A file without beams leaves them to the program that reads it.
    if theirs.is_empty() {
        return;
    }
    let (own, _) = groups(o);
    let in_group: HashMap<NoteKey, usize> = own.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |k| (*k, i))).collect();
    let mut bracketed = std::collections::HashSet::new();
    for g in &theirs {
        if in_group.get(&g[0]).is_none_or(|i| own[*i] != *g) && g.iter().all(|k| o.notes.contains_key(k)) {
            out.beams.entry(g[0]).or_default().push("[");
            out.beams.entry(g[g.len() - 1]).or_default().push("]");
            bracketed.extend(g.iter().copied());
        }
    }
    for k in flags {
        let Some(g) = in_group.get(&k).map(|i| &own[*i]) else { continue };
        // Alone between brackets it has a flag by itself.
        let at = g.iter().position(|x| *x == k).unwrap_or(0);
        let free = |i: Option<&NoteKey>| i.is_some_and(|x| !bracketed.contains(x));
        if free(at.checked_sub(1).and_then(|i| g.get(i))) || free(g.get(at + 1)) {
            out.beams.entry(k).or_default().push("nobeam");
        }
    }
}
// TEMP
pub(super) fn debug_missing(a: &[Shown], b: &[Shown]) {
    for (i, p) in a.iter().enumerate() {
        let o = &b[i];
        let mut x: Vec<_> = p.notes.keys().filter(|k| !k.4 && !o.notes.contains_key(k)).collect(); x.sort();
        let mut y: Vec<_> = o.notes.keys().filter(|k| !k.4 && !p.notes.contains_key(k)).collect(); y.sort();
        eprintln!("part {i}: file {} ours {} missing {} {:?}\n  extra {} {:?}", p.notes.len(), o.notes.len(), x.len(), &x[..x.len().min(3)], y.len(), &y[..y.len().min(3)]);
    }
}
