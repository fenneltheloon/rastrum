//! The time. A browser has a clock, but WebAssembly there cannot read it by
//! itself: the page's program (`rastrum-web`) says how.

use std::time::Duration;

/// How to read the clock: milliseconds since 1970.
#[cfg(target_family = "wasm")]
pub static HOST: std::sync::OnceLock<fn() -> f64> = std::sync::OnceLock::new();

/// The time since 1970.
#[cfg(target_family = "wasm")]
pub fn now() -> Duration {
    Duration::from_secs_f64(HOST.get().map_or(0.0, |now| now()).max(0.0) / 1000.0)
}

/// The time since 1970.
#[cfg(not(target_family = "wasm"))]
pub fn now() -> Duration {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
}
