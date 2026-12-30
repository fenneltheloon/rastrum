//! `rastrum import`: files of other music programs as Rastrum source.

use std::path::{Path, PathBuf};

use rastrum_core::write::Imported;

use crate::Args;

/// The files that can be imported, by their extensions.
pub const EXTENSIONS: &[&str] = &["musicxml", "xml", "mxl", "mid", "midi"];

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Read a file as Rastrum source.
pub fn read(path: &Path) -> Result<Imported, String> {
    let data = || std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()));
    let imported = match extension(path).as_str() {
        "musicxml" | "xml" | "mxl" => rastrum_core::musicxml::import(&data()?),
        "mid" | "midi" => rastrum_core::midi::import(&data()?),
        _ => return Err(format!("cannot import {}: the files it reads end in {}", path.display(), EXTENSIONS.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", "))),
    };
    imported.map_err(|e| format!("cannot import {}: {e}", path.display()))
}

/// Import a file into a new score beside it, whose name is free.
pub fn beside(path: &Path) -> Result<(PathBuf, Imported), String> {
    let imported = read(path)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let free = |n: &u32| {
        let out = path.with_file_name(if *n == 1 { format!("{stem}.ras") } else { format!("{stem} {n}.ras") });
        (!out.exists()).then_some(out)
    };
    let out = (1..).find_map(|n| free(&n)).ok_or("no free name")?;
    write(&out, &imported.source)?;
    Ok((out, imported))
}

fn write(out: &Path, source: &str) -> Result<(), String> {
    std::fs::write(out, source).map_err(|e| format!("cannot write {}: {e}", out.display()))
}

pub fn run(args: &Args) -> Result<(), String> {
    let many = args.inputs.len() > 1;
    if many && args.output.as_ref().is_some_and(|o| !o.is_dir()) {
        return Err("for several files, `-o` names an existing folder".into());
    }
    let mut failed = 0;
    for path in &args.inputs {
        match one(path, args) {
            Ok(()) => {}
            // The others can be imported all the same.
            Err(e) if many => {
                crate::print_error(&e);
                failed += 1;
            }
            Err(e) => return Err(e),
        }
    }
    if failed > 0 {
        return Err(format!("{failed} of {} files could not be imported", args.inputs.len()));
    }
    Ok(())
}

fn one(path: &Path, args: &Args) -> Result<(), String> {
    let beside = path.with_extension("ras");
    let out = match &args.output {
        Some(o) if o.as_os_str() == "-" => None,
        Some(o) if o.is_dir() => Some(o.join(beside.file_name().unwrap_or_default())),
        Some(o) => Some(o.clone()),
        None => Some(beside),
    };
    // Nobody's work is written over because it has the name of an import.
    if let Some(o) = out.as_ref().filter(|o| o.exists() && !args.force) {
        return Err(format!("{} exists already: name another file with `-o`, or write over it with `--force`", o.display()));
    }
    let imported = read(path)?;
    match &out {
        Some(o) => {
            write(o, &imported.source)?;
            println!("wrote {}", o.display());
        }
        None => print!("{}", imported.source),
    }
    if !imported.notes.is_empty() {
        eprintln!("not in the source as in {}:", path.display());
        imported.notes.iter().for_each(|n| eprintln!("  - {n}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<score-partwise><part-list><score-part id='P1'><part-name>Flute</part-name></score-part></part-list><part id='P1'><measure number='1'><attributes><divisions>1</divisions></attributes><note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>whole</type></note></measure></part></score-partwise>";

    #[test]
    fn files_are_imported_without_writing_over_others() {
        let dir = std::env::temp_dir().join(format!("rastrum-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.musicxml");
        std::fs::write(&file, XML).unwrap();
        let args = Args { inputs: vec![file.clone()], ..Args::default() };
        run(&args).unwrap();
        let source = std::fs::read_to_string(dir.join("a.ras")).unwrap();
        assert!(source.contains("#part(flute)[\n  c1 |"), "{source}");
        assert!(run(&args).unwrap_err().contains("exists already"));
        run(&Args { force: true, ..args.clone() }).unwrap();
        assert_eq!(super::beside(&file).unwrap().0, dir.join("a 2.ras"));
        let zipped = dir.join("c.mxl");
        std::fs::write(&zipped, crate::musicxml::compressed(XML).unwrap()).unwrap();
        assert_eq!(read(&zipped).unwrap().source, source);
        let mid = dir.join("b.MID");
        std::fs::write(&mid, &rastrum_core::midi::export("#key(C) #part(flute)[ c1 ]", &rastrum_core::source::no_loader, &Default::default()).unwrap().files[0].bytes).unwrap();
        assert!(read(&mid).unwrap().source.contains("#part(flute)[\n  c1 |"));
        assert!(read(&dir.join("a.pdf")).unwrap_err().contains(".musicxml, .xml, .mxl"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
