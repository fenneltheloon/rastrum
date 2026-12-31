//! `rastrum mdbook`: an mdbook preprocessor that keeps the documentation in
//! step with the engraver.
//!
//! - ```` ```rastrum ```` code blocks are engraved and the result is inserted
//!   under the source as inline SVG. Options follow the language, separated by
//!   commas: `hide-source`, `no-render`, `fail` (the example is meant to
//!   produce errors; they are shown instead of music), `width=120mm` (line
//!   width, default 150mm), `file=path.ras` (the block defines a file that
//!   later blocks on the page can `#include`; it is shown, not engraved),
//!   `part=horn` (engrave the part score of the part labelled `horn`, with
//!   its cues, instead of the full score), `template=parts` (engrave the
//!   whole example with the part-score template), `layout={…}` (engrave a
//!   layout of `rastrum.toml`, an inline table with `;` for its commas), `page` (show whole pages on the
//!   score's paper, as `rastrum compile` writes them) or `snippet` (show the
//!   music cropped, as `rastrum compile --paper auto`). Without either, an
//!   example with a `#set page(…)` rule
//!   is shown on its pages and every other example as a snippet. Either way
//!   the example goes through the same Typst typesetting as the command line,
//!   so its fonts, title block and layout are the real output.
//! - `{{#rastrum style-reference}}` (optionally followed by a group key),
//!   `{{#rastrum commands}}` (optionally a category), `{{#rastrum instruments}}`,
//!   `{{#rastrum papers}}`, `{{#rastrum cli-help}}` (or `{{#rastrum cli-help compile}}` for one command), `{{#rastrum error-codes}}`
//!   and `{{#rastrum version}}` expand to tables generated from the
//!   engraver's own registries.
//!
//! Its stylesheet and script are `assets/mdbook/rastrum.css` and
//! `assets/mdbook/rastrum.js`. (Rastrum's own book is built with shiroa
//! instead, from Typst pages: see `docs/book.typ`.)
//!
//! Configure in `book.toml`:
//!
//! ```toml
//! [preprocessor.rastrum]
//! command = "cargo run -q -p rastrum-cli -- mdbook"
//! ```

use std::collections::HashMap;
use std::io::Read;

use serde_json::Value;

pub fn run(_query: Option<&str>) -> Result<(), String> {
    let argv: Vec<String> = std::env::args().collect();
    if argv.get(2).map(String::as_str) == Some("supports") {
        // Inline SVG only makes sense for HTML output.
        let renderer = argv.get(3).map(String::as_str).unwrap_or("");
        return if renderer == "html" || renderer == "markdown" { Ok(()) } else { Err(String::new()) };
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&input).map_err(|e| format!("mdbook: invalid input: {e}"))?;
    let mut book = v.get(1).cloned().ok_or("mdbook: expected [context, book]")?;
    let mut errors = Vec::new();
    walk(&mut book, &mut errors);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    println!("{}", serde_json::to_string(&book).map_err(|e| e.to_string())?);
    Ok(())
}

/// Visit every chapter (any object with `content` and `sub_items`).
fn walk(v: &mut Value, errors: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if m.contains_key("sub_items") {
                let name = m.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
                if let Some(Value::String(c)) = m.get_mut("content") {
                    match process(c) {
                        Ok(out) => *c = out,
                        Err(e) => errors.push(format!("in chapter “{name}”: {e}")),
                    }
                }
            }
            for (_, x) in m.iter_mut() {
                walk(x, errors);
            }
        }
        Value::Array(a) => {
            for x in a {
                walk(x, errors);
            }
        }
        _ => {}
    }
}

/// Expand placeholders and render rastrum blocks in one chapter.
pub fn process(md: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut files: HashMap<String, String> = HashMap::new();
    let mut lines = md.lines().peekable();
    let mut in_other_fence: Option<String> = None;
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if let Some(fence) = &in_other_fence {
            out.push_str(line);
            out.push('\n');
            if trimmed.starts_with(fence.as_str()) && trimmed.trim_start_matches('`').trim().is_empty() {
                in_other_fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            let ticks: String = trimmed.chars().take_while(|&c| c == '`').collect();
            let info = trimmed[ticks.len()..].trim();
            let lang = info.split([',', ' ']).next().unwrap_or("");
            if lang == "rastrum" || lang == "ras" {
                let mut body = String::new();
                for l in lines.by_ref() {
                    if l.trim_start().starts_with(ticks.as_str()) && l.trim().trim_start_matches('`').is_empty() {
                        break;
                    }
                    body.push_str(l);
                    body.push('\n');
                }
                out.push_str(&example(info, &body, &mut files)?);
                continue;
            }
            in_other_fence = Some(ticks);
            out.push_str(line);
            out.push('\n');
            continue;
        }
        out.push_str(&expand_placeholders(line)?);
        out.push('\n');
    }
    Ok(out)
}

/// Expand every `{{#rastrum …}}` on a line. `\{{#rastrum …}}` is left as
/// literal text (without the backslash), for documenting the placeholders.
fn expand_placeholders(line: &str) -> Result<String, String> {
    const OPEN: &str = "{{#rastrum ";
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find(OPEN) {
        let Some(len) = rest[start..].find("}}") else { break };
        let escaped = start > 0 && rest.as_bytes()[start - 1] == b'\\';
        if escaped {
            out.push_str(&rest[..start - 1]);
            out.push_str(&rest[start..start + len + 2]);
            rest = &rest[start + len + 2..];
            continue;
        }
        out.push_str(&rest[..start]);
        let inner = rest[start + OPEN.len()..start + len].trim();
        let (what, arg) = match inner.split_once(char::is_whitespace) {
            Some((w, a)) => (w, Some(a.trim())),
            None => (inner, None),
        };
        out.push_str(&match what {
            "style-reference" => style_reference(arg),
            "commands" => commands_reference(arg),
            "instruments" => instruments_reference(arg),
            "papers" => papers_reference(),
            "elements" => elements_reference(),
            "tunings" => tunings_reference(),
            "cli-help" => format!("```text\n{}\n```", crate::cli::help(arg)?.trim_end()),
            "error-codes" => process(&error_codes_reference())?,
            "version" => env!("CARGO_PKG_VERSION").to_string(),
            other => return Err(format!("unknown placeholder `{{{{#rastrum {other}}}}}`")),
        });
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Every diagnostic code with its explanation, one section each; the
/// examples are engraved like any other.
fn error_codes_reference() -> String {
    let mut out = String::from("| Code | Meaning |\n|---|---|\n");
    for c in rastrum_core::codes::CODES {
        out.push_str(&format!("| [{0}](#{1}) | {2} |\n", c.code, c.code.to_ascii_lowercase(), esc_cell(c.title)));
    }
    for c in rastrum_core::codes::CODES {
        // Headings one level below the page's.
        out.push_str(&format!("\n<a id=\"{}\"></a>\n\n### {}: {}\n\n{}", c.code.to_ascii_lowercase(), c.code, c.title, c.explanation));
    }
    out
}

fn esc_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Settings in an example that only show on a whole page: it is then drawn on
/// its paper rather than as a snippet.
const PAGE_SETTINGS: [&str; 7] = ["page.size", "page.orientation", "page.width", "page.height", "page.margin", "page.page-numbers", "#set page"];

fn example(info: &str, body: &str, files: &mut HashMap<String, String>) -> Result<String, String> {
    let mut hide_source = false;
    let mut render = true;
    let mut expect_fail = false;
    let mut width = "150mm".to_string();
    let mut file = None;
    let mut part = None;
    let mut template = None;
    let mut layout = None;
    let mut page = None;
    for opt in info.split(',').skip(1).map(str::trim) {
        match opt.split_once('=') {
            Some(("width", w)) => width = w.to_string(),
            Some(("part", p)) => part = Some(p.to_string()),
            Some(("template", t)) => template = Some(t.to_string()),
            // A layout of `rastrum.toml`, as an inline table with `;` for `,`.
            Some(("layout", l)) => {
                let table: HashMap<String, rastrum_core::named_layout::NamedLayout> =
                    toml::from_str(&format!("layout = {}", l.replace(';', ","))).map_err(|e| format!("invalid layout `{l}`: {e}"))?;
                layout = table.into_values().next();
            }
            Some(("file", f)) => file = Some(f.to_string()),
            None if opt == "hide-source" => hide_source = true,
            None if opt == "no-render" => render = false,
            None if opt == "fail" => expect_fail = true,
            None if opt == "page" => page = Some(true),
            None if opt == "snippet" => page = Some(false),
            _ if opt.is_empty() => {}
            _ => return Err(format!("unknown rastrum block option `{opt}`")),
        }
    }
    let page = page.unwrap_or_else(|| PAGE_SETTINGS.iter().any(|k| body.contains(k)));
    let mut out = String::new();
    if let Some(f) = &file {
        files.insert(f.clone(), body.to_string());
        out.push_str(&format!("<div class=\"rastrum-file\">{}</div>\n\n", html_escape(f)));
        render = false;
    }
    if !hide_source {
        out.push_str("```rastrum\n");
        out.push_str(body);
        out.push_str("```\n");
    }
    if !render {
        return Ok(out);
    }
    // A snippet is `rastrum compile --paper auto` that breaks at the width of
    // the book; a page example is plain `rastrum compile`, on the score's own paper.
    let style = if page { serde_json::json!({}) } else { serde_json::json!({ "page.size": "auto", "page.auto-width": width }) };
    let mut opts = rastrum_core::Options { style, part, template, ..Default::default() };
    if let Some(l) = &layout {
        l.apply(&mut opts);
    }
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("`{p}` is not defined on this page (add a block with `file={p}`)"));
    let result = crate::with_measured_texts(body, &loader, &opts, &std::env::temp_dir());
    // Diagnostics drawn as the command line draws them, without colour.
    let shown = rastrum_core::diagnostic::MapFiles { main_name: "score.ras", main: body, files };
    let draw = |d: &[rastrum_core::Diagnostic]| -> String { d.iter().map(|d| d.render(&shown, false)).collect::<Vec<_>>().join("\n").trim_end().to_string() };
    match (result, expect_fail) {
        (Ok(o), false) => {
            let doc = crate::typeset(&o, std::env::temp_dir()).map_err(|e| format!("example failed to typeset:\n{body}\n{}", e.trim_start_matches(crate::RENDERED)))?;
            out.push('\n');
            let pages = doc.svgs().map_err(|e| format!("example failed to typeset:\n{body}\n{}", e.trim_start_matches(crate::RENDERED)))?;
            out.push_str(&pages_html(&o, &pages, page));
            out.push('\n');
            if !o.diagnostics.is_empty() {
                out.push_str(&format!("\n<pre class=\"rastrum-diagnostics\">{}</pre>\n", html_escape(&draw(&o.diagnostics))));
            }
        }
        (Err(d), true) => {
            out.push_str(&format!("\n<pre class=\"rastrum-diagnostics\">{}</pre>\n", html_escape(&draw(&d))));
        }
        (Ok(_), true) => return Err(format!("example marked `fail` engraved without errors:\n{body}")),
        (Err(d), false) => {
            let msgs: Vec<String> = d.iter().map(|d| d.to_string()).collect();
            return Err(format!("example failed to engrave:\n{body}\n{}", msgs.join("\n")));
        }
    }
    Ok(out)
}

/// The typeset pages as inline SVG. Typst draws every glyph as an outline, so
/// the fonts are the score's own whatever the reader has installed. Snippets
/// are shown as they are; whole pages are drawn as sheets of paper, captioned
/// with the paper size.
fn pages_html(o: &rastrum_core::Output, pages: &[String], page: bool) -> String {
    let svg = |p: &String| p.replace("\n\n", "\n");
    if !page {
        let body: String = pages.iter().map(svg).collect();
        return format!("<div class=\"rastrum-output\">{body}</div>\n");
    }
    let mut s = String::from("<div class=\"rastrum-pages\">");
    for p in pages {
        s.push_str(&format!("<figure class=\"rastrum-page\">{}</figure>", svg(p)));
    }
    s.push_str("</div>");
    let size = &o.style.page.size;
    let (w, h) = (o.page.width_mm, o.page.height_mm);
    let dims = match (w, h) {
        (Some(w), Some(h)) => format!("{} × {} mm", fmt_mm(w), fmt_mm(h)),
        (Some(w), None) => format!("{} mm wide", fmt_mm(w)),
        _ => "fitted to the music".into(),
    };
    let n = pages.len();
    let named = if size.contains(char::is_whitespace) || size.is_empty() { String::new() } else { format!("<code>{}</code> · ", html_escape(size)) };
    s.push_str(&format!(
        "\n<div class=\"rastrum-paper\">{named}{dims} · {n} page{}</div>\n",
        if n == 1 { "" } else { "s" }
    ));
    s
}

fn fmt_mm(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{r:.0}") } else { format!("{r:.1}") }
}

pub fn style_reference(arg: Option<&str>) -> String {
    use rastrum_core::style::Category;
    // `{{#rastrum style-reference}}`: every setting, by category; with a
    // category (`engraving`) only that one; with a group key, that group.
    let cats: Vec<Category> = match arg.and_then(Category::from_name) {
        Some(c) => vec![c],
        None => Category::ALL.to_vec(),
    };
    let group = arg.filter(|a| Category::from_name(a).is_none());
    let mut s = String::new();
    for cat in cats {
        let c = cat.name();
        if arg.is_none() {
            let title = match cat {
                Category::Layout => "Layout options",
                Category::Notation => "Notation options",
                Category::Engraving => "Engraving options",
            };
            s.push_str(&format!("## {title}\n\n"));
        }
        for g in rastrum_core::usage::style_docs() {
            if group.map_or(false, |k| k != g.key) {
                continue;
            }
            let settings: Vec<_> = g.settings.iter().filter(|st| group.is_some() || st.category == cat).collect();
            if settings.is_empty() {
                continue;
            }
            if group.is_none() {
                s.push_str(&format!("### {} (`{}`)\n\n{}\n\n", g.title, g.key, g.doc));
                let short = if g.key == "page" {
                    "`#set page(setting: value)`, which also takes Typst's `paper`, `flipped`, `margin` and `numbering` (see [Pages](../layout/pages.md))".to_string()
                } else if g.key == "layout" {
                    "`#set layout(setting: value)`".to_string()
                } else {
                    format!("`#set {}(setting: value)`", g.key)
                };
                if g.key == "layout" {
                    s.push_str("Set with `#set layout(setting: value)`; `--set` and Typst's `style:` take the dotted key.\n\n");
                } else {
                    s.push_str(&format!("Set with `#set {c}({}: (setting: value))`, or the short form {short}; `--set` and Typst's `style:` take the dotted key.\n\n", g.key));
                }
            } else {
                s.push_str(&format!("{}\n\n", g.doc));
            }
            s.push_str("| Setting | Key | Kind | Type | Default | Description |\n|---|---|---|---|---|---|\n");
            for st in settings {
                let default = match &st.default {
                    Value::String(x) if x.is_empty() => "*(empty)*".to_string(),
                    Value::String(x) => format!("`{x}`"),
                    other => format!("`{other}`"),
                };
                let a = st.key.strip_prefix(&format!("{}.", g.key)).unwrap_or(&st.key);
                s.push_str(&format!("| `{a}` | `{}` | {} | `{}` | {} | {} |\n", st.key, st.category.name(), st.ty, esc_cell(&default), esc_cell(st.doc)));
            }
            s.push('\n');
        }
        if group.is_some() {
            break;
        }
    }
    s
}

pub fn commands_reference(category: Option<&str>) -> String {
    let all = rastrum_core::usage::commands();
    let mut cats: Vec<&str> = vec![];
    for c in &all {
        if !cats.contains(&c.category) {
            cats.push(c.category);
        }
    }
    let mut s = String::new();
    for cat in cats {
        if category.map_or(false, |k| !k.eq_ignore_ascii_case(cat)) {
            continue;
        }
        if category.is_none() {
            s.push_str(&format!("## {cat}\n\n"));
        }
        s.push_str("| Command | Where | Description | Example |\n|---|---|---|---|\n");
        for c in all.iter().filter(|c| c.category == cat) {
            s.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                command_cell(c),
                c.place(),
                description_cell(c),
                if c.example.is_empty() { String::new() } else { format!("`{}`", esc_cell(c.example)) }
            ));
        }
        s.push('\n');
    }
    s
}

/// The signature, then any aliases.
fn command_cell(c: &rastrum_core::commands::CommandDoc) -> String {
    let mut cell = format!("`{}`", esc_cell(&c.signature()));
    let aliases: Vec<String> = c.names[1..].iter().map(|n| if *n == "…" { "…".to_string() } else { format!("`#{n}`") }).collect();
    if !aliases.is_empty() {
        cell.push_str(&format!("<br>also {}", aliases.join(", ")));
    }
    cell
}

/// The description, then one line per parameter.
fn description_cell(c: &rastrum_core::commands::CommandDoc) -> String {
    use rastrum_core::commands::{Body, ParamKind};
    let mut cell = esc_cell(c.doc);
    for p in c.params {
        let kind = match p.kind {
            ParamKind::Required => "",
            ParamKind::Optional => ", optional",
            ParamKind::Named => ", named",
        };
        cell.push_str(&format!("<br>**`{}`** (`{}`{kind}): {}", p.name, esc_cell(p.values), esc_cell(p.doc)));
    }
    if c.object {
        cell.push_str("<br>Also the options that every object takes (**…**).");
    }
    match c.body {
        Body::Text => cell.push_str(&format!("<br>**`[{}]`**: text in brackets.", c.body_label)),
        Body::Music => cell.push_str(&format!("<br>**`[{}]`**: music in brackets.", c.body_label)),
        Body::None => {}
    }
    cell
}

pub fn instruments_reference(family: Option<&str>) -> String {
    let mut s = String::from("| Id | Name | Short | Family | Staves | Transposition | Aliases |\n|---|---|---|---|---|---|---|\n");
    for i in rastrum_core::usage::instruments_by_family() {
        let fam = format!("{:?}", i.family).to_lowercase();
        if family.map_or(false, |f| f != fam) {
            continue;
        }
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} |\n",
            i.id,
            i.name,
            i.short,
            fam,
            i.clefs.len(),
            crate::transposition_name(i.transposition),
            i.aliases.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ")
        ));
    }
    s
}

/// Every built-in tuning preset, by instrument.
pub fn tunings_reference() -> String {
    let mut s = String::from("| Instruments | Preset | Strings, lowest first |\n|---|---|---|\n");
    for (fam, name, strings) in rastrum_core::fretted::all_presets() {
        let users: Vec<String> = rastrum_core::instruments::INSTRUMENTS
            .iter()
            .filter(|i| rastrum_core::fretted::family_of(i.id) == Some(*fam))
            .map(|i| format!("`{}`", i.id))
            .collect();
        s.push_str(&format!("| {} | `{name}` | {strings} |\n", users.join(", ")));
    }
    s
}

/// The elements that set and show rules name: text elements, then the style
/// groups.
pub fn elements_reference() -> String {
    use rastrum_core::rules::ELEMENTS;
    let mut s = String::from("`#set text(…)` takes Typst's `text()` arguments. Every other text element takes the settings listed; its text is styled with a show-set rule, `#show element: set text(…)`, as in Typst. `#show element.where(field: value): …` selects by the fields listed, and by `text`, what the text says.\n\n| Element | What it is | Settings | Fields | Default rule |\n|---|---|---|---|---|\n");
    for e in rastrum_core::usage::elements().into_iter().filter(|e| e.is_text()) {
        let mut settings: Vec<String> = e.settings.iter().map(|(a, k)| format!("`{a}` (`{k}`)")).collect();
        if let Some(g) = e.group {
            settings.push(format!("the [`{g}`](../reference/style.md) settings"));
        }
        let defaults = if e.defaults.is_empty() { String::new() } else { format!("`#show {}: set text({})`", e.name, e.defaults) };
        let fields: Vec<String> = e.fields().filter(|f| f.name != "text").map(|f| format!("`{}`: {}", f.name, f.doc)).collect();
        s.push_str(&format!("| `{}` | {} | {} | {} | {} |\n", e.name, e.doc.replace('|', "\\|"), settings.join(", "), fields.join("<br>"), defaults));
    }
    let text_groups: Vec<&str> = ELEMENTS.iter().filter_map(|e| e.group).collect();
    let others: Vec<String> = rastrum_core::usage::style_docs().into_iter().map(|g| g.key).filter(|g| !text_groups.contains(g) && *g != "page").map(|g| format!("`{g}`")).collect();
    s.push_str(&format!("\nEngraved elements take the settings of their [style group](../reference/style.md): {}.\n\n", others.join(", ")));
    s.push_str("`page` takes `paper`, `width`, `height`, `flipped`, `margin`, `numbering` and the `page` style settings. `info` takes the header fields: ");
    s.push_str(&rastrum_core::rules::INFO_FIELDS.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "));
    s.push_str(".\n");
    s
}

pub fn papers_reference() -> String {
    let mut s = String::from("| Name | Width | Height |\n|---|---|---|\n");
    for (name, w, h) in rastrum_core::usage::papers() {
        s.push_str(&format!("| `{name}` | {w} mm | {h} mm |\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_blocks_and_placeholders() {
        let md = "# T\n\n```rastrum\n#part(flute)[ c4 d e f ]\n```\n\n{{#rastrum style-reference beams}}\n\n```toml\n```rastrum\n```\n";
        let out = process(md).unwrap();
        assert!(out.contains("<div class=\"rastrum-output\"><svg"));
        let page = process("```rastrum\n#set info(title: [T])\n#set page(paper: \"a4\")\n#part(flute)[ c4 ]\n```\n").unwrap();
        assert!(page.contains("rastrum-page") && page.contains("<code>a4</code> · 210 × 297 mm · 1 page"), "{page}");
        assert!(out.contains("`beams.thickness`"));
        assert!(out.contains("```toml\n```rastrum\n```"));
    }

    #[test]
    fn escaped_placeholders_stay_literal() {
        let out = process("`\\{{#rastrum papers}}` and {{#rastrum version}}\n").unwrap();
        assert!(out.starts_with("`{{#rastrum papers}}` and 0."), "{out}");
    }

    #[test]
    fn virtual_files_can_be_included() {
        let md = "```rastrum,file=horn.ras\nc4 d e f\n```\n\n```rastrum\n#part(horn)[ #include \"horn.ras\" ]\n```\n";
        let out = process(md).unwrap();
        assert!(out.contains("rastrum-file"));
        assert!(out.contains("<svg"));
    }

    #[test]
    fn failing_examples_must_fail() {
        assert!(process("```rastrum,fail\n#part(flute)[ c4 #bogus ]\n```\n").unwrap().contains("rastrum-diagnostics"));
        assert!(process("```rastrum\n#part(flute)[ c4 #bogus ]\n```\n").is_err());
    }

    /// The book's pages are Typst (built with shiroa), and engrave their
    /// examples through the Typst package; this checks the same examples
    /// here, so `cargo test` catches a broken one without building the book.
    /// `#example(fail: true, part: "horn", ```rastrum` reads as
    /// ```` ```rastrum,fail,part=horn ````.
    fn typst_page_as_markdown(typ: &str) -> String {
        let mut out = String::new();
        let mut in_example = false;
        for line in typ.lines() {
            let t = line.trim_start();
            // Examples whose source is a project in `examples/` are checked
            // by `the_large_project_engraves`.
            if t.starts_with("#example(source(") {
                continue;
            }
            if let Some(rest) = t.strip_prefix("#example(") {
                let (args, _) = rest.split_once("```rastrum").expect("an example's source is a ```rastrum block");
                let mut info = String::from("```rastrum");
                // The nested dictionary of `layout: (…)` becomes an inline table.
                let mut depth = 0;
                let args: String = args
                    .chars()
                    .map(|c| match (c, depth) {
                        ('(', d) => {
                            depth += 1;
                            if d == 0 { '{' } else { '[' }
                        }
                        (')', d) => {
                            depth -= 1;
                            if d == 1 { '}' } else { ']' }
                        }
                        (',', 1..) => ';',
                        (':', 1..) => '=',
                        _ => c,
                    })
                    .collect();
                for arg in args.split(',').map(str::trim).filter(|a| !a.is_empty()) {
                    let (k, v) = arg.split_once(':').expect("named argument");
                    let v = v.trim().trim_matches('"');
                    info.push(',');
                    info.push_str(&match (k.trim(), v) {
                        ("fail", "true") => "fail".to_string(),
                        ("hide-source", "true") => "hide-source".to_string(),
                        ("render", "false") => "no-render".to_string(),
                        ("page", "true") => "page".to_string(),
                        ("page", "false") => "snippet".to_string(),
                        (k, v) => format!("{k}={v}"),
                    });
                }
                out.push_str(&line[..line.len() - t.len()]);
                out.push_str(&info);
                out.push('\n');
                in_example = true;
            } else if in_example && t.starts_with("```)") {
                out.push_str(&line.replacen("```)", "```", 1));
                out.push('\n');
                in_example = false;
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    #[test]
    fn the_large_project_engraves() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/passacaglia");
        let main = std::fs::read_to_string(dir.join("score.ras")).unwrap();
        let loader = |p: &str| std::fs::read_to_string(dir.join(p)).map_err(|e| e.to_string());
        for part in [None, Some("horn1".to_string())] {
            let score = part.is_none();
            let options = rastrum_core::Options { part, ..Default::default() };
            let out = rastrum_core::engrave_project(&main, &loader, &options).unwrap();
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
            assert!(out.systems.len() > 1);
            assert_eq!(out.systems[1].divider.is_some(), score, "a large score has system dividers, a part has none");
        }
    }

    /// The book has its reference by topic: `docs/reference/topics.toml` puts
    /// each command, style group and element on one page.
    #[test]
    fn the_reference_has_everything() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let topics: toml::Table = std::fs::read_to_string(docs.join("reference/topics.toml")).unwrap().parse().unwrap();
        let book = std::fs::read_to_string(docs.join("book.typ")).unwrap();
        let mut found: [Vec<String>; 3] = Default::default();
        for category in topics["category"].as_array().unwrap() {
            for topic in category["topic"].as_array().unwrap() {
                let page = format!("reference/{}/{}.typ", category["key"].as_str().unwrap(), topic["key"].as_str().unwrap());
                assert!(docs.join(&page).is_file(), "docs/{page} is missing");
                assert!(book.contains(&format!("\"{page}\"")), "docs/book.typ does not list {page}");
                for (names, field) in found.iter_mut().zip(["commands", "groups", "elements"]) {
                    let listed = topic.get(field).and_then(|l| l.as_array()).into_iter().flatten();
                    names.extend(listed.map(|n| n.as_str().unwrap().to_string()));
                }
            }
        }
        let all: [Vec<&str>; 3] = [
            rastrum_core::usage::commands().iter().map(|c| c.name()).collect(),
            rastrum_core::usage::style_docs().iter().map(|g| g.key).collect(),
            rastrum_core::usage::elements().iter().map(|e| e.name).collect(),
        ];
        for (mut names, mut all) in found.into_iter().zip(all) {
            names.sort();
            all.sort();
            assert_eq!(names, all, "docs/reference/topics.toml must name each of these once");
        }
    }

    #[test]
    fn every_page_engraves() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let mut stack = vec![root.clone()];
        let mut pages = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if !path.ends_with("templates") && !path.ends_with("book") {
                        stack.push(path);
                    }
                } else if path.extension().is_some_and(|e| e == "typ") && !path.ends_with("book.typ") {
                    let md = typst_page_as_markdown(&std::fs::read_to_string(&path).unwrap());
                    if let Err(e) = process(&md) {
                        panic!("{}: {e}", path.display());
                    }
                    pages += 1;
                }
            }
        }
        assert!(pages > 50, "found {pages} pages under {}", root.display());
    }
}
