//! Ossia staves (`#ossia[ … ]`): an alternative to a passage, on a small
//! staff beside the part's for as long as it lasts.
//!
//! Following Gould (*Behind Bars*, "The ossia" and "Cue stave"): the ossia
//! staff is cue-sized (`ossia.size`), above the part's staff unless asked
//! otherwise, labelled *ossia*, and present only over its music, which may
//! start and end anywhere in a bar. Layout draws its lines only there and
//! joins it to the part's staff with dotted barlines.
//!
//! While the music is read, an ossia is a voice of its staff (so that it is
//! transposed, split at barlines and spelled with the rest); here those
//! voices move to an ossia staff next to it, one above and one below as
//! their ossias ask.

use crate::instruments::ClefKind;
use crate::model::{OssiaStaff, Part, Staff};
use crate::pitch::Frac;
use crate::style::Style;

pub fn apply(parts: &mut [Part], staves: &mut Vec<Staff>, style: &Style) {
    if staves.iter().all(|s| s.ossia_src.is_empty()) {
        return;
    }
    let old = std::mem::take(staves);
    let default_above = style.ossia.place != "below";
    for (pi, part) in parts.iter_mut().enumerate() {
        let first = staves.len();
        // Staves drawn in one place stay together (`crate::doubling`).
        let place = |s: &Staff| s.place.as_ref().map(|p| (p.slot, p.row));
        for row in old[part.staves.clone()].chunk_by(|a, b| place(a).is_some() && place(a) == place(b)) {
        let (mut aboves, mut mains, mut belows) = (vec![], vec![], vec![]);
        for st in row {
            let mut main = st.clone();
            main.ossia_src.clear();
            main.voices.retain(|v| v.ossia.is_none());
            let mut above = None;
            let mut below = None;
            for want_above in [true, false] {
                let ids: Vec<usize> = (0..st.ossia_src.len()).filter(|&i| st.ossia_src[i].spec.above.unwrap_or(default_above) == want_above && st.ossia_src[i].end > st.ossia_src[i].start).collect();
                if ids.is_empty() {
                    continue;
                }
                let o = ossia_staff(st, &ids, want_above, style);
                if want_above {
                    above = Some(o);
                } else {
                    below = Some(o);
                }
            }
            aboves.extend(above);
            mains.push(main);
            belows.extend(below);
        }
        for mut s in aboves.into_iter().chain(mains).chain(belows) {
            s.part = pi;
            staves.push(s);
        }
        }
        for (k, s) in staves[first..].iter_mut().enumerate() {
            s.index_in_part = k;
        }
        part.staves = first..staves.len();
    }
}

/// The ossia staff holding ossias `ids` of `st`.
fn ossia_staff(st: &Staff, ids: &[usize], above: bool, style: &Style) -> Staff {
    let mut o = st.clone();
    o.ossia_src.clear();
    o.divisi = None;
    o.place = None;
    o.verses = 0;
    o.voices = st.voices.iter().filter(|v| v.ossia.is_some_and(|i| ids.contains(&i))).cloned().collect();
    for v in &mut o.voices {
        v.ossia = None;
    }
    // Its clefs: one at the start of each ossia (asked for, or the staff's
    // there), and those written inside.
    let mut srcs: Vec<_> = ids.iter().map(|&i| &st.ossia_src[i]).collect();
    srcs.sort_by_key(|s| s.start);
    let mut clefs: Vec<(Frac, ClefKind)> = vec![];
    for s in &srcs {
        let c = s.spec.clef.as_deref().and_then(ClefKind::parse).unwrap_or_else(|| st.clef_at(s.start));
        clefs.push((s.start, c));
        clefs.extend(s.clefs.iter().filter(|c| c.0 > s.start && c.0 < s.end).copied());
    }
    clefs.sort_by_key(|c| c.0);
    clefs.dedup_by_key(|c| c.0);
    if clefs.first().is_none_or(|c| !c.0.is_zero()) {
        clefs.insert(0, (Frac::ZERO, clefs.first().map_or(st.clefs[0].1, |c| c.1)));
    }
    o.clefs = clefs;
    o.clefs_by_hand = vec![(Frac::ZERO, true)];
    o.octave_lines.clear();
    // A clef at a barline goes after it, with room made there.
    o.clefs_after = srcs.iter().map(|s| s.start).filter(|t| st.bars.iter().any(|b| b.start == *t)).collect();
    o.sources.clefs.clear();
    // Staff positions in its own clefs.
    if !o.percussion && o.tab.is_none() {
        let clefs = o.clefs.clone();
        let clef_at = |t: Frac| clefs.iter().rev().find(|c| c.0 <= t).map_or(clefs[0].1, |c| c.1);
        for v in &mut o.voices {
            for e in &mut v.events {
                let middle = clef_at(e.time).info().middle;
                for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())).chain(&mut e.sounding) {
                    h.pos = h.written.diatonic() - middle;
                }
                e.heads.sort_by_key(|h| (h.pos, h.written.alter));
            }
        }
    }
    let segments = srcs.iter().map(|s| (s.start, s.end, s.spec.label.clone().unwrap_or_else(|| style.ossia.label.clone()))).collect();
    o.ossia = Some(OssiaStaff { segments, scale: style.ossia.size.clamp(0.3, 1.0), above });
    o
}

#[cfg(test)]
mod tests {
    use crate::{engrave, Options};

    fn build(src: &str) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options::default();
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        crate::model::build(&sources, &doc, &opts, &style, &mut diags)
    }

    #[test]
    fn an_ossia_gets_a_staff_above() {
        let s = build("#part(cello)[ c4 d e f | #ossia(clef: treble)[ e'4 g c e ] g,,4 a b c | d1 ]");
        assert_eq!(s.staves.len(), 2);
        let o = s.staves[0].ossia.as_ref().unwrap();
        assert!(o.above);
        assert_eq!(o.segments.len(), 1);
        assert_eq!(o.segments[0].2, "ossia");
        assert_eq!(s.parts[0].staves, 0..2);
        // The part's own music is unchanged, and the ossia is in treble clef.
        assert_eq!(s.staves[1].voices.len(), 1);
        assert_eq!(s.staves[0].clef_at(crate::pitch::Frac::new(1, 1)), crate::instruments::ClefKind::Treble);
        assert_eq!(s.staves[1].clef_at(crate::pitch::Frac::new(1, 1)), crate::instruments::ClefKind::Bass);
        let notes: Vec<_> = s.staves[0].voices[0].events.iter().filter(|e| e.is_note()).collect();
        assert_eq!(notes.len(), 4);
    }

    #[test]
    fn below_and_label() {
        let s = build("#part(flute)[ c'4 d e f | #ossia(place: below, label: \"easier\")[ c2 d ] e4 f g a ]");
        assert_eq!(s.staves.len(), 2);
        assert!(s.staves[1].ossia.as_ref().is_some_and(|o| !o.above && o.segments[0].2 == "easier"));
    }

    #[test]
    fn the_ossia_staff_shows_only_in_its_systems() {
        let src = "#set layout(bars-per-system: 2)\n#part(violin)[ c'1 | d | e | #ossia[ g2 a ] f1 ]\n#part(cello)[ c1 | d | e | f ]";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(out.systems.len(), 2);
        assert_eq!(out.systems[0].staves.iter().filter(|y| y.is_finite()).count(), 2);
        assert_eq!(out.systems[1].staves.iter().filter(|y| y.is_finite()).count(), 3);
        assert!(out.systems[1].texts.iter().any(|t| t.text == "ossia"));
    }
}
