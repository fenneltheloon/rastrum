//! Building the model: a parsed project becomes a [`Score`].
//!
//! Most of the work belongs to one part and depends on the others only
//! through the timeline they share, so each part is built on its own, in
//! three steps, with what all parts have in common settled in between:
//!
//! 1. [`read_part`]: the part's music becomes voices of events. The
//!    `#global[ … ]` timeline and the first part's meters come before.
//! 2. [`settle_part`]: its bars, now that the end of the music is known, its
//!    instruments and staves, and its barlines.
//! 3. [`finish_part`]: clefs, cues, written pitches, divisi, ossias and
//!    accidentals, now that the score's measures are known.
//!
//! Each step is memoized (see [`incremental`](crate::incremental)) on what it
//! reads, *with* its source positions, and so is the whole score. An edit to
//! one part therefore builds only that part again, unless it moves a barline
//! that the other parts share or changes the end of the music.
//!
//! A step counts the part's staves from 0 and its part as part 0; [`build`]
//! puts the parts together. The score shares its staves with the cache.

use std::sync::Arc;

use super::*;
use crate::doubling::Changing;
use crate::incremental::{hash128, hash128_with_spans, Keyed};

/// A built score, shared with the cache it came from.
#[derive(Clone, Debug)]
pub struct Built(Arc<Whole>);

#[derive(Debug)]
struct Whole {
    score: Score,
    diags: Vec<Diagnostic>,
    content: u128,
}

impl std::ops::Deref for Built {
    type Target = Score;
    fn deref(&self) -> &Score {
        &self.0.score
    }
}

impl Built {
    /// The hash of the score's content (not of where it is written) and of
    /// the style, which the layout is cached by.
    pub fn content_hash(&self) -> u128 {
        self.0.content
    }
}

/// Evaluate a document (phase 2): memoized on the music, the options and the
/// style.
pub fn build(sources: &Sources, doc: &ast::Document, opts: &Options, style: &Style, diags: &mut Vec<Diagnostic>) -> Built {
    let built = build_whole(sources, doc, opts, style, &mut Keys::new(doc), true);
    // The cached diagnostics may be from before an edit that moved them.
    diags.extend(built.0.diags.iter().map(|d| d.relocated(sources)));
    built
}

/// Hashes of a document, with its source positions.
struct Keys {
    parts: Vec<u128>,
    /// All of it that the model reads.
    doc: u128,
}

impl Keys {
    fn new(doc: &ast::Document) -> Keys {
        // Named so that a field added later must be placed here too. Rules
        // for text and output blocks have been applied, or are Typst's.
        let ast::Document { header, globals, global_music, system_chords, system_numerals, system_figures, style: _, rules, scopes: _, parts, hidden_parts: _, outputs: _, movements: _, file_owners: _, typst: _ } = doc;
        let parts: Vec<u128> = parts.iter().map(hash128_with_spans).collect();
        let doc = hash128_with_spans(&(header, globals, global_music, system_chords, system_numerals, system_figures, crate::rules::hidden(rules), &parts));
        Keys { parts, doc }
    }
}

/// The options that the model depends on, hashed: all but the text sizes.
fn options_key(opts: &Options) -> u128 {
    if opts.text_extents.is_empty() {
        return crate::incremental::content_hash(opts);
    }
    crate::incremental::content_hash(&Options { text_extents: Default::default(), ..opts.clone() })
}

struct WholeInput<'a> {
    sources: &'a Sources,
    doc: &'a ast::Document,
    opts: &'a Options,
    style: &'a Style,
    style_key: u128,
    keys: &'a Keys,
    with_cues: bool,
    key: u128,
}

fn build_whole(sources: &Sources, doc: &ast::Document, opts: &Options, style: &Style, keys: &Keys, with_cues: bool) -> Built {
    let style_key = crate::incremental::content_hash(style);
    let key = hash128(&(keys.doc, options_key(opts), style_key, with_cues));
    let input = WholeInput { sources, doc, opts, style, style_key, keys, with_cues, key };
    // `rastrum migrate` reads the source text, which is not in the key.
    if opts.legacy_pitch || opts.legacy_octaves || crate::incremental::bypassed() {
        return Built(Arc::new(whole(&input)));
    }
    Built(whole_memoized(Keyed { key, value: input }))
}

#[comemo::memoize]
fn whole_memoized(input: Keyed<WholeInput<'_>>) -> Arc<Whole> {
    Arc::new(whole(&input.value))
}

/// Where each step's diagnostics end, so that those of all parts can be
/// listed step by step.
#[derive(Clone, Debug, Default)]
struct Steps(Vec<usize>);

impl Steps {
    fn end(&mut self, diags: &[Diagnostic]) {
        self.0.push(diags.len());
    }
}

/// Add the parts' diagnostics to `out`: the first step's of every part, then
/// the second's, and so on.
fn merge_diags<'a>(out: &mut Vec<Diagnostic>, sources: &Sources, parts: impl Iterator<Item = (&'a [Diagnostic], &'a Steps)> + Clone) {
    let steps = parts.clone().map(|p| p.1 .0.len()).max().unwrap_or(0);
    for i in 0..steps {
        for (diags, Steps(ends)) in parts.clone() {
            let from = if i == 0 { 0 } else { ends[i - 1] };
            out.extend(diags[from..ends[i]].iter().map(|d| d.relocated(sources)));
        }
    }
}

type StaffBars = Vec<(usize, Vec<(Frac, BarType, Span)>)>;

/// What every part's reading starts from.
struct ReadInput<'a> {
    sources: &'a Sources,
    style: &'a Style,
    pdef: &'a ast::PartDef,
    /// Every part's label.
    handles: &'a [String],
    part_score: bool,
    legacy_pitch: bool,
    legacy_octaves: bool,
    tacet: bool,
    /// The meters and keys so far, with the first part's and this part's
    /// barlines.
    tk: TimeKeys,
    /// The timeline: only what a part reads of it.
    tl: Timeline,
}

/// A part's music as written (step 1).
struct PartRead {
    key: u128,
    /// `None` for a part without music.
    part: Option<Part>,
    staves: Vec<Staff>,
    staff_bars: StaffBars,
    cues: Vec<(usize, CueReq)>,
    changing: Option<Changing>,
    tk: TimeKeys,
    /// The score-wide events it writes.
    tl: Timeline,
    spellings: Vec<Spelling>,
    diags: Vec<Diagnostic>,
}

fn read_part(style_key: u128, pdef_key: u128, input: ReadInput) -> Arc<PartRead> {
    let ReadInput { sources: _, style: _, pdef: _, handles, part_score, legacy_pitch, legacy_octaves, tacet, tk, tl } = &input;
    let key = hash128_with_spans(&(style_key, pdef_key, handles, part_score, legacy_pitch, legacy_octaves, tacet, tk, tl));
    if *legacy_pitch || *legacy_octaves || crate::incremental::bypassed() {
        return Arc::new(read(key, &input));
    }
    read_memoized(Keyed { key, value: input })
}

#[comemo::memoize]
fn read_memoized(input: Keyed<ReadInput<'_>>) -> Arc<PartRead> {
    #[cfg(test)]
    crate::incremental::count_part();
    Arc::new(read(input.key, &input.value))
}

fn read(key: u128, input: &ReadInput) -> PartRead {
    let &ReadInput { sources, style, pdef, handles, part_score, legacy_pitch, legacy_octaves, tacet, .. } = input;
    let (mut tk, mut tl) = (input.tk.clone(), input.tl.clone());
    let mut diags = vec![];
    let mut cx = Ctx { sources, diags: &mut diags, part_score, handles: handles.to_vec(), legacy_pitch, legacy_octaves, spellings: vec![] };
    let mut staves: Vec<Staff> = vec![];
    let mut staff_bars: StaffBars = vec![];
    let mut cue_reqs: Vec<(usize, CueReq)> = vec![];
    let fallback = instruments::lookup("voice").unwrap();

    let inst = instruments::lookup(&pdef.instrument).unwrap_or(fallback);
    let known = instruments::lookup(&pdef.instrument).is_some();
    if !known {
        let h = &pdef.handle;
        let inst_id = pdef.instrument.clone();
        let mut w = cx.warn(pdef.handle_span, format!("unknown instrument `{inst_id}`")).code(W0001).label("using a treble-clef staff");
        if let Some(c) = instruments::suggest(&inst_id) {
            let fixed = format!("{c}{}", &h[inst_id.len().min(h.len())..]);
            w = w.suggest(pdef.handle_span, fixed, format!("did you mean the {c}?"));
        }
        w.help(format!("if `{h}` names the player, give the instrument: `#part({h}, instrument: clarinet)`")).note("a part without `instrument:` takes its instrument from its label: `violin1` is a violin; run `rastrum instruments` for the list");
    }
    let name = pdef.name.clone().unwrap_or_else(|| if known { inst.name.to_string() } else { title_case(&pdef.instrument) });
    let short = pdef.short_name.clone().unwrap_or_else(|| if known { inst.short.to_string() } else { name.clone() });

    let mut raw_changes = vec![];
    let mut frets: FretsById = vec![];
    add_frets(&mut frets, inst);
    let mut insts = vec![(Frac::ZERO, inst)];
    let mut tab_show: Option<String> = None;
    let mut tab_rhythms: Option<String> = None;

    for (si, sdef) in pdef.staves.iter().enumerate() {
        let clef = *inst.clefs.get(si).unwrap_or(inst.clefs.last().unwrap());
        let reference = insts[0].1.reference_pitch(si);
        let mut voices = Vec::new();
        let mut clefs = vec![(Frac::ZERO, clef)];
        let mut clef_spans = vec![];
        let mut staff_tweaks = vec![];
        let mut clefs_by_hand = vec![(Frac::ZERO, !style.clefs.auto)];
        let mut bars = Vec::new();
        // The staff's voices; the further voices of `#voices` and the
        // dynamics lines start where they were written. Dynamics lines
        // go last, so the voices keep their places (odd ones lower).
        let mut queue: std::collections::VecDeque<(Lane, Vec<Item>)> = sdef.voices.iter().map(|items| (Lane::Main, items.clone())).collect();
        let mut dyn_lines = Vec::new();
        let mut on_notes = vec![];
        let mut divisi_src: Vec<DivisiSrc> = vec![];
        let mut ossia_src: Vec<OssiaSrc> = vec![];
        let mut voice_blocks: Vec<(Frac, Frac)> = vec![];
        while let Some((lane, items)) = queue.pop_front() {
            let items = &items;
            let mut vb = new_builder(&mut cx, &mut tl, &mut tk, reference, name.clone());
            if si >= inst.clefs.len() {
                // (An added staff was read at the pitch written.)
                vb.near.old = Pitch::from_diatonic(clef.info().middle, 0);
            }
            let start = match lane.clone() {
                Lane::Main => {
                    vb.voice.slot = Some(voices.len());
                    None
                }
                Lane::Voice { at, near, look, scope, span, divisi, slot } => {
                    vb.near = near;
                    vb.scopes = vec![scope];
                    vb.look = look;
                    vb.voice.divisi = divisi;
                    vb.voice.slot = Some(slot);
                    Some((at, span))
                }
                Lane::Ossia { at, near, look, scope, span, id } => {
                    vb.near = near;
                    vb.scopes = vec![scope];
                    vb.look = look;
                    vb.voice.ossia = Some(id);
                    Some((at, span))
                }
                Lane::Dynamics { at, place, span } => {
                    vb.voice.dyn_line = Some(place);
                    Some((at, span))
                }
                Lane::Symbols { kind, at, place, span } => {
                    vb.voice.chords = Some(place.unwrap_or(style.symbols_above(kind)));
                    vb.voice.symbols = kind;
                    Some((at, span))
                }
            };
            if let Some((at, span)) = start.filter(|(at, _)| *at > Frac::ZERO) {
                vb.push_event(Event::new(Frac::ZERO, at, 0, 0, EvKind::Skip, span));
            }
            vb.handle = pdef.handle.clone();
            vb.clefs = clefs.clone();
            vb.clef_spans = clef_spans.clone();
            vb.staff_tweaks = std::mem::take(&mut staff_tweaks);
            vb.clefs_by_hand = clefs_by_hand.clone();
            vb.frets = std::mem::take(&mut frets);
            vb.insts = std::mem::take(&mut insts);
            vb.staff_index = si;
            vb.leads = si == 0 && voices.is_empty() && dyn_lines.is_empty();
            vb.read_afresh = vb.afresh_until(start.map_or(Frac::ZERO, |s| s.0));
            vb.main_lane = matches!(lane, Lane::Main);
            vb.divisi_base = divisi_src.len();
            vb.ossia_base = ossia_src.len();
            // A line or voice written in a cadenza goes on without a meter.
            vb.in_cadenza = start.is_some_and(|(at, _)| vb.tl.in_cadenza(at));
            vb.run(items);
            if vb.main_lane {
                vb.wait();
            }
            on_notes.append(&mut vb.on_notes);
            divisi_src.append(&mut vb.divisi);
            ossia_src.append(&mut vb.ossias);
            voice_blocks.append(&mut vb.voice_blocks);
            // A block lasts as long as its longest voice.
            if let Lane::Voice { at, .. } = lane {
                voice_blocks.push((at, vb.time));
            }
            if let Lane::Ossia { id, at, .. } = lane {
                // Its end, and its own clef changes, which the staff does not take.
                if let Some(o) = ossia_src.get_mut(id) {
                    o.end = vb.time;
                    o.clefs = vb.clefs.iter().filter(|c| c.0 >= at && !clefs.contains(c)).copied().collect();
                }
                vb.clefs = clefs.clone();
                vb.clef_spans = clef_spans.clone();
                vb.clefs_by_hand = clefs_by_hand.clone();
            }
            if !matches!(lane, Lane::Main) {
                vb.finish_line();
            }
            raw_changes.extend(vb.inst_changes.drain(..));
            frets = std::mem::take(&mut vb.frets);
            insts = std::mem::take(&mut vb.insts);
            tab_show = vb.tab_show.take().or(tab_show);
            tab_rhythms = vb.tab_rhythms.take().or(tab_rhythms);
            queue.extend(std::mem::take(&mut vb.lines));
            if let (Lane::Dynamics { span, .. }, false) = (&lane, vb.open_hairpins.is_empty()) {
                vb.cx.warn(*span, "a hairpin in a dynamics line is never ended").code(W0005).help("end it in the same line with a dynamic or `-!`, as in `s2 s2-< | s1-f`");
                vb.open_hairpins.drain();
            }
            for (_, start, (cresc, span, look, tweak)) in vb.open_hairpins.drain() {
                let end = vb.voice.events.len().saturating_sub(1);
                if end > start {
                    vb.voice.hairpins.push(Hairpin { start, end, cresc, span, look, tweak });
                }
            }
            // A line never ended runs to the end of its voice, as a hairpin does.
            for (id, start, (spec, span, tweak)) in vb.open_lines_by_name.drain() {
                let n = id.filter(|i| !i.starts_with('\u{0}')).map(|i| format!("@{i}")).unwrap_or_default();
                vb.cx.warn(sdef.span, format!("line `#line{n}` is never ended in {name}")).code(W0005).help(format!("end it with `#endline{n}` after its last note"));
                let end = vb.voice.events.len().saturating_sub(1);
                vb.voice.lines.push(Line { start, end, spec, span, tweak });
            }
            vb.pending_lines.clear();
            for (id, ..) in vb.open_slurs.drain(..) {
                let n = id.map(|i| format!("@{i}")).unwrap_or_default();
                vb.cx.warn(sdef.span, format!("slur `({n}` is never closed in {name}")).code(W0005);
            }
            clefs = vb.clefs.clone();
            clef_spans = vb.clef_spans.clone();
            staff_tweaks = std::mem::take(&mut vb.staff_tweaks);
            clefs_by_hand = vb.clefs_by_hand.clone();
            bars.extend(vb.bars.drain(..));
            let staff_index = staves.len();
            cue_reqs.extend(vb.cues.drain(..).map(|c| (staff_index, c)));
            if matches!(lane, Lane::Dynamics { .. } | Lane::Symbols { .. }) {
                dyn_lines.push(vb.voice);
            } else {
                voices.push(vb.voice);
            }
        }
        voices.extend(dyn_lines);
        voices.extend(lines_on_notes(on_notes, style));
        voice_blocks.sort_by_key(|b| (b.0, std::cmp::Reverse(b.1)));
        voice_blocks.dedup_by_key(|b| b.0);
        staves.push(Staff {
            part: 0,
            index_in_part: si,
            lines: inst.staff_lines,
            percussion: inst.percussion,
            clefs,
            clefs_by_hand,
            octave_lines: vec![],
            bars: vec![],
            keys: vec![],
            inner_keys: vec![],
            inner_bars: vec![],
            chord_transposition: vec![],
            voices,
            verses: sdef.lyrics.len(),
            clefs_after: vec![],
            tab: None,
            sources: StaffSources { clefs: clef_spans, part: pdef.handle_span, ..Default::default() },
            divisi: None,
            divisi_src,
            ossia: None,
            ossia_src,
            voice_blocks,
            place: None,
            tweaks: staff_tweaks,
        });
        let staff = staves.last_mut().unwrap();
        for (verse, vdef) in sdef.lyrics.iter().enumerate() {
            if let Some(v0) = staff.voices.get_mut(0) {
                let syls = &vdef.syllables;
                let used = assign_lyrics(v0, verse, sdef.lyrics.len(), vdef);
                if let (Some(first), Some(last)) = (syls.get(used), syls.last()) {
                    let extra = syls.len() - used;
                    let span = Span { start: first.span.start, end: last.span.end };
                    cx.warn(span, format!("{extra} more syllable{} than notes", if extra == 1 { "" } else { "s" }))
                        .code(W0018)
                        .label("these syllables have no note to go under")
                        .help("each syllable takes the next note that starts a word or syllable: notes under a slur after its first note and tied notes take none")
                        .note("check for a missing or extra hyphen (`syl-`), and use `_` to leave a note without a syllable");
                }
            }
        }
        staff_bars.push((staves.len() - 1, bars));
    }
    // Fretted instruments: choose strings and frets, then add or swap in
    // the tab staff. With instrument changes, once those are settled.
    let tab_shown = TabShown { show: tab_show.unwrap_or_else(|| style.tab.show.clone()), rhythms: tab_rhythms.unwrap_or_else(|| style.tab.rhythms.clone()) };
    let changing = !raw_changes.is_empty();
    // Bowed strings are tuned too, but have no frets to choose.
    let (frets, bowed): (FretsById, FretsById) = frets.into_iter().partition(|f| crate::fretted::is_fretted(f.0));
    let retuned = crate::scordatura::retuned(&bowed, style);
    let own_frets = if changing { None } else { frets.first().map(|f| f.1.clone()) };
    if let (Some(fr), true) = (&own_frets, !staves.is_empty()) {
        fret_staff(&mut cx, &mut staves[0], fr, style);
        let strings = fr.tuning_at(Frac::ZERO).map(|t| t.len() as u8).unwrap_or(6);
        match tab_shown.show.as_str() {
            "notation" => {}
            "tab" => {
                let st = &mut staves[0];
                st.tab = Some(tab_shown.staff(strings, true, style));
                st.clefs = vec![(Frac::ZERO, ClefKind::Tab)];
                st.lines = strings;
            }
            _ => {
                let mut st = staves[0].clone();
                st.index_in_part = staves.len();
                st.tab = Some(tab_shown.staff(strings, false, style));
                st.clefs = vec![(Frac::ZERO, ClefKind::Tab)];
                st.lines = strings;
                without_lyrics(&mut st);
                let bars = staff_bars.iter().find(|(i, _)| *i == 0).map(|(_, b)| b.clone()).unwrap_or_default();
                staves.push(st);
                staff_bars.push((staves.len() - 1, bars));
            }
        }
    }
    if staves.is_empty() {
        cx.warn(pdef.handle_span, format!("part `{name}` has no music")).code(W0007);
        let spellings = std::mem::take(&mut cx.spellings);
        return PartRead { key, part: None, staves, staff_bars, cues: cue_reqs, changing: None, tk, tl, spellings, diags };
    }
    // Sketch staves are unlabelled unless the part names itself; `name`
    // stays as is above so diagnostics can still say which part.
    let (name, short) = if known && inst.is_sketch() && pdef.name.is_none() {
        (String::new(), pdef.short_name.clone().unwrap_or_default())
    } else {
        (name, short)
    };
    let changes = instrument_changes(inst, staves.len(), &name, &short, raw_changes, style);
    let part = Part { handle: pdef.handle.clone(), players: vec![pdef.handle.clone()], name, short, instrument: inst, family: inst.family, grouping: inst.grouping, staves: 0..staves.len(), tacet, frets: own_frets, bowed, retuned, changes, scope: pdef.scope, divisi: vec![], divisi_merged: vec![] };
    let spellings = std::mem::take(&mut cx.spellings);
    PartRead { key, part: Some(part), staves, staff_bars, cues: cue_reqs, changing: changing.then_some(Changing { frets, tab: tab_shown }), tk, tl, spellings, diags }
}

struct SettleInput<'a> {
    sources: &'a Sources,
    style: &'a Style,
    read: &'a PartRead,
    /// Elements hidden by `#show element: none`.
    hidden: &'a [String],
    legacy_pitch: bool,
    /// The score is at concert pitch.
    concert: bool,
    /// The timeline, with the end of the music.
    tl: &'a Timeline,
}

/// A part with its bars and its final staves (step 2).
struct PartSettled {
    key: u128,
    part: Part,
    staves: Vec<Staff>,
    cues: Vec<(usize, CueReq)>,
    /// Barlines inside its bars that go through every staff, as written.
    splits: Vec<(Frac, BarType)>,
    diags: Vec<Diagnostic>,
    steps: Steps,
}

fn settle_part(input: SettleInput) -> Arc<PartSettled> {
    let SettleInput { sources: _, style: _, read, hidden, legacy_pitch, concert, tl } = &input;
    // The style is in the key of the reading.
    let key = hash128_with_spans(&(read.key, hidden, concert, tl));
    if *legacy_pitch || crate::incremental::bypassed() {
        return Arc::new(settle(key, &input));
    }
    settle_memoized(Keyed { key, value: input })
}

#[comemo::memoize]
fn settle_memoized(input: Keyed<SettleInput<'_>>) -> Arc<PartSettled> {
    Arc::new(settle(input.key, &input.value))
}

fn settle(key: u128, input: &SettleInput) -> PartSettled {
    let &SettleInput { sources, style, read, hidden, legacy_pitch, concert, tl } = input;
    let end = tl.end;
    let mut diags = vec![];
    let mut steps = Steps::default();
    let mut cx = Ctx { sources, diags: &mut diags, part_score: false, handles: vec![], legacy_pitch, legacy_octaves: false, spellings: read.spellings.clone() };
    let mut parts: Vec<Part> = read.part.iter().cloned().collect();
    let mut staves = read.staves.clone();
    let mut staff_bars = read.staff_bars.clone();
    let mut cue_reqs = read.cues.clone();
    if tl.short_end {
        cut_at(&mut staves, &mut staff_bars, end);
    }
    let part_bars = compute_bars(&read.tk, tl, style, end);
    for st in &mut staves {
        st.tweaks.extend(read.tk.tweaks.iter().cloned());
        st.bars = part_bars.clone();
        for &(t, key, span) in &read.tk.spans {
            if key { &mut st.sources.keys } else { &mut st.sources.times }.push((t, span));
        }
    }
    // Tuplets of nothing but rests.
    if style.tuplets.rests == "collapse" {
        let mut told = vec![];
        for st in &mut staves {
            for v in &mut st.voices {
                for (span, rests, mixed) in collapse_rest_tuplets(v, &st.bars) {
                    // A tab staff has the same music as its notation.
                    if told.contains(&span) {
                        continue;
                    }
                    told.push(span);
                    let (what, label) = if mixed { ("one of these tuplets holds only rests", "its rests are shown as") } else { ("this tuplet holds only rests", "shown as") };
                    cx.warn(span, what)
                        .code(W0025)
                        .label(format!("{label} `{rests}`, without the tuplet"))
                        .help(format!("write `{rests}` for the rests, outside the tuplet"))
                        .note("`#set tuplets(rests: written)` shows such tuplets as written");
                }
            }
        }
        steps.end(cx.diags);
    }
    // Instrument changes: from the bar line when only rests come before them
    // in their bar; the new instrument's clefs; the warnings in the music.
    if !parts[0].changes.is_empty() {
        place_instrument_changes(&mut parts[0], &mut staves, style, hidden);
    }
    // Instruments that need other kinds of staff: the staff changes, or the
    // player gets another.
    crate::doubling::apply(&mut cx, &mut parts, &mut staves, &mut staff_bars, &mut cue_reqs, vec![read.changing.clone()], style);
    steps.end(cx.diags);
    // Harmonics: how each is played (fretted parts have theirs already).
    for st in staves.iter_mut().filter(|st| st.tab.is_none()) {
        let part = &parts[st.part];
        let place = st.place.clone();
        let settings = crate::extension::settings(st);
        crate::harmonics::resolve(&mut cx, st, &|t| {
            let i = part.instrument_on(place.as_ref(), t);
            let set = settings.iter().rev().find(|s| s.0 <= t).and_then(|s| s.1);
            Some((crate::harmonics::strings_of(i, part.bowed_at(i, t).as_ref(), set), i.name.to_lowercase()))
        }, style);
    }
    // Scordatura written as fingered: the string of each note.
    if !concert {
        crate::scordatura::finger(&parts[0], &mut staves, style);
    }
    // Harp pedals: settings worked out, notes checked.
    harp_pedals(&mut cx, &parts[0], &mut staves, style);
    // The same for the levers of a lever harp.
    crate::levers::harp_levers(&mut cx, &parts[0], &mut staves, style);
    // The settings of a double bass's extension.
    crate::extension::resolve(&mut cx, &parts[0], &mut staves, style);
    steps.end(cx.diags);
    if !cx.legacy_pitch {
        old_style_spellings(&mut cx, &parts, std::slice::from_ref(&part_bars));
    }
    steps.end(cx.diags);
    read_fingerings(&mut cx, &parts, &mut staves, style, hidden);
    steps.end(cx.diags);
    for st in staves.iter_mut() {
        let part = &parts[st.part];
        for v in st.voices.iter_mut().filter(|v| !v.cue) {
            if st.index_in_part == 0 || st.tab.is_none() {
                check_techniques(&mut cx, v, part.frets_on(st.place.as_ref()).is_some());
            }
            if st.tab.is_none() {
                add_technique_notes(v);
            }
        }
    }

    steps.end(cx.diags);

    // Barlines and bar checks, per staff (shared with the staff's part).
    // Barlines inside bars that go through every staff:
    let mut splits: Vec<(Frac, BarType)> = vec![];
    for (si, bars) in &staff_bars {
                for (bt, kind, span) in bars {
            let pb = &staves[*si].bars;
            let mi = pb.iter().position(|m| m.start == *bt);
            let me = pb.iter().position(|m| m.end() == *bt);
            // Any barline but `|`, which checks the bar, may stand inside one.
            if mi.is_none() && me.is_none() && *bt > Frac::ZERO && (*kind != BarType::Single || tl.in_cadenza(*bt)) {
                if matches!(kind, BarType::Single | BarType::Dashed) {
                    for st in staves.iter_mut() {
                        st.sources.bars.push((*bt, *span));
                        if !st.inner_bars.iter().any(|b| b.0 == *bt) {
                            st.inner_bars.push((*bt, *kind));
                        }
                    }
                } else {
                    for st in staves.iter_mut() {
                        st.sources.bars.push((*bt, *span));
                    }
                    splits.push((*bt, *kind));
                }
                continue;
            }
            if mi.is_none() && me.is_none() && *bt > Frac::ZERO {
                let n = pb[bar_index(pb, *bt)].number;
                {
                    let pn = if parts[0].name.is_empty() { parts[0].instrument.name.to_string() } else { parts[0].name.clone() };
                    cx.warn(*span, "bar check failed").code(W0003).label(format!("this `|` falls inside bar {n} of {pn}")).help("check the durations of the bar before it");
                }
                continue;
            }
            for st in staves.iter_mut() {
                st.sources.bars.push((*bt, *span));
                match kind {
                    BarType::RepeatStart => {
                        if let Some(i) = mi {
                            st.bars[i].repeat_start = true;
                        }
                    }
                    BarType::RepeatBoth => {
                        if let Some(i) = mi {
                            st.bars[i].repeat_start = true;
                        }
                        if let Some(i) = me {
                            st.bars[i].bar_end = BarType::RepeatEnd;
                        }
                    }
                    BarType::Single => {}
                    k => {
                        if let Some(i) = me {
                            st.bars[i].bar_end = *k;
                        }
                    }
                }
            }
        }
    }
    for st in &mut staves {
        let last = st.bars.len() - 1;
        if st.bars[last].bar_end == BarType::Single {
            st.bars[last].bar_end = BarType::Final;
        }
    }
    steps.end(cx.diags);
    PartSettled { key, part: parts.remove(0), staves, cues: cue_reqs, splits, diags, steps }
}

/// Where a barline other than `|` is written at the end of the music, but
/// another part's bar rests (or the spacers of its lines) go on to the end of
/// the bar: they are to be cut off there ([`cut_at`]). Returns that time and
/// the barline's place.
fn early_end(parts: &[Arc<PartRead>]) -> Option<(Frac, Span)> {
    let filler = |v: &Voice, e: &Event| e.kind == EvKind::MeasureRest || e.kind == EvKind::Skip && (v.dyn_line.is_some() || v.chords.is_some());
    let voices = || parts.iter().flat_map(|p| &p.staves).flat_map(|s| &s.voices);
    let end = voices().flat_map(|v| v.events.iter().filter(|e| !filler(v, e)).map(|e| e.end())).max()?;
    let bars = || parts.iter().flat_map(|p| p.staff_bars.iter().map(move |(si, bars)| (&p.staves[*si], bars)));
    let (_, _, span) = *bars().flat_map(|b| b.1).find(|b| b.0 == end && !matches!(b.1, BarType::Single | BarType::Dashed | BarType::RepeatStart))?;
    if voices().flat_map(|v| &v.events).any(|e| e.time >= end && !e.dur.is_zero()) {
        return None;
    }
    // A barline after it must be at the end of those rests.
    let last = |st: &Staff| st.voices.iter().filter_map(|v| v.events.last()).map(|e| e.end()).max();
    if bars().any(|(st, bars)| bars.iter().any(|b| b.0 > end && Some(b.0) != last(st))) {
        return None;
    }
    Some((end, span))
}

/// Cut off what goes on after an [`early_end`].
fn cut_at(staves: &mut [Staff], staff_bars: &mut StaffBars, end: Frac) {
    for e in staves.iter_mut().flat_map(|s| &mut s.voices).filter_map(|v| v.events.last_mut()) {
        if e.end() > end {
            e.dur = end - e.time;
        }
    }
    for b in staff_bars.iter_mut().flat_map(|b| &mut b.1) {
        b.0 = b.0.min(end);
    }
}

struct FinishInput<'a> {
    sources: &'a Sources,
    style: &'a Style,
    settled: &'a PartSettled,
    /// The part's number in the score.
    index: usize,
    concert: bool,
    part_score: bool,
    /// `#show chords: none`, `#show numerals: none`: which symbols are hidden,
    /// with no room kept for them.
    hide_symbols: [bool; 3],
    /// Where the music ends.
    end: Frac,
    /// Barlines inside bars that go through every staff.
    splits: &'a [(Frac, BarType)],
    measures: &'a [Measure],
    /// The whole score that the part's cues are taken from, with its key,
    /// when it has cues and they are shown.
    cued: Option<&'a (u128, Built)>,
}

/// A part as it goes into the score (step 3).
struct PartFinished {
    /// The part; more than one staff when it has divisi or ossias.
    part: Part,
    staves: Vec<Arc<Staff>>,
    /// Bars that a capo or an instrument change gives a new key signature.
    key_changes: Vec<Frac>,
    diags: Vec<Diagnostic>,
    steps: Steps,
    /// Notes out of the instrument's range: where they are written, their
    /// pitch, and the warning.
    ranges: Vec<((usize, usize, i32), Diagnostic)>,
    /// The hash of the part's music, whatever its place in the source.
    content: u128,
}

fn finish_part(input: FinishInput) -> Arc<PartFinished> {
    let FinishInput { sources: _, style: _, settled, index, concert, part_score, hide_symbols, end, splits, measures, cued } = &input;
    if crate::incremental::bypassed() {
        return Arc::new(finish(&input));
    }
    // The part has no use for where the measures' endings are written.
    let key = hash128(&(settled.key, index, concert, part_score, hide_symbols, end, splits, measures, cued.map(|c| c.0)));
    finish_memoized(Keyed { key, value: input })
}

#[comemo::memoize]
fn finish_memoized(input: Keyed<FinishInput<'_>>) -> Arc<PartFinished> {
    Arc::new(finish(&input.value))
}

fn finish(input: &FinishInput) -> PartFinished {
    let &FinishInput { sources, style, settled, index, concert, part_score, hide_symbols, end, splits, measures, cued } = input;
    let mut diags = vec![];
    let mut steps = Steps::default();
    let mut cx = Ctx { sources, diags: &mut diags, part_score: false, handles: vec![], legacy_pitch: false, legacy_octaves: false, spellings: vec![] };
    let mut parts = vec![settled.part.clone()];
    let mut staves = settled.staves.clone();
    let cue_reqs = &settled.cues;

    for st in &mut staves {
        st.inner_bars.retain(|b| !splits.iter().any(|s| s.0 == b.0));
        st.inner_bars.extend(splits.iter().filter(|s| s.0 < st.bars.last().map_or(end, |b| b.end())));
        st.inner_bars.sort_by(|a, b| a.0.cmp(&b.0));
    }

    // ── clefs and octave lines that fit the music ──
    for st in &mut staves {
        let part = &parts[st.part];
        let capo = |t: Frac| part.frets.as_ref().filter(|_| style.capo.notation == "transposed").map_or(Interval::UNISON, |fr| capo_interval(fr.capo_at(t)));
        crate::clefs::choose(st, part, concert, style, &|e, h| h.pitch.transpose(part.transposition(part.instrument_at(e.time), e.time, concert).add(capo(e.time)).neg().add(h.fingered.unwrap_or(Interval::UNISON))).diatonic());
    }

    // ── cues: the cued parts' notes, as extra voices ──
    // A cue's brackets hold the part's rests; its own notes there are drawn
    // under the cue, in the cue's clef.
    for (si, req) in cue_reqs {
        let own = staves[*si].voices.iter().filter(|v| !v.cue).flat_map(|v| &v.events).filter(|e| e.kind == EvKind::Note && e.time >= req.start && e.time < req.end).min_by_key(|e| e.time);
        if let Some(e) = own {
            cx.warn(e.span, "this note is inside a cue, which is meant to hold only rests")
                .code(W0020)
                .secondary(req.span, "in this cue")
                .help(format!("close the cue's brackets where the part comes back in: `#cue(@{})[ R ] …`", req.spec.part))
                .note("the part's own notes inside a cue are drawn under it, in the cued part's clef");
        }
    }
    steps.end(cx.diags);
    if hide_symbols.contains(&true) {
        staves.iter_mut().flat_map(|s| &mut s.voices).filter(|v| hide_symbols[v.symbols as usize]).flat_map(|v| &mut v.events).for_each(|e| e.chord_symbol = None);
    }
    if let Some((_, full)) = cued {
        crate::cues::insert(&mut staves, &parts, cue_reqs.clone(), full, concert, style, &style.chords.system_staves(part_score), &mut |sp, m| {
            cx.warn(sp, m).code(W0010);
        });
    }
    steps.end(cx.diags);

    // ── per staff post-processing ──
    // Bars split between systems (`#break` inside a bar): notes across the
    // break are tied over it, as over a barline.
    let pickup_values = style.rests.pickup == "duration";
    let shared_cuts: Vec<Frac> = measures.iter().filter(|m| m.split_start).map(|m| m.start).collect();
    for staff in staves.iter_mut() {
        // And over this part's own barlines inside a cadenza.
        let mut cuts = shared_cuts.clone();
        cuts.extend(staff.inner_bars.iter().filter(|b| b.1 == BarType::Single).map(|b| b.0));
        cuts.sort();
        cuts.dedup();
        let part = &parts[staff.part];
        for v in &mut staff.voices {
            split_at_barlines(v, &staff.bars, &cuts, pickup_values);
            measure_rests_from_bar_rests(v, &staff.bars, pickup_values);
        }
        let place = staff.place.clone();
        // Written keys per bar, and the interval that takes concert pitch to
        // written pitch there (the instrument's transposition plus any
        // enharmonic respelling of the key, which the notes follow).
        // A capo writes the notation as if the capo were the nut.
        let capo_iv = |t: Frac| -> Interval {
            match part.frets_on(place.as_ref()) {
                Some(fr) if style.capo.notation == "transposed" => capo_interval(fr.capo_at(t)),
                _ => Interval::UNISON,
            }
        };
        // The written key for a concert key at `t`, and the interval to it.
        let written_key = |key: Key, t: Frac| -> (Key, Interval) {
            let inst = part.instrument_on(place.as_ref(), t);
            let trans = part.transposition(inst, t, concert).add(capo_iv(t));
            let transposing = !trans.is_unison();
            if staff.tab.is_some() || staff.percussion || !inst.key_signature {
                (Key::open(), trans.neg())
            } else if key.mode == Mode::None || !transposing {
                (key, trans.neg())
            } else {
                let (k, respell) = key.transpose_spelled(trans.neg(), style.transposition.fewer_key_accidentals);
                (k, trans.neg().add(respell))
            }
        };
        let mut written_iv: Vec<Interval> = vec![];
        // Per bar: the written intervals from each key or capo change inside it.
        let mut inner_iv: Vec<Vec<(Frac, Interval)>> = vec![];
        let mut keys = vec![];
        let mut inner_keys = vec![];
        for b in &staff.bars {
            let (k, iv) = written_key(b.key, b.start);
            keys.push(k);
            written_iv.push(iv);
            let mut prev = k;
            let mut ivs = vec![];
            // Where the concert key, the capo or the strings change inside the bar.
            let mut changes: Vec<Frac> = b.inner_keys.iter().map(|k| k.0).collect();
            if let (Some(fr), "transposed") = (part.frets_on(place.as_ref()), style.capo.notation.as_str()) {
                changes.extend(fr.capos.iter().map(|c| c.0).filter(|t| *t > b.start && *t < b.end()));
            }
            changes.extend(part.retunings().filter(|t| *t > b.start && *t < b.end()));
            changes.sort();
            changes.dedup();
            for t in changes {
                let concert_key = b.inner_keys.iter().rev().find(|k| k.0 <= t).map_or(b.key, |k| k.1);
                let (nk, niv) = written_key(concert_key, t);
                ivs.push((t, niv));
                // An octave (a capo on 12) moves the notes but not the key.
                if (nk.fifths(), nk.mode) != (prev.fifths(), prev.mode) {
                    inner_keys.push((t, nk, prev));
                    prev = nk;
                }
            }
            inner_iv.push(ivs);
        }
        staff.keys = keys;
        staff.inner_keys = inner_keys;
        // Chord symbols follow the instrument's transposition and the key's
        // respelling, but not a capo: they name the sounding chords, and
        // the capo's shapes are drawn above them.
        staff.chord_transposition = staff
            .bars
            .iter()
            .enumerate()
            .flat_map(|(i, b)| std::iter::once((b.start, written_iv[i])).chain(inner_iv[i].iter().copied()))
            .map(|(t, iv)| (t, iv.add(capo_iv(t))))
            .collect();
        let simplify = style.transposition.simpler_accidentals && (style.scordatura.notation == "fingered" && !part.bowed.is_empty() || written_iv.iter().chain(inner_iv.iter().flatten().map(|x| &x.1)).any(|iv| !iv.is_unison()));
        let to_written = |p: Pitch, iv: Interval| -> Pitch {
            let w = p.transpose(iv);
            if simplify && w.alter.abs() >= 2 && p.alter.abs() < 2 { w.simplified() } else { w }
        };
        let clefs = staff.clefs.clone();
        let bars = staff.bars.clone();
        let mut voices = std::mem::take(&mut staff.voices);
        for v in &mut voices {
            for e in &mut v.events {
                e.measure = measure_index(measures, e.time);
                e.bar = bar_index(&bars, e.time);
                // The written interval of the key and capo in effect at the event.
                let seg_iv = inner_iv[e.bar].iter().rev().find(|(t, _)| *t <= e.time).map(|x| x.1);
                if staff.percussion {
                    continue;
                }
                if let Some(tab) = &staff.tab {
                    // Tab: one line per string, string 1 at the top.
                    let n = tab.strings as i32;
                    for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())) {
                        let s = h.fret.map(|f| f.string).or(h.string).unwrap_or(1) as i32;
                        h.pos = (n - 1) - 2 * (s - 1);
                        h.accidental = None;
                    }
                    e.heads.sort_by_key(|h| h.pos);
                    continue;
                }
                let mut clef = clefs[0].1;
                for (ct, k) in &clefs {
                    if *ct <= e.time {
                        clef = *k;
                    }
                }
                let ott = e.ottava;
                let cue = e.cue.is_some();
                // An instrument change partway through the bar: the notes after it
                // are in the new transposition (the key signature follows at the bar line).
                let inst = part.instrument_on(place.as_ref(), e.time);
                let iv = if std::ptr::eq(inst, part.instrument_on(place.as_ref(), bars[e.bar].start)) { seg_iv.unwrap_or(written_iv[e.bar]) } else { part.transposition(inst, e.time, concert).add(capo_iv(e.time)).neg() };
                if let Some(u) = e.trill_upper {
                    e.trill_upper = Some(to_written(u, iv.add(e.heads.last().and_then(|h| h.fingered).unwrap_or(Interval::UNISON))));
                }
                for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())).chain(&mut e.sounding) {
                    if cue {
                        // Cue notes were given their written pitch when the cue was made.
                        h.pos = h.written.diatonic() - clef.info().middle;
                        continue;
                    }
                    let mut w = to_written(h.pitch, iv.add(h.fingered.unwrap_or(Interval::UNISON)));
                    if ott != 0 {
                        w = w.transpose(Interval::new(-7 * ott as i32, -12 * ott as i32));
                    }
                    h.written = w;
                    h.pos = w.diatonic() - clef.info().middle;
                }
                // Altered unisons: the lower alteration first.
                e.heads.sort_by_key(|h| (h.pos, h.written.alter));
            }
        }
        staff.voices = voices;
    }
    // Divisi: chords, voices or divided staves.
    crate::divisi::apply(&mut parts, &mut staves, measures, style, &mut |sp, m| {
        cx.warn(sp, m).code(W0021);
    });
    steps.end(cx.diags);
    // A divided staff has only its own players' music to fit.
    for part in parts.iter().filter(|p| p.divisi.iter().any(|d| d.mode == ast::DivisiMode::Staves)) {
        for st in &mut staves[part.staves.clone()] {
            crate::clefs::choose_again(st, part, concert, style);
        }
    }
    // Ossias: each on a small staff of its own.
    crate::ossia::apply(&mut parts, &mut staves, style);

    // Printed accidentals: per staff, or across an instrument's staves.
    let pitched = |st: &Staff| !st.percussion && st.tab.is_none();
    if style.accidentals.scope == "instrument" {
        // A divided section's staves are read separately: each is its own players'.
        for part in parts.iter().filter(|p| !p.divisi.iter().any(|d| d.mode == ast::DivisiMode::Staves)) {
            // Each of a player's instruments on staves of their own is one too.
            let mut group: Vec<&mut Staff> = staves[part.staves.clone()].iter_mut().filter(|st| pitched(st)).collect();
            for group in group.chunk_by_mut(|a, b| a.place.as_ref().map(|p| p.slot) == b.place.as_ref().map(|p| p.slot)) {
                let aligned = group.windows(2).all(|w| w[0].bars.iter().map(|b| b.start).eq(w[1].bars.iter().map(|b| b.start)));
                if aligned {
                    crate::accidentals::compute(group, style);
                } else {
                    for st in group {
                        crate::accidentals::compute(&mut [st], style);
                    }
                }
            }
        }
        for part in parts.iter().filter(|p| p.divisi.iter().any(|d| d.mode == ast::DivisiMode::Staves)) {
            for st in staves[part.staves.clone()].iter_mut().filter(|st| pitched(st)) {
                crate::accidentals::compute(&mut [st], style);
            }
        }
    } else {
        for st in staves.iter_mut().filter(|st| pitched(st)) {
            crate::accidentals::compute(&mut [st], style);
        }
    }

    // The sounding pitches of harmonics are read alone, in their brackets.
    for st in staves.iter_mut().filter(|st| pitched(st)) {
        let keys = &st.keys;
        for e in st.voices.iter_mut().flat_map(|v| &mut v.events) {
            for h in &mut e.sounding {
                let key = keys.get(e.bar).map_or(0, |k| k.alter_for(h.written.step));
                (h.accidental, h.cautionary, h.natural_prefix) = ((h.written.alter != 0 || key != 0).then_some(h.written.alter), false, false);
            }
        }
    }

    // Range warnings (sounding pitch). The caller keeps one for each note:
    // music may be on several staves (a divided section's) or in several parts.
    let mut ranges = vec![];
    for part in &parts {
        for st in &staves[part.staves.clone()] {
            if st.percussion || st.tab.is_some() {
                continue;
            }
            // An extension, where the part marks one, goes down to B.
            let extended = st.voices.iter().flat_map(|v| &v.events).any(|e| e.texts.iter().any(|m| m.role == crate::extension::ROLE));
            for v in st.voices.iter().filter(|v| !v.cue) {
                for e in &v.events {
                    let inst = part.instrument_at(e.time);
                    let Some((lo, hi)) = inst.range else { continue };
                    // Strings that `#tuning` gives are as low as they are.
                    let tuned = part.bowed_at(inst, e.time).filter(|_| part.tuned_by(inst, e.time));
                    let (lo, hi) = tuned.as_ref().map_or((lo, hi), |t| t.reach(crate::fretted::standard_tuning(inst.id).as_ref(), hi));
                    let name = part.names_at(e.time).0;
                    let name = if name.is_empty() { part.instrument_at(e.time).name } else { name };
                    // Harmonics go beyond it, and are checked on their own.
                    for h in e.heads.iter().filter(|h| h.harm.is_none()) {
                        let s = h.pitch.semitones();
                        let lo = if extended && tuned.is_none() { lo.min(crate::extension::LOWEST + 2) } else { lo };
                        if s < lo - if tuned.is_some() { 0 } else { 2 } || s > hi + 2 {
                            let mut d = Diagnostic::warning(cx.sources, e.span, format!("{} is outside the usual range of {}", h.pitch.name(), name));
                            d.code(W0004);
                            ranges.push(((e.span.start, e.span.end, s), d));
                        }
                    }
                }
            }
        }
    }

    // A capo change can change the written key without the concert key
    // changing: show the new key signature there.
    let mut key_changes = vec![];
    for st in staves.iter_mut().filter(|st| (parts[st.part].frets.is_some() || !parts[st.part].retuned.is_empty() || !parts[st.part].changes.is_empty()) && st.tab.is_none()) {
        for i in 1..st.bars.len() {
            let before = st.end_key(i - 1);
            if (st.keys[i].fifths(), st.keys[i].mode) != (before.fifths(), before.mode) && !st.bars[i].key_change {
                st.bars[i].key_change = true;
                key_changes.push(st.bars[i].start);
            }
        }
    }
    for st in &mut staves {
        st.part = index;
    }
    let content = hash128(&(&parts, &staves));
    let staves = staves.into_iter().map(Arc::new).collect();
    PartFinished { part: parts.remove(0), staves, key_changes, diags, steps, ranges, content }
}

fn whole(input: &WholeInput) -> Whole {
    let &WholeInput { sources, doc, opts, style, style_key, keys, with_cues, key } = input;
    let mut diags = vec![];
    let part_score = opts.is_part_score();
    let handles: Vec<String> = doc.parts.iter().map(|p| p.handle.clone()).collect();
    let mut cx = Ctx { sources, diags: &mut diags, part_score, handles: handles.clone(), legacy_pitch: opts.legacy_pitch, legacy_octaves: false, spellings: vec![] };
    let mut tl = Timeline::default();
    let mut global_tk = TimeKeys { times: vec![(Frac::ZERO, TimeSig::new(4, 4))], keys: vec![(Frac::ZERO, Key::default())], spans: vec![], ..TimeKeys::default() };
    let align = match style.polymeter.align.as_str() {
        "beats" => Some(Align::Beats),
        "bars" => Some(Align::Bars),
        "none" => None,
        other => {
            cx.warn(Span::default(), format!("unknown `polymeter.align` value `{other}`")).code(W0002).help("expected `beats`, `bars` or `none`");
            Some(Align::Beats)
        }
    };
    let mut concert = false;

    // Top-level directives.
    let mut next: Tw = None;
    for item in &doc.globals {
        if let Item::Cmd { cmd, span } = item {
            let tweak = next.take();
            match cmd {
                Command::TweakNext(t) => next = Some(t.clone()),
                Command::Key { tonic, mode } => {
                    global_tk.set_key(Frac::ZERO, Key { tonic: Pitch::new(tonic.step, tonic.absolute_alter(), 4), mode: *mode });
                    global_tk.written(Frac::ZERO, true, *span, tweak);
                }
                Command::KeyNone => {
                    global_tk.set_key(Frac::ZERO, Key::open());
                    global_tk.written(Frac::ZERO, true, *span, tweak);
                }
                Command::Time(spec) => {
                    global_tk.set_time(Frac::ZERO, TimeSig::from_spec(spec));
                    global_tk.written(Frac::ZERO, false, *span, tweak);
                }
                Command::Tempo(t) => {
                    tl.marks.push((Frac::ZERO, Mark::Tempo(t.clone()), *span));
                    set_tweak(&mut tl.tweaks, Frac::ZERO, Obj::Tempo, tweak);
                }
                Command::Partial(d) => tl.partial = Some(dur_value(d.log, d.dots)),
                Command::BarLength(n, d) => global_tk.lens.push((Frac::ZERO, Frac::new(*n as i64, *d as i64), true)),
                Command::Transpose(w) => concert = w == "concert",
                Command::Clef(_) => {
                    cx.warn(*span, "a top-level clef has no effect").code(W0006).help("put `#clef(…)` inside a part");
                }
                _ => {}
            }
        }
    }
    // Is a part in this engraving?
    let included = |pi: usize, pdef: &ast::PartDef| -> bool {
        // `#show @label: none`: read for cues, but no staff.
        if opts.hidden.contains(&pdef.handle) {
            return false;
        }
        let Some(sel) = &opts.parts else { return true };
        let inst_id = instruments::lookup(&pdef.instrument).map(|i| i.id).unwrap_or("");
        // A part score names its players by label only.
        sel.iter().any(|s| s == &pdef.handle)
            || !opts.parts_by_label && opts.part.is_none() && sel.iter().any(|s| s == &pi.to_string() || s.eq_ignore_ascii_case(&pdef.instrument) || s == inst_id || pdef.name.as_deref() == Some(s.as_str()))
    };
    // Cadenzas and free meter: where every part's fall, before any is built.
    global_tk.shared = global_tk.times.clone();
    let mut part_barlines: Vec<Vec<Frac>> = vec![];
    if uses_free_time(doc) {
        let order: Vec<usize> = (0..doc.parts.len()).filter(|&i| included(i, &doc.parts[i])).chain((0..doc.parts.len()).filter(|&i| !included(i, &doc.parts[i]))).collect();
        part_barlines = survey(sources, doc, &order, &global_tk, align, &mut tl);
    }
    // The `#global[ … ]` timeline: structural commands for every part.
    if !doc.global_music.is_empty() {
        let mut vb = new_builder(&mut cx, &mut tl, &mut global_tk, Pitch::new(6, 0, 4), "global".into());
        vb.global = true;
        vb.run(&doc.global_music);
        vb.finish_line();
        if vb.voice.events.iter().any(|e| e.kind == EvKind::Note) {
            let span = vb.voice.events.iter().find(|e| e.kind == EvKind::Note).unwrap().span;
            vb.cx.warn(span, "notes in `#global[ … ]` are ignored").code(W0006).help("move through time with spacers like `s1*8`");
        }
    }
    global_tk.shared = global_tk.times.clone();
    // The system-wide chord line: symbols on spacers, by time.
    let mut chords = vec![];
    let mut chord_spans = vec![];
    let mut chord_scopes = vec![];
    let mut chord_kinds = vec![];
    let hidden = crate::rules::hidden(&doc.rules);
    let hide_symbols = SymbolKind::ALL.map(|k| hidden.iter().any(|e| e == k.line()));
    for (kind, items) in SymbolKind::ALL.into_iter().zip([&doc.system_chords, &doc.system_numerals, &doc.system_figures]) {
        if items.is_empty() {
            continue;
        }
        let mut tk = global_tk.clone();
        let mut vb = new_builder(&mut cx, &mut tl, &mut tk, Pitch::new(6, 0, 4), kind.line().into());
        vb.voice.symbols = kind;
        vb.system_symbols = true;
        vb.run(items);
        vb.finish_line();
        let tweaks: Vec<_> = vb.voice.events.iter().filter_map(|e| Some((e.time, Obj::Symbol(kind), e.tweak(Obj::Symbol(kind))?.clone()))).collect();
        vb.tl.tweaks.extend(tweaks);
        if hide_symbols[kind as usize] {
            continue;
        }
        for e in vb.voice.events {
            let Some(text) = e.chord_symbol else { continue };
            chords.push((e.time, text));
            chord_kinds.push(kind);
            chord_spans.push(e.chord_span);
            chord_scopes.push(e.chord_scope);
        }
    }
    if let Some(t) = &opts.transpose {
        concert = t == "concert";
    }

    // Part labels are unique across the project.
    for (pi, pdef) in doc.parts.iter().enumerate() {
        if let Some(first) = doc.parts[..pi].iter().find(|p| p.handle == pdef.handle) {
            let n = doc.parts.iter().filter(|p| p.instrument == pdef.instrument).count();
            cx.error(pdef.handle_span, format!("two parts are labelled `{}`", pdef.handle))
                .code(E0107)
                .label("second use")
                .secondary(first.handle_span, "first used here")
                .help(format!("number them, e.g. `{i}1` … `{i}{n}`", i = pdef.instrument));
        }
    }

    // ── each part's music ──
    let mut reads: Vec<Arc<PartRead>> = vec![];
    for (pi, pdef) in doc.parts.iter().enumerate() {
        if !included(pi, pdef) {
            continue;
        }
        let mut tk = global_tk.clone();
        // The first part sets the pulse; the others line up with it.
        if let (Some(mode), Some(first)) = (align, reads.first()) {
            tk.align = Some((mode, first.tk.times.clone()));
        }
        if let Some(b) = part_barlines.get(pi) {
            tk.barlines = b.clone();
        }
        let shared = Timeline { partial: tl.partial, cadenzas: tl.cadenzas.clone(), free_bars: tl.free_bars.clone(), end: tl.end, ..Timeline::default() };
        let tacet = opts.tacet_staves.contains(&pdef.handle);
        let read = read_part(style_key, keys.parts[pi], ReadInput { sources, style, pdef, handles: &handles, part_score, legacy_pitch: opts.legacy_pitch, legacy_octaves: opts.legacy_octaves, tacet, tk, tl: shared });
        cx.diags.extend(read.diags.iter().map(|d| d.relocated(sources)));
        tl.partial = read.tl.partial;
        tl.marks.extend(read.tl.marks.iter().cloned());
        tl.breaks.extend(&read.tl.breaks);
        tl.voltas.extend(read.tl.voltas.iter().cloned());
        tl.scopes.extend(&read.tl.scopes);
        tl.tweaks.extend(read.tl.tweaks.iter().cloned());
        if read.part.is_some() {
            reads.push(read);
        }
    }

    // ── the end of the music, then each part's bars and staves ──
    let mut end = Frac::ZERO;
    for v in reads.iter().flat_map(|r| &r.staves).flat_map(|st| &st.voices) {
        if let Some(e) = v.events.last() {
            end = end.max(e.end());
        }
    }
    // A barline written where the music ends, inside a bar, ends the bar
    // there: the short last bar of a piece with a pickup.
    let mut short_end = None;
    if let Some((at, span)) = early_end(&reads) {
        short_end = Some(span);
        tl.short_end = true;
        end = at;
    }
    tl.end = end;
    let hidden = crate::rules::hidden(&doc.rules);
    let shared = Timeline { partial: tl.partial, cadenzas: tl.cadenzas.clone(), free_bars: tl.free_bars.clone(), end, short_end: tl.short_end, ..Timeline::default() };
    let settled: Vec<Arc<PartSettled>> = reads.iter().map(|read| settle_part(SettleInput { sources, style, read, hidden: &hidden, legacy_pitch: opts.legacy_pitch, concert, tl: &shared })).collect();
    merge_diags(cx.diags, sources, settled.iter().map(|p| (&p.diags[..], &p.steps)));

    // ── score measures: stretches between barlines common to all parts ──
    let mut splits: Vec<(Frac, BarType)> = vec![];
    for (at, kind) in settled.iter().flat_map(|p| &p.splits) {
        match splits.iter_mut().find(|s| s.0 == *at) {
            Some(s) if matches!((s.1, *kind), (BarType::RepeatEnd, BarType::RepeatStart) | (BarType::RepeatStart, BarType::RepeatEnd)) => s.1 = BarType::RepeatBoth,
            Some(_) => {}
            None => splits.push((*at, *kind)),
        }
    }
    splits.sort_by(|a, b| a.0.cmp(&b.0));
    if let (Some(span), Some(st)) = (short_end, settled.first().map(|p| &p.staves[0])) {
        let last = st.bars.last().unwrap();
        let (len, full) = (last.offset(last.end()), last.time.len());
        // It makes up a whole bar with a pickup, or with the beats after a
        // repeat inside a bar.
        let pickups = st.bars.iter().filter(|b| b.pickup).map(|b| b.len / b.scale);
        let after = splits.iter().map(|s| full - st.bars[st.bar_at(s.0)].offset(s.0));
        let own = reads[0].tk.lens.iter().any(|l| l.0 == last.start);
        if !last.free && !own && len < full && !pickups.chain(after).any(|p| p + len == full) {
            let n = last.number;
            cx.warn(span, "bar check failed").code(W0003).label(format!("the music ends inside bar {n}")).help("check the durations of the last bar, or give it its length with `#bar-length`");
        }
    }
    let part_bars: Vec<&[Bar]> = settled.iter().map(|p| &p.staves[0].bars[..]).collect();
    let mut measures = common_measures(&part_bars, end, &tl, &splits);
    let staves: Vec<&Staff> = settled.iter().flat_map(|p| &p.staves).collect();
    apply_breaks(&mut measures, &tl.breaks, &opts.split_bars, &staves, &mut cx);
    // In a work with movements, bar numbers may run on from the movement before.
    for m in measures.iter_mut() {
        m.number += opts.first_bar;
    }

    // Rehearsal marks without a label are numbered in order.
    let mut marks = std::mem::take(&mut tl.marks);
    marks.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut marks, mark_spans): (Vec<(Frac, Mark)>, Vec<Span>) = marks.into_iter().map(|(t, m, sp)| ((t, m), sp)).unzip();
    let mut n_auto = opts.first_mark;
    for (t, m) in &mut marks {
        if let Mark::Rehearsal(label, _, _) = m {
            if label.is_empty() {
                *label = match style.marks.rehearsal_sequence.as_str() {
                    "numbers" => (n_auto + 1).to_string(),
                    "bar-numbers" | "measures" => measures[measure_index(&measures, *t)].number.to_string(),
                    _ => {
                        let letters: Vec<char> = ('A'..='Z').filter(|c| *c != 'I' || !style.marks.rehearsal_skip_i).collect();
                        let k = n_auto % letters.len();
                        let rep = n_auto / letters.len() + 1;
                        letters[k].to_string().repeat(rep)
                    }
                };
                n_auto += 1;
            }
        }
    }

    // ── the rest of each part ──
    // The cued parts may not be in this engraving (a part score): build the
    // whole score, without cues or condensing, and read them from it.
    let show_cues = with_cues && (part_score || style.cues.in_score);
    let full = (show_cues && settled.iter().any(|p| !p.cues.is_empty())).then(|| {
        let mut full_opts = opts.clone();
        full_opts.parts = None;
        full_opts.hidden.clear();
        full_opts.part = None;
        full_opts.parts_by_label = false;
        full_opts.template = None;
        let mut full_style = style.clone();
        full_style.condense.enabled = false;
        // What it holds follows from what this score is built from.
        (hash128(&(key, "cued")), build_whole(sources, doc, &full_opts, &full_style, keys, false))
    });
    // A lead sheet whose melody has no chord symbols takes the accompaniment's.
    let chords_of = |staves: &mut dyn Iterator<Item = &Staff>| -> Vec<(Frac, String, Span, u32)> {
        let lines = staves.flat_map(|st| &st.voices).filter(|v| v.chords.is_some() && v.symbols == SymbolKind::Chords);
        let mut v: Vec<_> = lines.flat_map(|v| &v.events).filter_map(|e| Some((e.time, e.chord_symbol.clone()?, e.chord_span, e.chord_scope))).collect();
        v.sort_by_key(|c| c.0);
        v.dedup_by_key(|c| c.0);
        v
    };
    if opts.is_lead_sheet() && opts.parts.is_some() && !hide_symbols[SymbolKind::Chords as usize] && !chord_kinds.contains(&SymbolKind::Chords) && chords_of(&mut settled.iter().flat_map(|p| &p.staves)).is_empty() {
        let others = Options { parts: None, parts_by_label: false, hidden: vec![], ..opts.clone() };
        let band = build_whole(sources, doc, &others, style, keys, false);
        let first = (0..band.parts.len()).map(|pi| chords_of(&mut band.staves.iter().map(|s| &**s).filter(|s| s.part == pi))).find(|v| !v.is_empty());
        for (i, (t, text, span, scope)) in first.into_iter().flatten().filter(|c| c.0 < end).enumerate() {
            chords.insert(i, (t, text));
            chord_kinds.insert(i, SymbolKind::Chords);
            chord_spans.insert(i, span);
            chord_scopes.insert(i, scope);
        }
    }
    let finished: Vec<Arc<PartFinished>> = settled
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let cued = full.as_ref().filter(|_| !p.cues.is_empty());
            finish_part(FinishInput { sources, style, settled: p, index, concert, part_score, hide_symbols, end, splits: &splits, measures: &measures, cued })
        })
        .collect();
    merge_diags(cx.diags, sources, finished.iter().map(|p| (&p.diags[..], &p.steps)));
    let mut warned = std::collections::HashSet::new();
    for (note, d) in finished.iter().flat_map(|p| &p.ranges) {
        if warned.insert(*note) {
            cx.diags.push(d.relocated(sources));
        }
    }

    // ── put together ──
    let mut parts = vec![];
    let mut staves: Vec<Arc<Staff>> = vec![];
    for p in &finished {
        let first = staves.len();
        staves.extend(p.staves.iter().cloned());
        parts.push(Part { staves: first..staves.len(), ..p.part.clone() });
        for t in &p.key_changes {
            let mi = measure_index(&measures, *t);
            if measures[mi].start == *t {
                measures[mi].key_change = true;
            }
        }
    }
    let auto_marks = n_auto - opts.first_mark;
    let contents: Vec<u128> = finished.iter().map(|p| p.content).collect();
    let mut score = Score { header: doc.header.clone(), parts, staves, measures, marks, concert, auto_marks, chords, chord_kinds, mark_spans, chord_spans, chord_scopes, tweaks: std::mem::take(&mut tl.tweaks), condensed: vec![] };
    // Condensing only depends on the parts and the style, so it need not be
    // hashed. Named so that a field added later is placed here too.
    let Score { header, parts: _, staves: _, measures, marks, concert, auto_marks, chords, chord_kinds, mark_spans: _, chord_spans: _, chord_scopes, tweaks, condensed: _ } = &score;
    let content = hash128(&(style_key, contents, header, measures, marks, concert, auto_marks, chords, chord_kinds, chord_scopes, tweaks));
    if style.condense.enabled {
        crate::condense::condense(&mut score, style);
    }
    Whole { score, diags, content }
}
