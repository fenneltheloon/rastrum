//! Typst WebAssembly plugin for Rastrum.
//!
//! Implements Typst's wasm-minimal-protocol directly (no extra dependencies):
//! every exported function receives the byte lengths of its arguments, copies
//! them out of the host with `wasm_minimal_protocol_write_args_to_buffer`, and
//! hands its result back with `wasm_minimal_protocol_send_result_to_host`.
//! A return value of 0 means success, 1 means the result is an error message.
//!
//! Exports:
//! - `render(src, opts, files)`: engrave; `files` is a JSON object mapping
//!   include paths (relative to the main file) to their text.
//! - `missing(src, files)`: JSON list of included paths not in `files` yet.
//! - `check(src, files)`: diagnostics as JSON.
//! - `part_scores(src, files)`: JSON list of the labels of parts that get a part score.
//! - `movement_titles(src, files)`: JSON list of the movements' titles (`null` for none).
//! - `instruments()`, `style_docs()`, `commands()`, `version()`.

use std::collections::HashMap;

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

fn format_errors(diags: &[rastrum_core::Diagnostic]) -> String {
    let msgs: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.to_string()).collect();
    format!("rastrum: {}", msgs.join("\n"))
}

/// Engrave `src` with JSON `opts` and the included `files`; returns the engraving as JSON.
pub fn render_impl(src: &[u8], opts: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let src = utf8(src)?;
    let opts: rastrum_core::Options = if opts.is_empty() {
        Default::default()
    } else {
        serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))?
    };
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided (pass `loader: path => read(path)` to rastrum)"));
    match rastrum_core::engrave_project(src, &loader, &opts) {
        Ok(out) => serde_json::to_vec(&out).map_err(|e| e.to_string()),
        Err(diags) => Err(format_errors(&diags)),
    }
}

pub fn missing_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    serde_json::to_vec(&rastrum_core::missing_includes(utf8(src)?, &files)).map_err(|e| e.to_string())
}

pub fn check_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    serde_json::to_vec(&rastrum_core::check_project(utf8(src)?, &loader)).map_err(|e| e.to_string())
}

pub fn part_scores_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    match rastrum_core::part_score_labels(utf8(src)?, &loader) {
        Ok(labels) => serde_json::to_vec(&labels).map_err(|e| e.to_string()),
        Err(diags) => Err(format_errors(&diags)),
    }
}

pub fn movement_titles_impl(src: &[u8], files: &[u8]) -> Result<Vec<u8>, String> {
    let files = files_of(files)?;
    let loader = |p: &str| files.get(p).cloned().ok_or_else(|| format!("file `{p}` was not provided"));
    match rastrum_core::movement_titles(utf8(src)?, &loader) {
        Ok(titles) => serde_json::to_vec(&titles).map_err(|e| e.to_string()),
        Err(diags) => Err(format_errors(&diags)),
    }
}

pub fn instruments_impl() -> Result<Vec<u8>, String> {
    let list: Vec<serde_json::Value> = rastrum_core::instruments::INSTRUMENTS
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
                "transposing": i.transposing(),
            })
        })
        .collect();
    serde_json::to_vec(&list).map_err(|e| e.to_string())
}

pub fn style_docs_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(&rastrum_core::Style::docs()).map_err(|e| e.to_string())
}

pub fn commands_impl() -> Result<Vec<u8>, String> {
    serde_json::to_vec(rastrum_core::commands::COMMANDS).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn render(src_len: usize, opts_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, opts_len, files_len]);
    reply(render_impl(&a[0], &a[1], &a[2]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn missing(src_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, files_len]);
    reply(missing_impl(&a[0], &a[1]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn check(src_len: usize, files_len: usize) -> i32 {
    let a = args(&[src_len, files_len]);
    reply(check_impl(&a[0], &a[1]))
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
pub extern "C" fn version() -> i32 {
    reply(Ok(env!("CARGO_PKG_VERSION").as_bytes().to_vec()))
}
