//! How JavaScript calls the engine (`website/sketch/worker.js`), without a
//! generator for the glue: the page asks for room with `room`, writes a
//! request there and calls `ask`, which returns where the answer is: the
//! length of the JSON and of the bytes, four bytes each, then both. It stays
//! there until the next call.

use std::cell::RefCell;

#[link(wasm_import_module = "page")]
extern "C" {
    /// Milliseconds since 1970.
    fn now() -> f64;
    /// The message of a panic, right before the engine stops for good.
    fn panicked(message: *const u8, len: usize);
}

thread_local! {
    static REQUEST: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
}

/// Call once, first.
#[no_mangle]
pub extern "C" fn start() {
    std::panic::set_hook(Box::new(|info| {
        let message = info.to_string();
        unsafe { panicked(message.as_ptr(), message.len()) }
    }));
    rastrum_cli::session::set_clock(|| unsafe { now() });
    rastrum_cli::session::init();
}

/// Room for a request of `len` bytes.
#[no_mangle]
pub extern "C" fn room(len: usize) -> *mut u8 {
    REQUEST.with_borrow_mut(|r| {
        *r = vec![0; len];
        r.as_mut_ptr()
    })
}

/// Answer the request.
#[no_mangle]
pub extern "C" fn ask() -> *const u8 {
    let request = REQUEST.take();
    let (value, bytes) = match serde_json::from_slice(&request) {
        Ok(r) => crate::answer(r),
        Err(e) => (serde_json::json!({ "error": e.to_string() }), vec![]),
    };
    let text = value.to_string();
    let mut out = Vec::with_capacity(8 + text.len() + bytes.len());
    out.extend((text.len() as u32).to_le_bytes());
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(text.as_bytes());
    out.extend(bytes);
    ANSWER.with_borrow_mut(|a| {
        *a = out;
        a.as_ptr()
    })
}
