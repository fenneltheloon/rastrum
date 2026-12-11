//! Typst WebAssembly plugin for Rastrum.
//!
//! Implements Typst's wasm-minimal-protocol directly (no extra dependencies):
//! every exported function receives the byte lengths of its arguments, copies
//! them out of the host with `wasm_minimal_protocol_write_args_to_buffer`, and
//! hands its result back with `wasm_minimal_protocol_send_result_to_host`.
//! A return value of 0 means success, 1 means the result is an error message.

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

/// Engrave `src` with JSON `opts`; returns the engraving as JSON.
pub fn render_impl(src: &[u8], opts: &[u8]) -> Result<Vec<u8>, String> {
    let src = std::str::from_utf8(src).map_err(|_| "rastrum: source is not valid UTF-8".to_string())?;
    let opts: rastrum_core::Options = if opts.is_empty() {
        Default::default()
    } else {
        serde_json::from_slice(opts).map_err(|e| format!("rastrum: invalid options: {e}"))?
    };
    match rastrum_core::engrave(src, &opts) {
        Ok(out) => serde_json::to_vec(&out).map_err(|e| e.to_string()),
        Err(diags) => {
            let msgs: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.to_string()).collect();
            Err(format!("rastrum: {}", msgs.join("\n")))
        }
    }
}

pub fn check_impl(src: &[u8]) -> Result<Vec<u8>, String> {
    let src = std::str::from_utf8(src).map_err(|_| "rastrum: source is not valid UTF-8".to_string())?;
    serde_json::to_vec(&rastrum_core::check(src)).map_err(|e| e.to_string())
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

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn render(src_len: usize, opts_len: usize) -> i32 {
    let a = args(&[src_len, opts_len]);
    reply(render_impl(&a[0], &a[1]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn check(src_len: usize) -> i32 {
    let a = args(&[src_len]);
    reply(check_impl(&a[0]))
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn instruments() -> i32 {
    reply(instruments_impl())
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn version() -> i32 {
    reply(Ok(env!("CARGO_PKG_VERSION").as_bytes().to_vec()))
}
