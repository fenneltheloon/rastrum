//! What every rastrum binary carries, whichever Typst it typesets with: the
//! Rastrum Typst package and the bundled text fonts.

/// The Typst package (`typst/rastrum`), embedded at build time. build.rs
/// says where it is: the repository's copy, or the one in `bundled/` in the
/// package published to crates.io.
pub const PKG_LIB: &str = include_str!(concat!(env!("RASTRUM_TYPST_PACKAGE_DIR"), "/lib.typ"));
pub const PKG_TOML: &str = include_str!(concat!(env!("RASTRUM_TYPST_PACKAGE_DIR"), "/typst.toml"));
// (Statics: a constant this large would be in the binary once for every use.)
#[cfg(not(target_family = "wasm"))]
pub static PKG_WASM: &[u8] = include_bytes!(concat!(env!("RASTRUM_TYPST_PACKAGE_DIR"), "/rastrum.wasm"));
/// Left out in a browser, where it would double what is downloaded: only a
/// score that engraves another one in its Typst code needs it.
#[cfg(target_family = "wasm")]
pub static PKG_WASM: &[u8] = b"";
pub const PKG_SYNTAX: &[u8] = include_bytes!(concat!(env!("RASTRUM_TYPST_PACKAGE_DIR"), "/rastrum.sublime-syntax"));

/// The package's version, from its typst.toml, as Typst documents import it
/// (`@local/rastrum:<version>`).
pub const PKG_VERSION: &str = env!("RASTRUM_TYPST_PACKAGE_VERSION");

/// The text fonts Rastrum ships, embedded so scores look the same
/// everywhere: Noto Serif (all score text, titles included) and Noto Sans
/// (tablature), upright and italic, and Noto Music, the fallback for the
/// music symbols of Unicode (♩ ♪ ♭ ♮ ♯, 𝄞 and the rest of the Musical
/// Symbols block) in text. Serif and Sans are
/// variable fonts, so every weight from 100 to 900 and every width from
/// 62.5% to 100% is available (`#set text(weight: 300, stretch: 87.5%)`).
/// Last, the fonts Typst sets code and equations in unless told otherwise.
/// See `assets/fonts/README.md`.
///
/// The files are stored compressed with zstd (see build.rs), which halves
/// what they add to the binary, and unpacked once, on first use.
macro_rules! noto {
    ($($file:literal),* $(,)?) => {
        [$((concat!($file), include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".zst")) as &[u8])),*]
    };
}

/// The bundled fonts: file name and compressed data.
pub static FONTS: [(&str, &[u8]); 8] = noto![
    "NotoSerif[wdth,wght].ttf", "NotoSerif-Italic[wdth,wght].ttf",
    "NotoSans[wdth,wght].ttf", "NotoSans-Italic[wdth,wght].ttf",
    "NotoMusic-Regular.ttf",
    "DejaVuSansMono.ttf", "DejaVuSansMono-Bold.ttf", "NewCMMath-Book.otf",
];

/// A bundled font file, unpacked.
pub fn unpack(packed: &[u8]) -> Vec<u8> {
    zstd::stream::decode_all(packed).expect("bundled fonts are valid zstd")
}
