//! `rastrum profile`: how long each phase of a compilation takes, from cold
//! caches and again after a change, as the editor buttons show it.

use std::time::Instant;

use crate::Args;

/// Time one compilation of `args`, phase by phase. Returns a Markdown report.
pub fn report(args: &Args) -> Result<String, String> {
    let project = crate::Project::open(args)?;
    let opts = project.with_music_font(&crate::engrave_opts(args));
    // From cold caches.
    rastrum_core::incremental::evict(0);
    let t = Instant::now();
    let parsed = rastrum_core::parse(&project.src, &|p: &str| project.load(p));
    let parse = t.elapsed();
    let files = parsed.sources.files.len();
    let t = Instant::now();
    let analysis = rastrum_core::analysis::analyze(&project.src, &|p: &str| project.load(p), &opts);
    let evaluate = t.elapsed();
    let t = Instant::now();
    let engraved = project.engrave_measured(&opts).map_err(|d| format!("the score has {} error(s): run `rastrum check`", d.iter().filter(|d| d.is_error()).count()))?;
    let layout = t.elapsed();
    let t = Instant::now();
    let doc = crate::typeset_with(&engraved, project.dir(), Some(&project))?;
    let typeset = t.elapsed();
    let t = Instant::now();
    let (pages, pdf) = export(&doc)?;
    let export = t.elapsed();
    // Again, as after an edit that changes nothing: what the caches save.
    let t = Instant::now();
    let again = project.engrave_measured(&opts).map_err(|_| String::from("second compile failed"))?;
    let _ = crate::typeset_with(&again, project.dir(), Some(&project))?;
    let warm = t.elapsed();
    let ms = |d: std::time::Duration| format!("{:.1} ms", d.as_secs_f64() * 1000.0);
    let total = parse + evaluate + layout + typeset + export;
    let bars = engraved.systems.last().map_or(0, |s| s.measures.1);
    let notes = analysis.events.iter().filter(|e| e.kind == "note").count();
    let name = args.input.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    Ok(format!(
        "# Profile of {name}\n\n\
         | Phase | Time | |\n|---|---:|---|\n\
         | Parse | {} | {files} file(s) |\n\
         | Evaluate | {} | {notes} notes, {} events |\n\
         | Layout | {} | {} systems, {bars} bars |\n\
         | Typeset (Typst) | {} | {} |\n\
         | Export PDF | {} | {} kB |\n\
         | **Total, from cold caches** | **{}** | |\n\
         | Recompile, nothing changed | {} | what an edit elsewhere costs at best |\n",
        ms(parse),
        ms(evaluate),
        analysis.events.len(),
        ms(layout.saturating_sub(evaluate)),
        engraved.systems.len(),
        ms(typeset),
        pages,
        ms(export),
        pdf / 1024,
        ms(total),
        ms(warm),
    ))
}

/// Write the document as PDF: its pages (as the report shows them) and size.
/// An installed Typst lays out and writes in one step, which the report
/// counts as the export.
fn export(doc: &crate::doc::Doc) -> Result<(String, usize), String> {
    match doc {
        #[cfg(feature = "embed-typst")]
        crate::doc::Doc::Paged(doc) => {
            let pdf = typst_pdf::pdf(doc, &typst_pdf::PdfOptions::default()).map_err(|e| e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>().join("\n"))?;
            Ok((format!("{} pages", doc.pages().len()), pdf.len()))
        }
        doc => {
            let out = std::env::temp_dir().join(format!("rastrum-profile-{}.pdf", std::process::id()));
            doc.export(&out, "pdf", 144.0)?;
            let size = std::fs::metadata(&out).map(|m| m.len() as usize).unwrap_or(0);
            let _ = std::fs::remove_file(&out);
            Ok(("installed Typst: laid out on export".into(), size))
        }
    }
}

/// `rastrum profile`: print the report.
pub fn run(args: &Args) -> Result<(), String> {
    println!("{}", report(args)?);
    Ok(())
}
