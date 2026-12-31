//! Laying out the staves of a player whose instruments need different kinds
//! of staff (see [`crate::doubling`]): which of them a system shows, where
//! their lines start and stop, and how they are named and joined.

use super::{glyph, key_width, Canvas, Engraver, SystemPlan, MID_KEY_BAR_GAP};
use crate::instruments::StaffGrouping;
use crate::model::{EvKind, Part, Staff};
use crate::pitch::Frac;
use crate::render::Drawn;
use crate::tweak::{self, Obj};

/// The gap between a clef and the key signature after it, where a staff starts.
const START_KEY_GAP: f64 = 0.3;

/// Whether the staff's lines are there at `t`.
pub(super) fn there(st: &Staff, t: Frac) -> bool {
    st.place.as_ref().is_none_or(|p| p.there(t))
}

/// Whether the staff starts at `t`, partway through the music.
pub(super) fn starts(st: &Staff, t: Frac) -> bool {
    !t.is_zero() && st.place.as_ref().is_some_and(|p| p.spans.iter().any(|s| s.0 == t))
}

/// Room for the key signature of a staff that starts at `t`, after its clef.
pub(super) fn start_key_room(st: &Staff, t: Frac) -> f64 {
    let key = st.key_at(t);
    if starts(st, t) && st.tab.is_none() && key.fifths() != 0 { key_width(key, None) + START_KEY_GAP + 0.1 } else { 0.0 }
}

/// Whether an instrument of the part is on staves joined by a brace.
pub(super) fn braced(p: &Part) -> bool {
    p.staves.len() > 1 && (p.grouping == StaffGrouping::Brace || p.changes.iter().any(|c| c.instrument.grouping == StaffGrouping::Brace))
}

/// Which staves of its instrument a staff is joined to, by a brace and by
/// barlines. Only an organ's staves are not all joined: the pedal staff stands
/// apart from the manuals (Gould, p. 342; Ross, p. 151).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StaffSet {
    /// All staves of the instrument.
    Whole,
    /// An organ's manual staves: those of one manual, if each has a pair.
    Manual(usize),
    /// An organ's pedal staff.
    Pedal,
}

impl Engraver<'_> {
    /// The staves of its instrument that staff `si` is joined to. An organ on
    /// three staves or more has its pedals on the lowest; two staves are its
    /// manuals.
    pub(super) fn staff_set(&self, si: usize) -> StaffSet {
        let s = self.s;
        let st = &s.staves[si];
        let p = &s.parts[st.part];
        let slot = |st: &Staff| st.place.as_ref().map(|x| x.slot);
        // The instruments that share a slot's staves have as many staves each.
        let inst = st.place.as_ref().and_then(|x| x.instruments.first()).map_or(p.instrument, |i| i.1);
        if inst.id != "organ" || !p.divisi.is_empty() || st.ossia.is_some() {
            return StaffSet::Whole;
        }
        let own = || p.staves.clone().filter(|&i| s.staves[i].ossia.is_none() && slot(&s.staves[i]) == slot(st));
        // Staves of one row are drawn in the same place.
        let row = |i: usize| s.staves[i].place.as_ref().map_or_else(|| own().take_while(|&j| j < i).count(), |x| x.row);
        let rows = own().map(row).max().map_or(0, |r| r + 1);
        let (k, manuals) = (row(si), rows.saturating_sub(1));
        match rows {
            0..=2 => StaffSet::Whole,
            _ if k == manuals => StaffSet::Pedal,
            _ if manuals % 2 == 0 => StaffSet::Manual(k / 2),
            _ => StaffSet::Manual(0),
        }
    }

    /// The braces among an instrument's `shown` staves: one round
    /// all of them, or round the manuals of an organ. Its pedal staff never has
    /// a brace (Gould, p. 343).
    pub(super) fn braces_in(&self, shown: &[usize]) -> Vec<Vec<usize>> {
        shown
            .chunk_by(|&a, &b| self.staff_set(a) == self.staff_set(b))
            .filter(|g| g.len() > 1)
            .map(|g| g.to_vec())
            .collect()
    }

    /// The braces of a part that has an organ's pedal staff, for an export:
    /// the first and last staff of each, counted from the part's first.
    pub(super) fn organ_braces(&self, p: &Part) -> Vec<(usize, usize)> {
        let s = self.s;
        let staves: Vec<usize> = p.staves.clone().filter(|&i| s.staves[i].ossia.is_none()).collect();
        if !staves.iter().any(|&i| self.staff_set(i) == StaffSet::Pedal) {
            return vec![];
        }
        let slot = |i: usize| s.staves[i].place.as_ref().map(|x| x.slot);
        let ends = |g: Vec<usize>| (g[0] - p.staves.start, g[g.len() - 1] - p.staves.start);
        staves.chunk_by(|&a, &b| slot(a) == slot(b)).flat_map(|g| self.braces_in(g)).map(ends).collect()
    }

    /// The first and last staff that an instrument's name is centred on: an
    /// organ's manuals, as in Dorico, and all `shown` staves of any other.
    pub(super) fn name_reach(&self, shown: &[usize]) -> Option<(usize, usize)> {
        let manuals = || shown.iter().copied().filter(|&i| self.staff_set(i) != StaffSet::Pedal);
        manuals().next().zip(manuals().last()).or(shown.first().copied().zip(shown.last().copied()))
    }

    /// The music time a system shows.
    fn span_of(&self, m_first: usize, m_last: usize) -> (Frac, Frac) {
        let (a, b) = (&self.s.measures[m_first], &self.s.measures[m_last]);
        (a.start, b.start + b.len)
    }

    /// Show the staves of a player who changes between kinds of staff: those
    /// there in the system, of the instruments that play in it.
    pub(super) fn show_places(&self, vis: &mut [bool], m_first: usize, m_last: usize) {
        let s = self.s;
        let (from, to) = self.span_of(m_first, m_last);
        for p in &s.parts {
            if s.staves[p.staves.clone()].iter().all(|st| st.place.is_none()) {
                continue;
            }
            let plays = |st: &Staff| st.voices.iter().flat_map(|v| &v.events).any(|e| e.measure >= m_first && e.measure <= m_last && matches!(e.kind, EvKind::Note | EvKind::Slash | EvKind::BarRepeat { .. }));
            let mut slots: Vec<usize> = p.staves.clone().filter(|&i| plays(&s.staves[i])).filter_map(|i| s.staves[i].place.as_ref().map(|x| x.slot)).collect();
            if slots.is_empty() {
                slots.push(p.slot_at(from));
            }
            for i in p.staves.clone() {
                if let Some(x) = &s.staves[i].place {
                    vis[i] = x.overlaps(from, to) && (!self.st.instruments.hide_unused || slots.contains(&x.slot));
                }
            }
        }
    }

    /// The staff that stands for the ones drawn in the same place as `si` in
    /// a system: the first of them there.
    pub(super) fn row_lead(&self, si: usize, m_first: usize, m_last: usize) -> usize {
        let s = self.s;
        let st = &s.staves[si];
        let Some(x) = &st.place else { return si };
        let (from, to) = self.span_of(m_first, m_last);
        let same = |&i: &usize| s.staves[i].place.as_ref().is_some_and(|y| (y.slot, y.row) == (x.slot, x.row) && y.overlaps(from, to));
        s.parts[st.part].staves.clone().find(same).unwrap_or(si)
    }

    /// The two staves of its instrument that a mark in staff `si` at `t` goes
    /// between: its own and the next, or for a staff that is not the first,
    /// the one before. Each is the one that stands for its row (see
    /// [`Self::row_lead`]). `None` if the system does not show both, or shows
    /// another staff between them.
    pub(super) fn gap_beside(&self, plan: &SystemPlan, si: usize, t: Frac) -> Option<(usize, usize)> {
        let s = self.s;
        let st = &s.staves[si];
        let vis = &plan.around.vis;
        let (first, last) = (self.units[plan.units.start].first, self.units[plan.units.end - 1].last);
        let lead = |i: usize| if s.staves[i].ossia.is_some() { i } else { self.row_lead(i, first, last) };
        let slot = |st: &Staff| st.place.as_ref().map(|x| x.slot);
        let other = |&i: &usize| {
            let o = &s.staves[i];
            vis[i] && o.ossia.is_none() && slot(o) == slot(st) && there(o, t) && lead(i) != lead(si)
        };
        if st.ossia.is_some() {
            return None;
        }
        let staves = s.parts[st.part].staves.clone();
        let (a, b) = if st.place.as_ref().map_or(st.index_in_part, |p| p.row) == 0 {
            (lead(si), lead((si + 1..staves.end).find(other)?))
        } else {
            (lead((staves.start..si).rev().find(other)?), lead(si))
        };
        (a < b && !(a + 1..b).any(|i| vis[i] && lead(i) == i)).then_some((a, b))
    }

    /// Whether a staff shows a key signature at the start of measure `mi`: a
    /// change, or that of a staff that starts there.
    pub(super) fn shows_keys(&self, mi: usize) -> bool {
        let m = &self.s.measures[mi];
        m.key_change || self.s.staves.iter().any(|st| start_key_room(st, m.start) > 0.0)
    }

    /// Where the lines of staff `si` are drawn in a system.
    pub(super) fn line_runs(&self, plan: &SystemPlan, si: usize, x0: f64, x_end: f64) -> Vec<(f64, f64)> {
        let st = &self.s.staves[si];
        let Some(p) = &st.place else { return vec![(x0, x_end)] };
        let (from, to) = self.span_of(self.units[plan.units.start].first, self.units[plan.units.end - 1].last);
        let x_at = |t: Frac| {
            let mi = self.s.measure_at(t);
            if self.s.measures[mi].start == t {
                return self.barline_x_before(plan, mi);
            }
            // Partway through a bar the staff changes at the new clef.
            let next = self.s.parts[st.part].staves.clone().find(|&i| starts(&self.s.staves[i], t) && self.s.staves[i].place.as_ref().is_some_and(|q| (q.slot, q.row) == (p.slot, p.row)));
            match next {
                Some(i) => self.clef_change_x(plan, i, t, mi, self.s.staves[i].clef_at(t)) - 0.4,
                None => self.x_of(plan, t, mi) - 0.8,
            }
        };
        p.spans.iter().filter(|s| s.0 < to && s.1 > from).map(|s| (if s.0 <= from { x0 } else { x_at(s.0) }, if s.1 >= to { x_end } else { x_at(s.1) })).collect()
    }

    /// The key signatures of staff `si` where it starts partway through the
    /// system (Gould, "Clefs and key signatures": a key signature must be
    /// added with the clef after unpitched percussion).
    pub(super) fn draw_start_keys(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize) {
        let s = self.s;
        let st = &s.staves[si];
        let Some(p) = &st.place else { return };
        let (from, to) = self.span_of(m_first, m_last);
        for t in p.spans.iter().map(|x| x.0).filter(|t| *t > from && *t < to) {
            if start_key_room(st, t) == 0.0 {
                continue;
            }
            let (mi, clef) = (s.measure_at(t), st.clef_at(t));
            let ui = self.unit_of_measure[mi];
            let x = if s.measures[mi].start == t && self.units[ui].first == mi && ui > plan.units.start {
                // In line with the other staves' key signatures.
                plan.unit_x[ui - plan.units.start] - self.units[ui].change_width + MID_KEY_BAR_GAP + self.clef_after_width(t)
            } else {
                self.clef_change_x(plan, si, t, mi, clef) + clef.change_width() + START_KEY_GAP
            };
            c.linked((si, 0, 0), Drawn::Key(t), |c| c.tweaked(tweak::at(&st.tweaks, t, Obj::Key), None, |c| self.draw_key(c, x, st.key_at(t), None, clef)));
        }
    }

    /// The staves among `a..=b` that a barline at `t` goes through: those
    /// that end there or go on, and those that start there.
    pub(super) fn at_barline(&self, a: usize, b: usize, vis: &[bool], t: Frac, before: bool, after: bool) -> Vec<usize> {
        let on = |i: usize| self.s.staves[i].place.as_ref().is_none_or(|p| before && p.there_before(t) || after && p.there(t));
        (a..=b).filter(|&i| vis[i] && on(i)).collect()
    }

    /// The top and bottom of the staves in `idx`.
    pub(super) fn reach(&self, mids: &[f64], idx: &[usize]) -> (f64, f64) {
        let top = idx.iter().map(|&i| self.staff_top(mids, i)).fold(f64::INFINITY, f64::min);
        let bottom = idx.iter().map(|&i| self.staff_bot(mids, i)).fold(f64::NEG_INFINITY, f64::max);
        (top, bottom)
    }

    /// The names of a player's staves in a system from `t` that shows the
    /// staves of `slots`: each slot's instrument, under the player's own name
    /// for the first if that says something else.
    pub(super) fn place_names(&self, p: &Part, first: bool, t: Frac, slots: &[usize]) -> Vec<(usize, String)> {
        let show = self.st.names.show.as_str();
        // A lone player needs no name, but several staves do.
        let alone = show == "staves" || self.s.parts.len() == 1 && (!self.st.names.single_part || !first);
        if show == "none" || slots.is_empty() || alone && self.slots(p, None).len() < 2 {
            return vec![];
        }
        let full_size = show == "full" || show != "short" && first;
        let of = |slot: usize| {
            let x = self.s.staves[p.staves.clone()].iter().filter_map(|st| st.place.as_ref()).find(|x| x.slot == slot)?;
            let (full, short) = x.names_at(t);
            Some(if full_size { full } else { short }.to_string())
        };
        let player = if full_size { &p.name } else { &p.short };
        let mut out: Vec<(usize, String)> = vec![];
        for (k, &slot) in slots.iter().enumerate() {
            let Some(mut name) = of(slot) else { continue };
            if slots.len() > 1 {
                let i = p.instrument;
                let instrument = if full_size { i.name } else { i.short };
                let own = name == *player;
                if own {
                    // The player's own name stands for the first instrument.
                    name = instrument.to_string();
                }
                if k == 0 && !alone && *player != name && !p.name.contains(i.name) && !player.is_empty() {
                    name = format!("{player}\n{name}");
                } else if own && p.name.contains(i.name) {
                    name = player.clone();
                }
            }
            if !name.is_empty() {
                out.push((slot, name));
            }
        }
        out
    }

    /// The slots of a part's staves, if it changes between kinds of staff.
    pub(super) fn slots(&self, p: &Part, vis: Option<&[bool]>) -> Vec<usize> {
        let mut out: Vec<usize> = p.staves.clone().filter(|&i| vis.is_none_or(|v| v[i])).filter_map(|i| self.s.staves[i].place.as_ref().map(|x| x.slot)).collect();
        out.sort();
        out.dedup();
        out
    }

    /// Braces round each instrument's staves, and a bracket joining a
    /// player's instruments. `vis`: the staves there as the system starts.
    pub(super) fn place_groups(&self, p: &Part, vis: &[bool], t: Frac) -> (Vec<Vec<usize>>, Vec<usize>) {
        let s = self.s;
        let shown: Vec<usize> = p.staves.clone().filter(|&i| vis[i] && s.staves[i].place.is_some()).collect();
        let slot = |i: usize| s.staves[i].place.as_ref().map_or(0, |x| x.slot);
        let braces = shown.chunk_by(|&a, &b| slot(a) == slot(b)).filter(|g| g.len() > 1 && p.instrument_on(s.staves[g[0]].place.as_ref(), t).grouping == StaffGrouping::Brace).map(|g| g.to_vec()).collect();
        let several = shown.first().zip(shown.last()).is_some_and(|(&a, &b)| slot(a) != slot(b));
        (braces, if several { shown } else { vec![] })
    }

    /// Width of the clef a tab staff shows, and its scale.
    pub(super) fn tab_clef(&self, strings: u8, half: f64) -> (&'static str, f64, f64) {
        let name = if strings <= 4 { "4stringTabClef" } else { "6stringTabClef" };
        let g = glyph(name);
        let h = g.bbox[3] - g.bbox[1];
        let k = if h > 0.0 { (2.0 * half * 0.86 / h).min(2.0) } else { 1.0 };
        (name, k, (g.bbox[1] + g.bbox[3]) / 2.0 * k)
    }
}
