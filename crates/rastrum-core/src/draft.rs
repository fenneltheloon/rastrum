//! A project evaluated and laid out by estimates of its texts' extents.
//!
//! Only Typst can tell how much room some texts take (see
//! [`measure`](crate::measure)), and it needs a layout to know which texts
//! there are. A [`Draft`] keeps all that was worked out for that layout, so
//! that finishing it with the measured extents costs only the systems whose
//! texts turned out larger or smaller.

use std::collections::BTreeMap;

use crate::ast::Document;
use crate::incremental::Parsed;
use crate::measure::{Estimated, Extent, Setting};
use crate::render::{Output, PageOut};
use crate::source::Sources;
use crate::style::Style;
use crate::{codes, diagnostic, model, render, rules, work, Diagnostic, Options};

pub(crate) struct Draft {
    kind: Kind,
    /// The host's options, with the template the file chooses.
    opts: Options,
}

enum Kind {
    Score(Box<ScoreDraft>),
    Work(Box<work::Draft>),
}

/// A score without movements.
struct ScoreDraft {
    /// The document, options and style of the output asked for.
    doc: Document,
    opts: Options,
    style: Style,
    page: PageOut,
    estimated: Estimated,
    part_scores: Vec<String>,
    diags: Vec<Diagnostic>,
}

impl Draft {
    /// Evaluate and lay out a parsed project. `opts` has no measured extents.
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
        Ok(Draft { kind, opts })
    }

    /// The engraving, with the texts' measured extents. `sources` are those
    /// of the project it was made from.
    pub fn output(&self, sources: &Sources, extents: &BTreeMap<String, Extent>) -> Output {
        let mut out = match &self.kind {
            Kind::Score(d) => d.output(sources, extents),
            Kind::Work(d) => d.output(sources, extents),
        };
        crate::part_name_header(&mut out, &self.opts);
        crate::room_for_page_text(&mut out);
        out
    }
}

impl ScoreDraft {
    fn new(whole: &Document, sources: &Sources, opts: &Options, mut diags: Vec<Diagnostic>) -> Result<ScoreDraft, Vec<Diagnostic>> {
        crate::check_outputs(whole, sources, &mut diags);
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
        let with = Setting { style: &style, page: &page, opts: &opts };
        let estimated = Estimated::new(score, with, |o| model::build(sources, &doc, o, &style, &mut vec![]));
        Ok(ScoreDraft { part_scores: crate::part_scores(whole), doc, opts, style, page, estimated, diags })
    }

    fn output(&self, sources: &Sources, extents: &BTreeMap<String, Extent>) -> Output {
        let ScoreDraft { doc, opts, style, page, .. } = self;
        let (mut out, score) = self.estimated.output(Setting { style, page, opts }, extents, 0, |o| model::build(sources, doc, o, style, &mut vec![]));
        render::resolve_links(&mut out.systems, &score, sources);
        out.scopes = rules::flatten(&crate::base_rules(doc), &doc.scopes);
        rules::resolve_fields(&mut out);
        out.labels = doc.parts.iter().map(|p| p.handle.clone()).collect();
        out.part_scores = self.part_scores.clone();
        out.diagnostics = self.diags.clone();
        crate::check_missing_glyphs(&mut out, doc, sources, opts);
        out
    }
}
