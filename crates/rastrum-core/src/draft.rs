//! A project evaluated, ready to be laid out.
//!
//! Only Typst can tell how much room some texts take (see
//! [`measure`](crate::measure)), and it has to know which texts there are. A
//! [`Draft`] is all that is worked out before anything has a place on the
//! page: it lists those texts, and is laid out and drawn once they are
//! measured.

use std::collections::BTreeMap;

use crate::ast::Document;
use crate::incremental::{self, Parsed};
use crate::measure::{checking_lookups, extents_of, Extent};
use crate::render::{Output, PageOut, SystemOut};
use crate::source::Sources;
use crate::style::Style;
use crate::{codes, diagnostic, layout, model, render, rules, work, Diagnostic, Options};

pub(crate) struct Draft {
    kind: Kind,
    /// The host's options, with the template the file chooses.
    opts: Options,
    /// The blocks of Typst in the project, and how many movements it has.
    typst: Vec<crate::ast::TypstBlock>,
    movements: usize,
}

/// What finishes a draft.
#[derive(Clone, Copy)]
pub(crate) struct Finish<'a> {
    /// The sources of the project the draft was made from.
    pub sources: &'a Sources,
    /// The texts' measured extents.
    pub extents: &'a BTreeMap<String, Extent>,
}

enum Kind {
    Score(Box<ScoreDraft>),
    Work(Box<work::Draft>),
}

/// An evaluated score and what it is laid out with.
pub(crate) struct Evaluated {
    pub score: model::Built,
    pub style: Style,
    pub page: PageOut,
    pub opts: Options,
    /// The document it was built from.
    pub doc: Document,
    /// The texts to measure.
    texts: SystemOut,
}

impl Evaluated {
    pub fn new(score: model::Built, doc: Document, style: Style, page: PageOut, opts: Options) -> Self {
        let texts = layout::texts(&score, &style, &page, &opts);
        Evaluated { score, style, page, opts, doc, texts }
    }

    /// The engraving, or without `finish` its outline: the texts to measure as
    /// those of one system. `scope` is where the score's rule scopes start in
    /// the output's.
    pub fn output(&self, finish: Option<Finish>, scope: u32) -> Output {
        let Evaluated { score, style, page, opts, doc, texts } = self;
        let Some(Finish { sources, extents }) = finish else {
            return Output { systems: vec![texts.clone()], ..Output::of(score, style, page) };
        };
        let mut opts = Options { text_extents: extents_of(&texts.texts, extents, scope), ..opts.clone() };
        let mut out = checking_lookups(&texts.texts, || incremental::layout(score, style, page, &opts));
        if out.long_bars.is_empty() {
            render::resolve_links(&mut out.systems, score, sources);
            return out;
        }
        // Bars too wide for a system (`layout.split-long-bars`): the score is
        // built again with them divided. (The first build reported its
        // diagnostics.)
        opts.split_bars.extend(out.long_bars.iter().copied());
        let score = model::build(sources, doc, &opts, style, &mut vec![]);
        out = checking_lookups(&texts.texts, || incremental::layout(&score, style, page, &opts));
        render::resolve_links(&mut out.systems, &score, sources);
        out
    }
}

/// A score without movements.
struct ScoreDraft {
    score: Evaluated,
    part_scores: Vec<String>,
    diags: Vec<Diagnostic>,
}

impl Draft {
    /// Evaluate a parsed project. `opts` has no measured extents.
    pub fn new(parsed: &Parsed, opts: &Options) -> Result<Draft, Vec<Diagnostic>> {
        let (doc, sources) = (&parsed.doc, &parsed.sources);
        let mut diags = parsed.diags.clone();
        if diags.iter().any(|d| d.is_error()) {
            return Err(diags);
        }
        let opts = opts.with_template(doc);
        if opts.template.as_deref() != Some("blank") {
            crate::check_no_music(doc, sources, &mut diags);
        }
        let kind = if doc.movements.is_empty() {
            Kind::Score(Box::new(ScoreDraft::new(doc, sources, &opts, diags)?))
        } else {
            Kind::Work(Box::new(work::Draft::new(doc, sources, &opts, diags)?))
        };
        Ok(Draft { kind, opts, typst: crate::embed::blocks(doc), movements: doc.movements.len() })
    }

    /// The engraving, or without `finish` its outline (see
    /// [`outline_project`](crate::outline_project)).
    pub fn output(&self, finish: Option<Finish>) -> Output {
        let mut out = match &self.kind {
            Kind::Score(d) => d.output(finish),
            Kind::Work(d) => d.output(finish),
        };
        crate::embed::place(&self.typst, self.movements, &mut out);
        crate::part_name_header(&mut out, &self.opts);
        crate::room_for_page_text(&mut out);
        out
    }
}

impl ScoreDraft {
    fn new(whole: &Document, sources: &Sources, opts: &Options, mut diags: Vec<Diagnostic>) -> Result<ScoreDraft, Vec<Diagnostic>> {
        crate::check_outputs(whole, sources, &mut diags);
        let handles: Vec<String> = whole.parts.iter().map(|p| p.handle.clone()).collect();
        if !crate::check_players(&handles, sources, opts, &mut diags) {
            return Err(diags);
        }
        let Some((doc, opts)) = crate::for_output(whole, sources, opts, &mut diags) else {
            return Err(diags);
        };
        if !doc.parts.is_empty() && doc.parts.iter().all(|p| opts.hidden.contains(&p.handle)) {
            let (_, sp) = doc.hidden_parts.last().cloned().unwrap_or_default();
            diagnostic::Builder::push(&mut diags, sources, Diagnostic::error(sources, sp, "every part is hidden, so there is nothing to engrave")).code(codes::E0118).help("keep `#show @label: none` for the parts that are only there to be cued");
            return Err(diags);
        }
        let mut style = crate::resolve_style(&doc, sources, &opts, &mut diags);
        // (`score` when neither the file nor the host names one.)
        if !opts.is_part_score() && opts.template.is_none() {
            style.layout.template = "score".into();
        }
        crate::check_music_font(&doc, &style, sources, &opts, &mut diags);
        crate::check_hidden_in_score(whole, sources, &style, &opts, &mut diags);
        let score = model::build(sources, &doc, &opts, &style, &mut diags);
        crate::check_long_system(&doc, &score, &style, sources, &opts, &mut diags);
        if diags.iter().any(|d| d.is_error()) {
            return Err(diags);
        }
        let page = crate::page_for(&style, &opts, score.staves.len());
        Ok(ScoreDraft { score: Evaluated::new(score, doc, style, page, opts), part_scores: crate::part_scores(whole), diags })
    }

    fn output(&self, finish: Option<Finish>) -> Output {
        let doc = &self.score.doc;
        let mut out = self.score.output(finish, 0);
        out.scopes = rules::flatten(&crate::base_rules(doc), &doc.scopes);
        rules::resolve_fields(&mut out);
        out.labels = doc.parts.iter().map(|p| p.handle.clone()).collect();
        out.part_scores = self.part_scores.clone();
        out.diagnostics = self.diags.clone();
        if let Some(Finish { sources, .. }) = finish {
            crate::check_missing_glyphs(&mut out, doc, sources, &self.score.opts);
        }
        out
    }
}
