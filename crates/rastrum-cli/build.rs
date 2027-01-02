//! Compresses the bundled text fonts (`assets/fonts`) with zstd into
//! `OUT_DIR`, so the binary carries about half their size. `world.rs`
//! embeds the compressed files and unpacks them on first use.

use std::path::PathBuf;

/// The bundled fonts, relative to `assets/fonts`. `bundle.rs` lists the same.
const FONTS: &[&str] = &[
    "noto-serif/NotoSerif[wdth,wght].ttf",
    "noto-serif/NotoSerif-Italic[wdth,wght].ttf",
    "noto-sans/NotoSans[wdth,wght].ttf",
    "noto-sans/NotoSans-Italic[wdth,wght].ttf",
    "noto-music/NotoMusic-Regular.ttf",
];

/// Typst's own fonts for code and equations, which the `typst-assets` crate
/// brings: PostScript names and the files they become.
const TYPST_FONTS: &[(&str, &str)] =
    &[("DejaVuSansMono", "DejaVuSansMono.ttf"), ("DejaVuSansMono-Bold", "DejaVuSansMono-Bold.ttf"), ("NewCMMath-Book", "NewCMMath-Book.otf")];

fn postscript_name(font: &[u8]) -> Option<String> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    face.names().into_iter().filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME).find_map(|n| n.to_string())
}

/// The first of `candidates` that holds `file`: the repository's copy
/// (`../../assets/...`, `../../typst/...`), or, in the package published to
/// crates.io, the copy that scripts/stage-crates.sh puts in `bundled/`.
fn find(candidates: &[PathBuf], file: &str) -> PathBuf {
    candidates
        .iter()
        .find(|p| p.join(file).is_file())
        .unwrap_or_else(|| panic!("{file} not found in any of {candidates:?}"))
        .clone()
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = find(&[manifest.join("../../assets/fonts"), manifest.join("bundled/fonts")], FONTS[0]);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build.rs");

    // The Typst package, which `bundle.rs` embeds from this directory.
    let pkg = find(&[manifest.join("../../typst/rastrum"), manifest.join("bundled/typst-package")], "lib.typ");
    for f in ["lib.typ", "typst.toml", "rastrum.wasm", "rastrum.sublime-syntax"] {
        println!("cargo:rerun-if-changed={}", pkg.join(f).display());
    }
    println!("cargo:rustc-env=RASTRUM_TYPST_PACKAGE_DIR={}", pkg.display());
    // The version documents import it by.
    let toml = std::fs::read_to_string(pkg.join("typst.toml")).expect("read typst.toml");
    let version = toml.lines().find(|l| l.starts_with("version")).and_then(|l| l.split('"').nth(1)).expect("typst.toml has a version");
    println!("cargo:rustc-env=RASTRUM_TYPST_PACKAGE_VERSION={version}");
    // Release builds compress harder; debug builds stay quick to build.
    let level = if std::env::var("PROFILE").as_deref() == Ok("release") { 22 } else { 3 };
    let pack = |data: &[u8], name: &str| {
        let packed = zstd::bulk::compress(data, level).expect("compress font");
        std::fs::write(out.join(format!("{name}.zst")), packed).unwrap();
    };
    for f in FONTS {
        let src = assets.join(f);
        println!("cargo:rerun-if-changed={}", src.display());
        let data = std::fs::read(&src).unwrap_or_else(|e| panic!("read {}: {e}", src.display()));
        pack(&data, std::path::Path::new(f).file_name().unwrap().to_str().unwrap());
    }
    for (name, file) in TYPST_FONTS {
        let data = typst_assets::fonts().find(|d| postscript_name(d).as_deref() == Some(name)).unwrap_or_else(|| panic!("typst-assets has no {name}"));
        pack(data, file);
    }
}
