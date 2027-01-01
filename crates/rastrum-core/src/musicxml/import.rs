//! MusicXML import: a file from another notation program as Rastrum source.
//!
//! [`import`] reads `score-partwise` and `score-timewise`, plain or
//! compressed (`.mxl`), and writes the source a person would: concert pitch
//! whatever the parts transpose by, marks on the notes they belong to, and
//! nothing that Rastrum decides by itself. To know what that is, the result
//! is exported once ([`super::export`]) and compared with the file: beams,
//! clefs, octave lines and courtesy accidentals are written only where they
//! would come out otherwise.
//!
//! - `file`: the document in the file.
//! - `read`: its parts and measures, with everything at its time.
//! - `players`: which instrument a part is for.
//! - `voices`: voices and tuplets.
//! - `marks`, `directions`, `symbols`: what stands on and beside the notes.
//! - `build`: all of it as a [`crate::write::Piece`].

mod build;
mod compare;
mod directions;
mod file;
mod marks;
mod players;
mod read;
mod symbols;
mod voices;

use read::Element;

use crate::write::{self, Imported};

/// What of a file does not make it into the source.
#[derive(Debug, Default)]
pub(super) struct Lost {
    part: String,
    bar: String,
    /// The thing in singular and plural, how many, and where the first is.
    things: Vec<(&'static str, &'static str, usize, String)>,
    notes: Vec<String>,
}

impl Lost {
    fn part(&mut self, name: &str) {
        self.part = name.into();
    }
    fn bar(&mut self, number: &str) {
        self.bar = number.into();
    }
    fn place(&mut self, bar: &str, part: &str) {
        self.part(part);
        self.bar(bar);
    }
    fn add(&mut self, one: &'static str, several: &'static str) {
        match self.things.iter_mut().find(|t| t.0 == one) {
            Some(t) => t.2 += 1,
            None => {
                let part = if self.part.is_empty() { String::new() } else { format!(" of {}", self.part) };
                self.things.push((one, several, 1, format!("bar {}{part}", self.bar)));
            }
        }
    }
    fn note(&mut self, text: String) {
        if !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }
    fn sentences(self) -> Vec<String> {
        let things = self.things.into_iter().map(|(one, several, n, place)| if n == 1 { format!("1 {one} ({place})") } else { format!("{n} {several} (first in {place})") });
        self.notes.into_iter().chain(things).collect()
    }
}

/// Read a MusicXML file (`.musicxml`, `.xml` or `.mxl`) as Rastrum source.
///
/// The error is a sentence about what is wrong with the file. What the file
/// has that the source does not is listed in [`Imported::notes`].
pub fn import(data: &[u8]) -> Result<Imported, String> {
    let text = file::text(data)?;
    let doc = file::parse(&text)?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "score-partwise" | "score-timewise" => {}
        "opus" => return Err("the file is a list of scores (an opus), not a score: import each score by itself".into()),
        other => return Err(format!("the file is not a MusicXML score: it starts with <{other}>")),
    }
    let built = |looks: &build::Looks| {
        let mut lost = Lost::default();
        let parts = read::parts(root, &mut lost);
        if parts.is_empty() || parts.iter().all(|p| p.bars.is_empty()) {
            return Err("the score has no music in it".to_string());
        }
        let mut b = build::build(parts, concert(root), looks, &mut lost);
        b.piece.info = info(root);
        b.piece.setup.insert(0, page(root));
        b.piece.setup.extend(old_style_rests(root));
        Ok((b, lost))
    };
    let (first, mut lost) = built(&build::Looks::default())?;
    let mut source = write::source(&first.piece);
    if let Some(shown) = engraved(&source) {
        let looks = compare::looks(&first.shown, &shown);
        if !looks.is_empty() {
            let (second, again) = built(&looks)?;
            source = write::source(&second.piece);
            lost = again;
        }
        let missing = compare::missing(&first.shown, &shown);
        if missing > 0 {
            lost.note(format!("{missing} notes may have come out otherwise than in the file: check the source against it."));
        }
    }
    Ok(Imported { source, notes: lost.sentences() })
}

/// What the source looks like engraved, read back from its export.
fn engraved(source: &str) -> Option<Vec<build::Shown>> {
    let out = super::export(source, &|p: &str| Err(p.to_string()), &crate::Options::default()).ok()?;
    let doc = file::parse(&out.files.first()?.xml).ok()?;
    let root = doc.root_element();
    let mut lost = Lost::default();
    Some(build::build(read::parts(root, &mut lost), concert(root), &build::Looks::default(), &mut lost).shown)
}

/// The page the file is laid out on, or A4 if it does not say. A page that
/// is no known paper gets the nearest, as programs round their sizes.
fn page(root: roxmltree::Node) -> String {
    const PAPERS: [(&str, f64, f64); 6] = [("a4", 210.0, 297.0), ("us-letter", 215.9, 279.4), ("us-legal", 215.9, 355.6), ("a3", 297.0, 420.0), ("a5", 148.0, 210.0), ("us-tabloid", 279.4, 431.8)];
    let size = || {
        let d = root.child("defaults")?;
        let scale = d.child("scaling")?;
        let mm = scale.number::<f64>("millimeters")? / scale.number::<f64>("tenths")?;
        let page = d.child("page-layout")?;
        Some((page.number::<f64>("page-width")? * mm, page.number::<f64>("page-height")? * mm)).filter(|s| s.0.is_finite() && s.1.is_finite() && s.0 > 0.0 && s.1 > 0.0)
    };
    let (w, h) = size().unwrap_or((210.0, 297.0));
    let away = |p: &&(&str, f64, f64)| ((p.1 - w.min(h)).abs() + (p.2 - w.max(h)).abs()) as i64;
    let paper = PAPERS.iter().min_by_key(away).map_or("a4", |p| p.0);
    format!("#set page(paper: \"{paper}\"{})", if w > h { ", flipped: true" } else { "" })
}

/// The set rule for old-style multi-bar rests, if the file has any. Its
/// longest one sets the limit, where that is above the usual one.
fn old_style_rests(root: roxmltree::Node) -> Option<String> {
    let symbols = root.descendants().filter(|n| n.has_tag_name("multiple-rest") && n.attribute("use-symbols") == Some("yes"));
    let longest = symbols.filter_map(|n| n.text()?.trim().parse::<u32>().ok()).max()?;
    let usual = crate::style::RestStyle::default().old_style_limit;
    let limit = if longest > usual { format!(", old-style-limit: {longest}") } else { String::new() };
    Some(format!("#set rests(multi-rest-style: \"old-style\"{limit})"))
}

/// Whether the parts are written at sounding pitch.
fn concert(root: roxmltree::Node<'_, '_>) -> bool {
    root.descendants().take_while(|n| !n.has_tag_name("part-list")).any(|n| n.has_tag_name("concert-score"))
}

/// The titles, and who made the music.
fn info<'a>(root: roxmltree::Node<'a, 'a>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut put = |key: &str, text: Option<&str>| {
        let text = text.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() && !out.iter().any(|o| o.0 == key || o.1 == text) {
            out.push((key.into(), text));
        }
    };
    let work = root.child("work");
    let title = work.and_then(|w| w.value("work-title"));
    // Some programs put the name of the file here.
    let movement = root.value("movement-title").filter(|t| ![".xml", ".musicxml", ".mxl", ".mus", ".sib"].iter().any(|e| t.to_lowercase().ends_with(e)));
    let credits: Vec<_> = root.all("credit").filter(|c| c.attribute("page").is_none_or(|p| p == "1")).collect();
    let words = |c: &roxmltree::Node<'a, 'a>| c.child("credit-words").and_then(|w| w.text());
    let credit = |kind: &str| credits.iter().find(|c| c.all("credit-type").any(|t| t.text() == Some(kind))).and_then(words);
    // With no title anywhere else, the largest words on the page.
    let size = |c: &roxmltree::Node<'a, 'a>| c.child("credit-words").and_then(|w| w.attribute("font-size")?.parse::<f64>().ok()).unwrap_or(0.0);
    let largest = || credits.iter().filter(|c| size(c) >= 14.0).max_by(|a, b| size(a).total_cmp(&size(b))).and_then(words);
    put("title", title.or(movement).or_else(|| credit("title")).or_else(largest));
    if title.is_some() {
        put("piece", movement);
    }
    put("subtitle", credit("subtitle"));
    put("opus", work.and_then(|w| w.value("work-number")));
    let id = root.child("identification");
    for c in id.iter().flat_map(|i| i.all("creator")) {
        let kind = c.attribute("type").unwrap_or("composer").to_lowercase();
        put(
            match kind.as_str() {
                "composer" | "lyricist" | "poet" | "arranger" => &kind,
                "words" | "text" => "lyricist",
                _ => continue,
            },
            c.text(),
        );
    }
    for kind in ["composer", "lyricist", "arranger"] {
        put(kind, credit(kind));
    }
    put("copyright", id.and_then(|i| i.value("rights")).or_else(|| credit("rights")));
    put("source", id.and_then(|i| i.value("source")));
    for f in id.and_then(|i| i.child("miscellaneous")).iter().flat_map(|m| m.all("miscellaneous-field")) {
        let key = match f.attribute("name").unwrap_or("") {
            "subtitle" => "subtitle",
            "dedicated to" | "dedication" => "dedication",
            "instrument" => "instrument",
            "date written" => "date",
            "tagline" => "tagline",
            _ => continue,
        };
        put(key, f.text());
    }
    out
}

#[cfg(test)]
mod tests;
