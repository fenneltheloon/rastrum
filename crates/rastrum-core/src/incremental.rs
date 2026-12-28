//! Incremental compilation.
//!
//! Rastrum compiles a score in four phases, like Typst:
//!
//! 1. **Parse**: the project's files become a [`Document`](crate::ast::Document).
//! 2. **Evaluate**: the document, the options and the style become a
//!    [`Score`](crate::model::Score): parts, staves, voices and events.
//! 3. **Layout**: the score is spaced, broken into systems and drawn.
//! 4. **Export**: the host (the CLI or Typst) places the systems on pages.
//!
//! Each phase is memoized with [comemo], the framework Typst is built on, so
//! a recompile after an edit only redoes the work the edit affects:
//!
//! - [`parse`] is memoized on the files it actually reads, through the tracked
//!   [`World`]. Asking for part labels, movement titles and the engraving of
//!   one project parses it once.
//! - [`engrave`] is memoized on the world and the options. Engraving the same
//!   project with the same options again (the full score after a part score,
//!   or a Typst document that shows one score twice) costs nothing.
//! - The score is built part by part (see [`model::build`](crate::model::build)),
//!   each part memoized on its own music, the style and what all parts share.
//!   Unlike the layout it holds source positions, so its key counts them; an
//!   edit in one part leaves the positions in the others as they are (see
//!   [`source`](crate::source)). Editing one part builds that part again; a
//!   comment above the parts builds nothing.
//! - Layout is memoized per movement on the *content* of its input (the
//!   score's music, the style, the page and the options), ignoring source
//!   positions. Editing one movement of a work lays out only that movement
//!   again; an edit that does not change the music (a comment, spacing in the
//!   source, a diagnostic-only change) lays out nothing.
//!
//! The caches are global, shared with Typst's own (the two use the same
//! comemo), and live until [`evict`] drops entries that went unused. A long
//! running host (watch mode, a preview server, a Typst plugin instance) calls
//! [`evict`] after each compilation.

use std::fmt::{self, Debug, Write as _};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use comemo::{Track, Tracked};

use crate::ast::Document;
use crate::diagnostic::Diagnostic;
use crate::render::{Output, PageOut};
use crate::source::{Loader, Sources};
use crate::style::Style;
use crate::Options;

/// Where a compilation gets its files: the main file and the files it
/// includes. Every read goes through comemo's tracking, so memoized results
/// are reused only while the files they read are unchanged.
#[comemo::track]
pub trait World {
    /// The main file's text.
    fn main(&self) -> String;
    /// An included file, by its path relative to the main file's folder.
    fn load(&self, path: &str) -> Result<String, String>;
}

/// A [`World`] from the main file's text and a [`Loader`] for includes.
pub struct SourceWorld<'a> {
    pub main: &'a str,
    pub loader: Loader<'a>,
}

impl World for SourceWorld<'_> {
    fn main(&self) -> String {
        self.main.to_string()
    }
    fn load(&self, path: &str) -> Result<String, String> {
        (self.loader)(path)
    }
}

/// The result of the parse phase.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub doc: Document,
    pub diags: Vec<Diagnostic>,
    pub sources: Sources,
    /// Includes the world could not load, in the order they were asked for.
    pub failed_loads: Vec<String>,
}

/// Parse a project (phase 1). Memoized on the files it reads.
pub fn parse(world: &dyn World) -> Arc<Parsed> {
    parse_tracked(world.track())
}

#[comemo::memoize]
fn parse_tracked(world: Tracked<dyn World + '_>) -> Arc<Parsed> {
    let main = world.main();
    let failed = std::cell::RefCell::new(vec![]);
    let loader = |p: &str| {
        let r = world.load(p);
        if r.is_err() {
            failed.borrow_mut().push(p.to_string());
        }
        r
    };
    let (doc, diags, sources) = crate::parser::parse_project(&main, &loader);
    Arc::new(Parsed { doc, diags, sources, failed_loads: failed.into_inner() })
}

/// Engrave a project: parse, evaluate and lay out (phases 1 to 3). Memoized
/// on the files it reads and on the options.
pub fn engrave(world: &dyn World, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    engrave_tracked(world.track(), opts)
}

#[comemo::memoize]
fn engrave_tracked(world: Tracked<dyn World + '_>, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    let parsed = parse_tracked(world);
    crate::engrave_parsed(&parsed, opts)
}

/// Lay out one score (phase 3), memoized on its content: the music, style,
/// page and options, but not where in the source the music was written, so
/// edits elsewhere in the project (another movement, a comment) reuse it.
pub fn layout(score: &crate::model::Built, style: &Style, page: &PageOut, opts: &Options) -> Output {
    if bypassed() {
        return crate::measure::with_extents(&opts.text_extents, || crate::layout::engrave(score, style, page, opts));
    }
    let key = hash128(&(score.content_hash(), content_hash(&(style, page, opts))));
    layout_memoized(Keyed { key, value: LayoutInput { score, style, page, opts } })
}

struct LayoutInput<'a> {
    score: &'a crate::model::Score,
    style: &'a Style,
    page: &'a PageOut,
    opts: &'a Options,
}

#[comemo::memoize]
fn layout_memoized(input: Keyed<LayoutInput<'_>>) -> Output {
    let i = input.value;
    #[cfg(test)]
    LAYOUTS.with(|n| n.set(n.get() + 1));
    crate::measure::with_extents(&i.opts.text_extents, || crate::layout::engrave(i.score, i.style, i.page, i.opts))
}

/// A value whose hash is given rather than computed: comemo hashes it in
/// O(1). The key must change whenever the value's meaning does.
pub(crate) struct Keyed<T> {
    pub key: u128,
    pub value: T,
}

impl<T> Hash for Keyed<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

/// Drop cached results that went unused for `max_age` compilations, from
/// Rastrum's caches and Typst's alike. Hosts that compile repeatedly call this
/// after each compilation; Typst's own CLI uses 10.
pub fn evict(max_age: usize) {
    comemo::evict(max_age);
}

/// Whether to compile without the caches of the model and the layout.
pub(crate) fn bypassed() -> bool {
    BYPASS.with(|b| b.get())
}

/// Count a part read into the model.
#[cfg(test)]
pub(crate) fn count_part() {
    PARTS.with(|n| n.set(n.get() + 1));
}

thread_local! {
    /// Set while hashing with source positions ([`hash128_with_spans`]).
    static HASH_SPANS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set to compile without the model and layout caches (tests compare
    /// against it).
    static BYPASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Layouts actually computed on this thread (tests).
    #[cfg(test)]
    static LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Parts actually read into the model on this thread (tests).
    #[cfg(test)]
    static PARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A 128-bit SipHash of a value. Source [`Span`](crate::ast::Span)s hash as
/// nothing, so for the score this is a hash of the music, not of where it
/// was written.
pub fn hash128<T: Hash + ?Sized>(value: &T) -> u128 {
    use siphasher::sip128::Hasher128;
    let mut h = siphasher::sip128::SipHasher13::new();
    value.hash(&mut h);
    h.finish128().as_u128()
}

/// As [`hash128`], but source positions count: for the caches of values that
/// hold them. An edit elsewhere leaves most of them as they are (see
/// [`crate::source`]).
pub fn hash128_with_spans<T: Hash + ?Sized>(value: &T) -> u128 {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            HASH_SPANS.with(|h| h.set(self.0));
        }
    }
    let _restore = Restore(HASH_SPANS.with(|h| h.replace(true)));
    hash128(value)
}

/// Hash a span: as nothing, except in [`hash128_with_spans`].
pub(crate) fn hash_span<H: Hasher>(span: &crate::ast::Span, state: &mut H) {
    if HASH_SPANS.with(|h| h.get()) {
        state.write_usize(span.start);
        state.write_usize(span.end);
    }
}

/// A 128-bit hash of a value's `Debug` form, for values that hold floats or
/// JSON and so have no `Hash` (the style, the page, the options). The form is
/// streamed into the hasher without building the string. Every field counts,
/// so a field added later is covered without further work.
pub fn content_hash<T: Debug + ?Sized>(value: &T) -> u128 {
    use siphasher::sip128::Hasher128;
    struct W(siphasher::sip128::SipHasher13);
    impl fmt::Write for W {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut w = W(siphasher::sip128::SipHasher13::new());
    let _ = write!(w, "{value:?}");
    w.0.finish128().as_u128()
}

impl Hash for Options {
    fn hash<H: Hasher>(&self, state: &mut H) {
        content_hash(self).hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Counting<'a> {
        main: String,
        files: Vec<(&'a str, &'a str)>,
        loads: &'a Cell<usize>,
    }

    impl World for Counting<'_> {
        fn main(&self) -> String {
            self.main.clone()
        }
        fn load(&self, path: &str) -> Result<String, String> {
            self.loads.set(self.loads.get() + 1);
            self.files.iter().find(|(p, _)| *p == path).map(|(_, t)| t.to_string()).ok_or_else(|| "missing".into())
        }
    }

    #[test]
    fn hash_ignores_spans() {
        use crate::ast::Span;
        let a = (Span { start: 1, end: 4 }, "x");
        let b = (Span { start: 90, end: 93 }, "x");
        assert_eq!(hash128(&a), hash128(&b));
        assert_ne!(hash128(&a), hash128(&(Span { start: 1, end: 4 }, "y")));
    }

    #[test]
    fn engrave_is_memoized_and_matches_a_fresh_engraving() {
        let src = "#part(violin)[ c'4 d e f | g1 |. ]";
        let loads = Cell::new(0);
        let w = Counting { main: src.into(), files: vec![], loads: &loads };
        let a = engrave(&w, &Options::default()).unwrap();
        let b = engrave(&w, &Options::default()).unwrap();
        let fresh = crate::engrave(src, &Options::default()).unwrap();
        assert_eq!(a.systems[0].svg, b.systems[0].svg);
        assert_eq!(a.systems[0].svg, fresh.systems[0].svg);
    }

    #[test]
    fn edits_reuse_unchanged_movements() {
        let mvt = |n: &str, notes: &str| format!("#movement({n})[ #part(violin)[ {notes} |. ] ]\n");
        let one = format!("{}{}", mvt("I", "c'4 d e f | g1"), mvt("II", "e'2 d | c1"));
        let two = format!("// a comment that moves every span\n{}{}", mvt("I", "c'4 d e f | g1"), mvt("II", "e'2 f | c1"));
        let a = crate::engrave(&one, &Options::default()).unwrap();
        let before = LAYOUTS.with(|n| n.get());
        let b = crate::engrave(&two, &Options::default()).unwrap();
        assert_eq!(LAYOUTS.with(|n| n.get()) - before, 1, "only the edited movement is laid out again");
        let fresh = fresh(&two).unwrap();
        // The first movement is unchanged, the second is new; both match a
        // compilation without any cache.
        assert_eq!(a.systems[0].svg, b.systems[0].svg);
        assert_ne!(a.systems[1].svg, b.systems[1].svg);
        assert_eq!(b.systems.iter().map(|s| &s.svg).collect::<Vec<_>>(), fresh.systems.iter().map(|s| &s.svg).collect::<Vec<_>>());
    }

    /// Engrave without any cache of the model or the layout.
    fn fresh(src: &str) -> Result<Output, Vec<Diagnostic>> {
        BYPASS.with(|x| x.set(true));
        let (doc, diags, sources) = crate::parser::parse_project(src, &crate::source::no_loader);
        let out = crate::engrave_parsed(&Parsed { doc, diags, sources, failed_loads: vec![] }, &Options::default());
        BYPASS.with(|x| x.set(false));
        out
    }

    #[test]
    fn edits_reuse_the_other_parts() {
        // Range warnings, a cue, a rehearsal mark and a transposing part, so
        // that what the parts bring to the score is there too.
        let score = |head: &str, flute: &str, horn: &str| {
            format!("{head}#set cues(in-score: true)\n#key(d)\n#part(flute)[\n  {flute} | #mark f1 | d1 |.\n]\n#part(clarinet)[ c'''''4 d e f | #cue(@horn)[ R ] | c1 |. ]\n#part(horn)[ {horn} | g4 a b c | c1 |. ]\n")
        };
        let same = |src: &str| {
            let (a, b) = (crate::engrave(src, &Options::default()).unwrap(), fresh(src).unwrap());
            assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap(), "{src}");
            assert!(a.diagnostics.iter().any(|d| d.code == "W0004"));
        };
        let read = |src: &str| {
            let before = PARTS.with(|n| n.get());
            crate::engrave(src, &Options::default()).unwrap();
            PARTS.with(|n| n.get()) - before
        };
        let first = score("", "c4 d e f", "R");
        assert_eq!(read(&first), 3, "the score its cue is taken from has the same parts");
        same(&first);
        // A comment above the parts moves them all, and changes none.
        let moved = score("// a comment\n", "c4 d e f", "R");
        assert_eq!(read(&moved), 0);
        same(&moved);
        // An edit in one part, a comment or a note, reads that part again.
        for (flute, horn) in [("c4 d /* here */ e f", "R"), ("c4 d e g", "R"), ("c4 d e f", "c1")] {
            let edited = score("", flute, horn);
            assert_eq!(read(&edited), 1, "{edited}");
            same(&edited);
        }
        // The other parts line up with the first one's meters.
        let longer = score("", "#time(3/4) c4 d e", "R");
        assert_eq!(read(&longer), 3);
        same(&longer);
    }

    #[test]
    fn includes_are_tracked() {
        let loads = Cell::new(0);
        let main = "#include \"horn.ras\"".to_string();
        let w = Counting { main: main.clone(), files: vec![("horn.ras", "#part(horn)[ c'1 |. ]")], loads: &loads };
        let a = engrave(&w, &Options::default()).unwrap();
        let w2 = Counting { main, files: vec![("horn.ras", "#part(horn)[ g'1 |. ]")], loads: &loads };
        let b = engrave(&w2, &Options::default()).unwrap();
        assert_ne!(a.systems[0].svg, b.systems[0].svg, "a changed include is seen");
    }
}
