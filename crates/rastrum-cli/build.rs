//! Compresses the bundled text fonts (`assets/fonts`) with zstd into
//! `OUT_DIR`, so the binary carries about half their size. `world.rs`
//! embeds the compressed files and unpacks them on first use.

use std::path::PathBuf;

/// The bundled fonts, relative to `assets/fonts`. `world.rs` lists the same.
const FONTS: &[&str] = &[
    "noto-serif/NotoSerif[wdth,wght].ttf",
    "noto-serif/NotoSerif-Italic[wdth,wght].ttf",
    "noto-serif-display/NotoSerifDisplay[wdth,wght].ttf",
    "noto-serif-display/NotoSerifDisplay-Italic[wdth,wght].ttf",
    "noto-sans/NotoSans[wdth,wght].ttf",
    "noto-sans/NotoSans-Italic[wdth,wght].ttf",
    "noto-sans-display/NotoSansDisplay[wdth,wght].ttf",
    "noto-sans-display/NotoSansDisplay-Italic[wdth,wght].ttf",
];

fn main() {
    let assets = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/fonts");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build.rs");
    // Release builds compress harder; debug builds stay quick to build.
    let level = if std::env::var("PROFILE").as_deref() == Ok("release") { 22 } else { 3 };
    for f in FONTS {
        let src = assets.join(f);
        println!("cargo:rerun-if-changed={}", src.display());
        let data = std::fs::read(&src).unwrap_or_else(|e| panic!("read {}: {e}", src.display()));
        let packed = zstd::bulk::compress(&data, level).expect("compress font");
        let name = std::path::Path::new(f).file_name().unwrap().to_string_lossy().to_string();
        std::fs::write(out.join(format!("{name}.zst")), packed).unwrap();
    }
}
