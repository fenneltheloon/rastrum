//! Dev helper: engrave a file and write an HTML preview with embedded text.
//! cargo run -p rastrum-core --example dump -- file.ras out.html [width]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = std::fs::read_to_string(&args[1]).unwrap();
    let mut opts = rastrum_core::Options::default();
    opts.embed_text = true;
    if let Some(w) = args.get(3) { opts.width = Some(w.parse().unwrap()); }
    match rastrum_core::engrave(&src, &opts) {
        Ok(out) => {
            for d in &out.diagnostics { eprintln!("{d}"); }
            let mut html = String::from("<html><body style='background:#fff'>");
            for s in &out.systems {
                html.push_str(&s.svg.replacen("<svg ", "<svg style='width:1000px;height:auto;display:block;margin-bottom:20px' ", 1));
            }
            html.push_str("</body></html>");
            std::fs::write(&args[2], html).unwrap();
        }
        Err(d) => { for d in d { eprintln!("{d}"); } std::process::exit(1); }
    }
}
