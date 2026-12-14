//! Dev helper: time a cold compile and recompiles after edits.
//! cargo run --release -p rastrum-core --example phases -- file.ras
use std::time::Instant;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let src = std::fs::read_to_string(&path).unwrap();
    let opts = rastrum_core::Options::default();
    let t = Instant::now();
    let model = |s: &str| { let (doc, mut d, so) = rastrum_core::parser::parse_project(s, &rastrum_core::source::no_loader); let st = rastrum_core::resolve_style(&doc, &so, &opts, &mut d); rastrum_core::model::build(&so, &doc, &opts, &st, &mut d) };
    let score = model(&src);
    eprintln!("parse+model {:?}", t.elapsed());
    let t = Instant::now();
    let h = rastrum_core::incremental::hash128(&score);
    eprintln!("content hash of the score {:?} ({h:x})", t.elapsed());
    let t = Instant::now();
    rastrum_core::engrave(&src, &opts).unwrap();
    eprintln!("cold {:?}", t.elapsed());
    let t = Instant::now();
    rastrum_core::engrave(&src, &opts).unwrap();
    eprintln!("unchanged {:?}", t.elapsed());
    let edited = format!("// edit\n{src}");
    let t = Instant::now();
    rastrum_core::engrave(&edited, &opts).unwrap();
    eprintln!("comment added {:?}", t.elapsed());
    let i = src.rfind("c1").unwrap();
    let edited = format!("{}d1{}", &src[..i], &src[i + 2..]);
    let t = Instant::now();
    rastrum_core::engrave(&edited, &opts).unwrap();
    eprintln!("note changed {:?}", t.elapsed());
}
