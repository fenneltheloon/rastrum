//! MIDI: a score as it sounds, in a Standard MIDI File, and MIDI files as
//! scores.
//!
//! [`import`] reads a file as Rastrum source.
//!
//! [`export`] evaluates the score as [`crate::musicxml`] does, puts its
//! measures in the order they are played (`order`), works out how they
//! sound ([`performance`]), and writes that as a file ([`mod@file`]). A file
//! holds one movement, so a work with movements gives one file for each.

pub mod file;
mod import;
mod order;
pub mod performance;

pub use import::import;
use serde::Serialize;

use crate::ast::Document;
use crate::diagnostic::Diagnostic;
use crate::model::Score;
use crate::source::{Loader, Sources};
use crate::style::Style;
use crate::Options;
use performance::Performance;

/// A project as MIDI.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Midi {
    /// One file for each movement in which music is played; a single one for
    /// a work without movements, and none for a score without music.
    pub files: Vec<MidiFile>,
    pub diagnostics: Vec<Diagnostic>,
}

/// One Standard MIDI File.
#[derive(Clone, Debug, Serialize)]
pub struct MidiFile {
    /// The movement's number from 1, its label and its title. All empty in a
    /// work without movements.
    pub movement: Option<usize>,
    pub handle: Option<String>,
    pub title: Option<String>,
    pub bytes: Vec<u8>,
}

impl MidiFile {
    /// What to add to the name of a work's file for this movement:
    /// `-1-allegro`. Empty in a work without movements.
    pub fn suffix(&self) -> String {
        crate::musicxml::movement_suffix(self.movement, self.handle.as_deref(), self.title.as_deref())
    }
}

/// A movement as it sounds: its number, label and title, and the music.
type Played = (Option<usize>, Option<String>, Option<String>, Performance);

/// Write a project as MIDI. The options choose the score or a part score
/// (`part`, `template`), the parts and the movements, as for
/// [`crate::engrave_project`].
pub fn export(src: &str, loader: Loader, opts: &Options) -> Result<Midi, Vec<Diagnostic>> {
    let (played, diagnostics) = performances(src, loader, opts)?;
    let files = played.into_iter().map(|(movement, handle, title, p)| MidiFile { movement, handle, title, bytes: file::write(&p) }).collect();
    Ok(Midi { files, diagnostics })
}

/// The project as it sounds, a performance for each movement.
pub fn performances(src: &str, loader: Loader, opts: &Options) -> Result<(Vec<Played>, Vec<Diagnostic>), Vec<Diagnostic>> {
    crate::glyphs::with_font(crate::music_font(opts), || {
        let parsed = crate::parse(src, loader);
        let (doc, sources, mut diags) = (&parsed.doc, &parsed.sources, parsed.diags.clone());
        if diags.iter().any(|d| d.is_error()) {
            return Err(diags);
        }
        // Players keep a track of their own: condensing is for the page.
        let mut opts = opts.with_template(doc);
        let style = opts.style.as_object().cloned().unwrap_or_default();
        opts.style = serde_json::Value::Object(style.into_iter().chain([("condense.enabled".to_string(), false.into())]).collect());
        if opts.template.as_deref() != Some("blank") {
            crate::check_no_music(doc, sources, &mut diags);
        }
        let played = if doc.movements.is_empty() { single(doc, sources, &opts, &mut diags) } else { movements(doc, sources, &opts, &mut diags) };
        if diags.iter().any(|d| d.is_error()) {
            return Err(diags);
        }
        Ok((played, diags))
    })
}

fn single(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<Played> {
    crate::check_outputs(doc, sources, diags);
    let Some((doc, opts)) = crate::for_output(doc, sources, opts, diags) else { return vec![] };
    let style = crate::resolve_style(&doc, sources, &opts, diags);
    let score = crate::model::build(sources, &doc, &opts, &style, diags);
    if diags.iter().any(|d| d.is_error()) || score.parts.iter().all(|p| p.tacet) {
        return vec![];
    }
    vec![(None, None, None, perform(&score, &style))]
}

fn movements(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<Played> {
    let built = crate::work::engravings(doc, sources, opts, diags);
    let there = built.into_iter().filter(|(_, score, ..)| score.parts.iter().any(|p| !p.tacet));
    there
        .map(|(n, score, style, _)| {
            let m = &doc.movements[n - 1];
            (Some(n), m.handle.as_ref().map(|h| h.0.clone()), m.title.clone(), perform(&score, &style))
        })
        .collect()
}

fn perform(score: &Score, style: &Style) -> Performance {
    let (score, _) = crate::musicxml::repeats::write_out(score);
    performance::perform(&score, style, &order::played(&score))
}

#[cfg(test)]
mod tests;
