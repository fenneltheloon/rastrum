//! Typst WebAssembly plugin for Rastrum.
//!
//! Implements Typst's wasm-minimal-protocol directly (no extra dependencies):
//! every exported function receives the byte lengths of its arguments, copies
//! them out of the host with `wasm_minimal_protocol_write_args_to_buffer`, and
//! hands its result back with `wasm_minimal_protocol_send_result_to_host`.
//! A return value of 0 means success, 1 means the result is an error message.
//!
//! Exports:
//! - `render(src, opts, files, font, metadata)`: engrave; `files` is a JSON
//!   object mapping include paths (relative to the main file) to their text;
//!   `font` a SMuFL music font file and `metadata` its metadata JSON (both
//!   may be empty: Bravura, or no metadata).
//! - `texts(src, opts, files, font, metadata)`: the texts of that engraving
//!   whose size the engraver can only guess, as JSON. Engrave again with
//!   what Typst measures in the option `text-extents` (key to `[width, above,
//!   below]`, in staff spaces from the baseline), and the texts clear each
//!   other whatever their font, size or frame.
//! - `music_font(src, opts, files)`: the music font the score asks for, as
//!   JSON `{font, metadata}` (empty strings for Bravura).
//! - `missing(src, files)`: JSON list of included paths not in `files` yet.
//! - `check(src, files, opts)`: diagnostics as JSON.
//! - `diagnose(src, opts, files)`: engrave as `render` does and report the
//!   outcome as JSON `{ok, text}`: whether it engraved, and its errors or
//!   warnings drawn as the command line draws them (empty when there are
//!   none). For showing an example's diagnostics instead of failing.
//! - `musicxml(src, opts, files, font, metadata)`: the score as MusicXML:
//!   JSON `{files: [{movement, handle, title, xml}], diagnostics}`, a file for
//!   each movement. Takes `render`'s arguments.
//! - `midi(src, opts, files, font, metadata)`: the score as MIDI files: JSON
//!   `{files: [{movement, handle, title, bytes}], diagnostics}`, a file for
//!   each movement, `bytes` as numbers. Takes `render`'s arguments.
//! - `import_score(data)`: a MusicXML or MIDI file as Rastrum source: JSON
//!   `{source, notes}`
//! - `part_scores(src, files)`: JSON list of the labels of parts that get a part score.
//! - `movement_titles(src, files)`: JSON list of the movements' titles (`null` for none).
//! - `explain(code)`: the explanation of a diagnostic code as JSON
//!   (`{code, title, explanation}`), or every code with an empty argument.
//! - `instruments()`, `style_docs()`, `commands()`, `elements()`,
//!   `info_fields()`, `papers()`, `tunings()`, `version()`: the engraver's registries as JSON,
//!   for references such as the documentation's.
//!
//! The engraver's phases are memoized (see `rastrum_core::incremental`), and
//! the caches live as long as the plugin instance, which Typst keeps across
//! compilations: in a live preview (`typst watch`, tinymist), recompiling a
//! document after an edit reuses the unchanged parts of each score.
//!
//! The option `layout` is one of the layouts of a project's `rastrum.toml`, a
//! `[layouts.…]` table (see `rastrum_core::named_layout`).
//!
//! The option `typst` (`{version, names, scope, header}`) describes the Typst
//! the plugin runs in. With it, mistakes in the score's Typst code are errors
//! of the score too, reported where they are written (see `markup`).
//!
//! Errors come back drawn as rustc draws them (code, source line, marks,
//! help), so Typst shows them as they are.

use std::collections::HashMap;

mod markup;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "typst_env")]
extern "C" {
    fn wasm_minimal_protocol_send_result_to_host(ptr: *const u8, len: usize);
    fn wasm_minimal_protocol_write_args_to_buffer(ptr: *mut u8);
}

#[cfg(target_arch = "wasm32")]
fn args(lens: &[usize]) -> Vec<Vec<u8>> {
    let total: usize = lens.iter().sum();
    let mut buf = vec![0u8; total];
    unsafe { wasm_minimal_protocol_write_args_to_buffer(buf.as_mut_ptr()) };
    let mut out = Vec::with_capacity(lens.len());
    let mut off = 0;
    for &l in lens {
        out.push(buf[off..off + l].to_vec());
        off += l;
    }
    out
}

#[cfg(target_arch = "wasm32")]
fn reply(result: Result<Vec<u8>, String>) -> i32 {
    let (bytes, code) = match result {
        Ok(b) => (b, 0),
        Err(e) => (e.into_bytes(), 1),
    };
    unsafe { wasm_minimal_protocol_send_result_to_host(bytes.as_ptr(), bytes.len()) };
    code
}

fn utf8(b: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(b).map_err(|_| "rastrum: source is not valid UTF-8".to_string())
}

fn files_of(b: &[u8]) -> Result<HashMap<String, String>, String> {
    if b.is_empty() {
        return Ok(HashMap::new());
    }
    serde_json::from_slice(b).map_err(|e| format!("rastrum: invalid files map: {e}"))
}

/// The score's errors drawn as rustc draws them, for Typst to show
/// (`plugin errored with: …`). `name` is the main file's name.
fn format_errors(diags: &[rastrum_core::Diagnostic], name: &str, src: &str, files: &HashMap<String, String>) -> String {
    let files = rastrum_core::diagnostic::MapFiles { main_name: name, main: src, files };
    let drawn: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.render(&files, false)).collect();
    let n = drawn.len();
    format!("rastrum found {} in the score\n\n{}", if n == 1 { "an error".to_string() } else { format!("{n} errors") }, drawn.join("\n").trim_end())
}

/// The name shown for the main file: `name` in the options, else `score`.
fn main_name(opts: &serde_json::Value) -> String {
    opts.get("name").and_then(|n| n.as_str()).unwrap_or("score").to_string()
}

/// The engraver's options in the host's, with the project's layout that the
/// option `layout` holds (a `[layouts.…]` table of its `rastrum.toml`).
fn options(mut raw: serde_json::Value) -> Result<rastrum_core::Options, String> {
    let layout = raw.as_object_mut().and_then(|o| o.remove("layout"));
    let mut opts: rastrum_core::Options = if raw.is_null() { Default::default() } else { serde_json::from_value(raw).map_err(|e| format!("rastrum: invalid options: {e}"))? };
    if let Some(l) = layout.filter(|l| !l.is_null()) {
        let l: rastrum_core::named_layout::NamedLayout = serde_json::from_value(l).map_err(|e| format!("rastrum: invalid layout: {e}"))?;
        if let Some((_, problem)) = l.problem("layout") {
            return Err(format!("rastrum: invalid layout: {problem}"));
        }
        let l = match (&opts.part, l.per_player) {
            (Some(p), true) => l.for_player(p),
            (None, true) => return Err("rastrum: the layout has a part score for each player: say whose with `part`".into()),
            _ => l,
        };
        l.apply(&mut opts);
    }
    Ok(opts)
}

/// How many calls a cached result may go unused before it is dropped. Typst
/// keeps one plugin instance across compilations (and memoizes the calls
/// themselves), so the engraver's own caches (see
/// `rastrum_core::incremental`) carry over from one compilation to the next:
/// after an edit to one movement of a work, only that movement is laid out
/// again, and the `missing`, `render` and `check` calls for one score parse
/// it once.
const MAX_AGE: usize = 32;

/// Engrave `src` with JSON `opts`, the included `files` and a music font
/// (`font`, `metadata`; empty for Bravura); returns the engraving as JSON.
pub fn render_impl(src: &[u8], opts: &[u8], files: &[u8], font: &[u8], metadata: &[u8]) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&engrave(src, opts, files, font, metadata)?).map_err(|e| e.to_string())
}

/// The texts of the engraving [`render_impl`] returns for the same arguments
/// that Typst must measure, as JSON (see `rastrum_core::measure`); with
/// `"measure-all": true` in the options, every text whose width matters.
pub fn texts_impl(src: &[u8], opts: &[u8], files: &[u8], font: &[u8], metadata: &[u8]) -> Result<Vec<u8>, String> {
    let all = serde_json::from_slice::<serde_json::Value>(opts).is_ok_and(|o| o["measure-all"] == true);
    let outline = with_project(src, opts, files, font, metadata, |src, loader, opts, host| checked(rastrum_core::outline_project(src, loader, opts)?, src, loader, host))?;
    serde_json::to_vec(&rastrum_core::measure::text_requests(&outline, all)).map_err(|e| e.to_string())
}

/// The score as MusicXML, as JSON: `{files: [{movement, handle, title, xml}],
/// diagnostics}`. Takes the arguments of [`render_impl`].
pub fn musicxml_impl(src: &[u8], opts: &[u8], files: &[u8], font: &[u8], metadata: &[u8]) -> Result<Vec<u8>, String> {
    let export = with_project(src, opts, files, font, metadata, |src, loader, opts, _| rastrum_core::musicxml::export(src, loader, opts))?;
    serde_json::to_vec(&export).map_err(|e| e.to_string())
}

/// The score as MIDI files, as JSON: `{files: [{movement, handle, title,
/// bytes}], diagnostics}`. Takes the arguments of [`render_impl`].
pub fn midi_impl(src: &[u8], opts: &[u8], files: &[u8], font: &[u8], metadata: &[u8]) -> Result<Vec<u8>, String> {
    let export = with_project(src, opts, files, font, metadata, |src, loader, opts, _| rastrum_core::midi::export(src, loader, opts))?;
    serde_json::to_vec(&export).map_err(|e| e.to_string())
}

/// A file of another program, MusicXML or MIDI, as Rastrum source, as JSON:
/// `{source, notes}`.
pub fn import_score_impl(data: &[u8]) -> Result<Vec<u8>, String> {
    let midi = data.starts_with(b"MThd") || data.starts_with(b"RIFF");
    let i = if midi { rastrum_core::midi::import(data) } else { rastrum_core::musicxml::import(data) }.map_err(|e| format!("rastrum cannot import the file: {e}"))?;
    serde_json::to_vec(&serde_json::json!({ "source": i.source, "notes": i.notes })).map_err(|e| e.to_string())
}

fn engrave(src: &[u8], opts: &[u8], files: &[u8], font: &[u8], metadata: &[u8]) -> Result<rastrum_core::Output, String> {
    with_project(src, opts, files, font, metadata, engrave_checked)
}

/// Do something with a project the host describes, and draw its errors.
fn with_project<T>(
    src: &[u8],
    opts: &[u8],
    files: &[u8],
    font: &[u8],
    metadata: &[u8],
    run: impl Fn(&str, rastrum_core::source::Loader, &rastrum_core::Options, Option<&markup::Host>) -> Result<T, Vec<rastrum_core::Diagnostic>>,
) -> Result<T, String> {
    rastrum_core::incremental::evict(MAX_AGE);
    let src = utf8(src)?;
    let raw: serde_json::Value = if opts.is_empty() { serde_json::Value::Null } else { serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))? };
    let name = main_name(&raw);
    let host = markup::Host::of(&raw);
    let mut opts = options(raw)?;
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided (pass `loader: path => read(path)` to rastrum)"));
    if !font.is_empty() {
        // The axis values of a variable font come from the score's style.
        let req = rastrum_core::music_font_request(src, &loader, &opts);
        let variations = rastrum_core::glyphs::parse_variations(&req.variations).map_err(|e| format!("rastrum: music.variations: {e}"))?;
        let f = rastrum_core::glyphs::load_instance(font, (!metadata.is_empty()).then_some(metadata), &variations).map_err(|e| format!("rastrum: music font: {e}"))?;
        opts.music_font = Some(f.key.to_string());
    }
    run(src, &loader, &opts, host.as_ref()).map_err(|diags| format_errors(&diags, &name, src, &files))
}

/// Engrave a project, and check the Typst code that `host` will evaluate.
fn engrave_checked(src: &str, loader: rastrum_core::source::Loader, opts: &rastrum_core::Options, host: Option<&markup::Host>) -> Result<rastrum_core::Output, Vec<rastrum_core::Diagnostic>> {
    checked(rastrum_core::engrave_project(src, loader, opts)?, src, loader, host)
}

/// An engraving, or its outline, of a project, if the Typst code in it is right.
fn checked(out: rastrum_core::Output, src: &str, loader: rastrum_core::source::Loader, host: Option<&markup::Host>) -> Result<rastrum_core::Output, Vec<rastrum_core::Diagnostic>> {
    let mistakes = host.map(|h| markup::check(&rastrum_core::parse(src, loader).sources, h, Some(&out))).unwrap_or_default();
    if mistakes.is_empty() {
        Ok(out)
    } else {
        Err(mistakes)
    }
}

/// The music font the score asks for: `{"font": …, "metadata": …}`.
pub fn music_font_impl(src: &[u8], opts: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let opts: rastrum_core::Options = if opts.is_empty() { Default::default() } else { serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))? };
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    serde_json::to_vec(&rastrum_core::music_font_request(utf8(src)?, &loader, &opts)).map_err(|e| e.to_string())
}

pub fn missing_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    serde_json::to_vec(&rastrum_core::missing_includes(utf8(src)?, &files)).map_err(|e| e.to_string())
}

/// Every diagnostic of a score as JSON, those of its Typst code included if
/// the options describe the Typst it is for.
pub fn check_impl(src: &[u8], files: &[u8], opts: &[u8]) -> Result<Vec<u8>, String> {
    let src = utf8(src)?;
    let opts: serde_json::Value = if opts.is_empty() { serde_json::Value::Null } else { serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))? };
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    let mut diags = rastrum_core::check_project(src, &loader);
    if let Some(host) = markup::Host::of(&opts).filter(|_| !diags.iter().any(|d| d.is_error())) {
        diags.extend(markup::check(&rastrum_core::parse(src, &loader).sources, &host, None));
    }
    serde_json::to_vec(&diags).map_err(|e| e.to_string())
}

/// Engrave, then `{"ok": …, "text": …}`: whether the score engraved, and every
/// diagnostic drawn as the command line draws them, without colour.
pub fn diagnose_impl(src: &[u8], opts: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    rastrum_core::incremental::evict(MAX_AGE);
    let src = utf8(src)?;
    let raw: serde_json::Value = if opts.is_empty() { serde_json::Value::Null } else { serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))? };
    let name = main_name(&raw);
    let host = markup::Host::of(&raw);
    let opts = options(raw)?;
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    let (ok, diags) = match engrave_checked(src, &loader, &opts, host.as_ref()) {
        Ok(out) => (true, out.diagnostics),
        Err(d) => (false, d),
    };
    let shown = rastrum_core::diagnostic::MapFiles { main_name: &name, main: src, files: &files };
    let text = diags.iter().map(|d| d.render(&shown, false)).collect::<Vec<_>>().join("\n").trim_end().to_string();
    serde_json::to_vec(&serde_json::json!({ "ok": ok, "text": text })).map_err(|e| e.to_string())
}

pub fn part_scores_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    let src = utf8(src)?;
    match rastrum_core::part_score_labels(src, &loader) {
        Ok(labels) => serde_json::to_vec(&labels).map_err(|e| e.to_string()),
        Err(diags) => Err(format_errors(&diags, "score", src, &files)),
    }
}

pub fn movement_titles_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    let src = utf8(src)?;
    match rastrum_core::movement_titles(src, &loader) {
        Ok(titles) => serde_json::to_vec(&titles).map_err(|e| e.to_string()),
        Err(diags) => Err(format_errors(&diags, "score", src, &files)),
    }
}

pub fn explain_impl(code: &[u8]) -> Result<Vec<u8>, String> {
    let code = utf8(code)?;
    if code.trim().is_empty() {
        return serde_json::to_vec(rastrum_core::codes::CODES).map_err(|e| e.to_string());
    }
    let c = rastrum_core::codes::explain(code).ok_or_else(|| format!("rastrum: no diagnostic has the code `{code}`"))?;
    serde_json::to_vec(c).map_err(|e| e.to_string())
}

pub fn instruments_impl() -> Result<Vec<u8>, String> {
    let list: Vec<serde_json::Value> = rastrum_core::usage::instruments_by_family()
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id,
                "aliases": i.aliases,
                "name": i.name,
                "short": i.short,
                "tradition": i.tradition,
                "family": format!("{:?}", i.family),
                "staves": i.clefs.len(),
                "clefs": i.clefs.iter().map(|c| c.name()).collect::<Vec<_>>(),
                "other-clefs": i.other_clefs().iter().map(|c| c.name()).collect::<Vec<_>>(),
                "octave-lines": i.octave_lines(),
                "transposing": i.transposing(),
                "transposition": rastrum_core::instruments::transposition_name(i.transposition),
            })
        })
        .collect();
    serde_json::to_vec(&list).map_err(|e| e.to_string())
}

pub fn style_docs_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(&rastrum_core::usage::style_docs()).map_err(|e| e.to_string())
}

pub fn elements_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(&rastrum_core::usage::elements()).map_err(|e| e.to_string())
}

pub fn commands_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(&rastrum_core::usage::commands()).map_err(|e| e.to_string())
}

/// The header fields `#set info(…)` takes, as a JSON list of names.
pub fn info_fields_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(rastrum_core::rules::INFO_FIELDS).map_err(|e| e.to_string())
}

/// Every paper size by name: `[{name, width, height}]`, in mm, portrait.
pub fn papers_impl() -> Result<Vec<u8>, String> {
    let list: Vec<serde_json::Value> = rastrum_core::usage::papers().iter().map(|(name, w, h)| serde_json::json!({ "name": name, "width": w, "height": h })).collect();
    serde_json::to_vec(&list).map_err(|e| e.to_string())
}

/// Every built-in tuning preset: `[{family, name, strings, instruments, bowed}]`,
/// the strings lowest first and the ids of the instruments that use it.
pub fn tunings_impl() -> Result<Vec<u8>, String> {
    let list: Vec<serde_json::Value> = rastrum_core::fretted::all_presets()
        .iter()
        .map(|(fam, name, strings)| {
            let users: Vec<&str> = rastrum_core::instruments::INSTRUMENTS.iter().filter(|i| rastrum_core::fretted::family_of(i.id) == Some(*fam)).map(|i| i.id).collect();
            serde_json::json!({ "family": fam, "name": name, "strings": strings, "instruments": users, "bowed": rastrum_core::fretted::is_bowed(fam) })
        })
        .collect();
    serde_json::to_vec(&list).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn render(src_len: usize, opts_len: usize, files_len: usize, font_len: usize, metadata_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len, font_len, metadata_len]);
    reply(render_impl(&a[0], &a[1], &a[2], &a[3], &a[4]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn musicxml(src_len: usize, opts_len: usize, files_len: usize, font_len: usize, metadata_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len, font_len, metadata_len]);
    reply(musicxml_impl(&a[0], &a[1], &a[2], &a[3], &a[4]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn midi(src_len: usize, opts_len: usize, files_len: usize, font_len: usize, metadata_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len, font_len, metadata_len]);
    reply(midi_impl(&a[0], &a[1], &a[2], &a[3], &a[4]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn import_score(data_len: usize) -> i32 {
    let a = args(&[data_len]);
    reply(import_score_impl(&a[0]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn texts(src_len: usize, opts_len: usize, files_len: usize, font_len: usize, metadata_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len, font_len, metadata_len]);
    reply(texts_impl(&a[0], &a[1], &a[2], &a[3], &a[4]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn music_font(src_len: usize, opts_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len]);
    reply(music_font_impl(&a[0], &a[1], &a[2]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn missing(src_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, files_len]);
    reply(missing_impl(&a[0], &a[1]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn check(src_len: usize, files_len: usize, opts_len: usize) -> i32 {
    let a = args(&[src_len, files_len, opts_len]);
    reply(check_impl(&a[0], &a[1], &a[2]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn diagnose(src_len: usize, opts_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len]);
    reply(diagnose_impl(&a[0], &a[1], &a[2]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn part_scores(src_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, files_len]);
    reply(part_scores_impl(&a[0], &a[1]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn movement_titles(src_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, files_len]);
    reply(movement_titles_impl(&a[0], &a[1]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn explain(code_len: usize) -> i32 {
    let a = args(&[code_len]);
    reply(explain_impl(&a[0]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn instruments() -> i32 {
    reply(instruments_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn style_docs() -> i32 {
    reply(style_docs_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn commands() -> i32 {
    reply(commands_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn elements() -> i32 {
    reply(elements_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn info_fields() -> i32 {
    reply(info_fields_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn papers() -> i32 {
    reply(papers_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn tunings() -> i32 {
    reply(tunings_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn version() -> i32 {
    reply(Ok(env!("CARGO_PKG_VERSION").as_bytes().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_drawn_with_the_source() {
        let e = render_impl(b"#part(violin)[ c4 #stacato d ]", br#"{"name": "song.ras"}"#, b"", b"", b"").unwrap_err();
        assert!(e.contains("error[E0006]: unknown command or variable `#stacato`"), "{e}");
        assert!(e.contains(" --> song.ras:1:19"), "{e}");
        assert!(e.contains("1 | #part(violin)[ c4 #staccato d ]"), "{e}");
        assert!(explain_impl(b"E0006").unwrap().starts_with(br#"{"code":"E0006""#));
    }

    #[test]
    fn diagnose_reports_instead_of_failing() {
        let bad: serde_json::Value = serde_json::from_slice(&diagnose_impl(b"#part(violin)[ c4 #stacato d ]", br#"{"name": "score.ras"}"#, b"").unwrap()).unwrap();
        assert_eq!(bad["ok"], false);
        assert!(bad["text"].as_str().unwrap().contains("error[E0006]"), "{bad}");
        let good: serde_json::Value = serde_json::from_slice(&diagnose_impl(b"#part(violin)[ c4 d e f ]", b"", b"").unwrap()).unwrap();
        assert_eq!(good, serde_json::json!({ "ok": true, "text": "" }));
    }

    #[test]
    fn a_document_brings_its_own_fonts() {
        let text = |src: &str, opts: &str| {
            let out: serde_json::Value = serde_json::from_slice(&render_impl(src.as_bytes(), opts.as_bytes(), b"", b"", b"").unwrap()).unwrap();
            let t = &out["style"]["text"];
            (t["font"].as_str().unwrap().to_string(), t["tab-font"].as_str().unwrap().to_string())
        };
        let is = |a: &str, b: &str| (a.to_string(), b.to_string());
        let src = "#part(violin)[ c4 d e f ]";
        assert_eq!(text(src, ""), is("Noto Serif", "Noto Sans"));
        assert_eq!(text(src, r#"{"document-fonts": true}"#), is("", ""));
        // What the score or the host sets still counts, the default font included.
        let set = format!("#set text(font: \"Noto Serif\")\n{src}");
        assert_eq!(text(&set, r#"{"document-fonts": true}"#), is("Noto Serif", ""));
        assert_eq!(text(src, r#"{"document-fonts": true, "style": {"text.tab-font": "Inter"}}"#), is("", "Inter"));
        // No estimate holds in a font the engraver does not know, for the
        // text or the instrument's name.
        let asked = |opts: &str| serde_json::from_slice::<serde_json::Value>(&texts_impl(b"#part(violin)[ c4^\"dolce\" d e f ]", opts.as_bytes(), b"", b"", b"").unwrap()).unwrap()["texts"].as_array().unwrap().len();
        assert_eq!((asked(""), asked(r#"{"document-fonts": true}"#)), (0, 2));
    }

    #[test]
    fn scores_are_written_as_musicxml() {
        let src = b"#movement(title: \"Allegro\")[ #part(violin)[ c4 d e f ] ] #movement(b)[ #part(violin)[ g1 ] ]";
        let out: serde_json::Value = serde_json::from_slice(&musicxml_impl(src, b"", b"", b"", b"").unwrap()).unwrap();
        assert_eq!(out["files"].as_array().unwrap().len(), 2);
        assert_eq!(out["files"][0]["title"], "Allegro");
        assert_eq!(out["files"][1]["handle"], "b");
        assert!(out["files"][1]["xml"].as_str().unwrap().contains("<step>G</step>"));
        let e = musicxml_impl(b"#part(violin)[ c4 #stacato d ]", b"", b"", b"", b"").unwrap_err();
        assert!(e.contains("error[E0006]"), "{e}");
    }

    #[test]
    fn files_of_other_programs_are_read() {
        let of = |data: &[u8]| -> serde_json::Value { serde_json::from_slice(&import_score_impl(data).unwrap()).unwrap() };
        let src = b"#part(violin)[ c4 d e f ]";
        let xml: serde_json::Value = serde_json::from_slice(&musicxml_impl(src, b"", b"", b"", b"").unwrap()).unwrap();
        let midi: serde_json::Value = serde_json::from_slice(&midi_impl(src, b"", b"", b"", b"").unwrap()).unwrap();
        let bytes: Vec<u8> = serde_json::from_value(midi["files"][0]["bytes"].clone()).unwrap();
        for data in [xml["files"][0]["xml"].as_str().unwrap().as_bytes(), &bytes] {
            assert!(of(data)["source"].as_str().unwrap().contains("  c4 d e f |"));
        }
        assert!(import_score_impl(b"no music").unwrap_err().starts_with("rastrum cannot import the file: "));
    }

    #[test]
    fn scores_are_written_as_midi() {
        let out: serde_json::Value = serde_json::from_slice(&midi_impl(b"#part(violin)[ c4 d e f ]", b"", b"", b"", b"").unwrap()).unwrap();
        let bytes: Vec<u8> = serde_json::from_value(out["files"][0]["bytes"].clone()).unwrap();
        assert!(bytes.starts_with(b"MThd"));
    }

    #[test]
    fn texts_are_measured_and_laid_out_again() {
        let src = b"#part(violin)[ b4^#markup[#wide] b^\"x\" b b ]";
        let json = |b: Vec<u8>| serde_json::from_slice::<serde_json::Value>(&b).unwrap();
        let ask = json(texts_impl(src, b"", b"", b"", b"").unwrap());
        assert_eq!(ask["texts"].as_array().unwrap().len(), 1, "{ask}");
        let all = json(texts_impl(src, br#"{"measure-all": true}"#, b"", b"", b"").unwrap());
        // (The instrument's name too.)
        assert_eq!(all["texts"].as_array().unwrap().len(), 3, "{all}");
        let opts = serde_json::json!({ "text-extents": { ask["texts"][0]["key"].as_str().unwrap(): [30.0, 1.0, 0.3] } }).to_string();
        let raised = |opts: &[u8]| {
            let out = json(render_impl(src, opts, b"", b"", b"").unwrap());
            let y = |t: &str| out["systems"][0]["texts"].as_array().unwrap().iter().find(|x| x["text"] == t).unwrap()["y"].as_f64().unwrap();
            y("#wide") - y("x") > 1.0
        };
        assert!(!raised(b"") && raised(opts.as_bytes()));
    }

    #[test]
    fn registries_for_references() {
        assert!(String::from_utf8(info_fields_impl().unwrap()).unwrap().contains("\"composer\""));
        let papers: serde_json::Value = serde_json::from_slice(&papers_impl().unwrap()).unwrap();
        assert!(papers.as_array().unwrap().iter().any(|p| p["name"] == "a4" && p["width"] == 210.0));
        let tunings: serde_json::Value = serde_json::from_slice(&tunings_impl().unwrap()).unwrap();
        assert!(tunings.as_array().unwrap().iter().any(|t| t["name"] == "viennese" && t["bowed"] == true));
        assert!(tunings.as_array().unwrap().iter().any(|t| t["instruments"].as_array().unwrap().iter().any(|i| i == "guitar")));
        let insts: serde_json::Value = serde_json::from_slice(&instruments_impl().unwrap()).unwrap();
        assert!(insts.as_array().unwrap().iter().any(|i| i["id"] == "clarinet" && i["transposition"] == "− M2"), "{insts}");
    }

    #[test]
    fn music_font_from_bytes() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bravura");
        let font = std::fs::read(dir.join("Bravura.otf")).unwrap();
        let meta = std::fs::read(dir.join("bravura_metadata.json")).unwrap();
        let src = b"#set music(font: \"Bravura.otf\")\n#part(violin)[ c4 d e f ]";
        assert_eq!(music_font_impl(src, b"", b"").unwrap(), br#"{"font":"Bravura.otf","metadata":"","variations":[]}"#);
        let out: serde_json::Value = serde_json::from_slice(&render_impl(src, b"", b"", &font, &meta).unwrap()).unwrap();
        assert!(out["diagnostics"].as_array().unwrap().is_empty(), "{}", out["diagnostics"]);
        // Asked for but not given: a warning, drawn in Bravura.
        let out: serde_json::Value = serde_json::from_slice(&render_impl(src, b"", b"", b"", b"").unwrap()).unwrap();
        assert!(out["diagnostics"].to_string().contains("W0016"));
        assert!(render_impl(src, b"", b"", b"junk", b"").unwrap_err().contains("music font"));
    }
}
