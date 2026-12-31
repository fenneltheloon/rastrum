//! Writing scores for other programs: as MusicXML, plain (`.musicxml`) and
//! compressed (`.mxl`), and as MIDI (`.mid`).

use std::path::{Path, PathBuf};

use rastrum_core::{Diagnostic, Options};

use crate::{Args, Project};

/// Whether an output format is MusicXML. `.xml` is what files were called
/// before MusicXML 4.0.
fn is_musicxml(format: &str) -> bool {
    matches!(format, "musicxml" | "xml" | "mxl")
}

/// Whether an output format is one written from the score rather than from
/// its pages: MusicXML or MIDI.
pub fn is_format(format: &str) -> bool {
    is_musicxml(format) || matches!(format, "mid" | "midi")
}

/// The files of a score, one for each movement: what each adds to the name
/// of the output, and what is in it.
type Files = (Vec<(String, Vec<u8>)>, Vec<Diagnostic>);

fn files(project: &Project, opts: &Options, format: &str) -> Result<Files, Vec<Diagnostic>> {
    let load = |p: &str| project.load(p);
    if !is_musicxml(format) {
        let x = rastrum_core::midi::export(&project.src, &load, opts)?;
        return Ok((x.files.into_iter().map(|f| (f.suffix(), f.bytes)).collect(), x.diagnostics));
    }
    let x = rastrum_core::musicxml::export(&project.src, &load, opts)?;
    let bytes = |xml: String| if format == "mxl" { crate::musicxml::compressed(&xml).expect("writing to memory") } else { xml.into_bytes() };
    Ok((x.files.into_iter().map(|f| (f.suffix(), bytes(f.xml))).collect(), x.diagnostics))
}

/// The score or part score that the arguments ask for (see
/// [`crate::document`]), as `format` in `out`.
pub fn compile(args: &Args, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
    if args.input.as_ref().and_then(|p| p.extension()).is_some_and(|e| e == "typ") {
        return Err(format!("{} is written from a score (.ras), not from a Typst document", name(format)));
    }
    crate::one_part(args)?;
    write(&Project::open(args)?, &crate::engrave_opts(args), out, format)
}

fn name(format: &str) -> &'static str {
    if is_musicxml(format) { "MusicXML" } else { "MIDI" }
}

/// Export a score or part score. A file holds one movement, so a work with
/// movements gives a file for each, unless one is asked for. The files
/// written.
pub fn write(project: &Project, opts: &Options, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
    let mut written = vec![];
    let files = named_files(project, opts, out, format)?;
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    }
    for (path, bytes) in files {
        std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        eprintln!("wrote {}", path.display());
        written.push(path);
    }
    Ok(written)
}

/// The files that [`write`] writes: their paths and what is in them.
pub fn named_files(project: &Project, opts: &Options, out: &Path, format: &str) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let opts = project.with_music_font(opts);
    let (files, diags) = match files(project, &opts, format) {
        Ok(x) => x,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    project.report(&diags);
    if files.is_empty() {
        return Err(format!("there is no music to write as {}", name(format)));
    }
    let one = opts.movements.as_ref().is_some_and(|m| m.len() == 1);
    Ok(files.into_iter().map(|(suffix, bytes)| (path_of(out, if one { "" } else { &suffix }), bytes)).collect())
}

/// The file of a movement: `score-1-allegro.mid` for `score.mid`.
fn path_of(out: &Path, suffix: &str) -> PathBuf {
    if suffix.is_empty() {
        return out.to_path_buf();
    }
    let part = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = part(out.extension());
    out.with_file_name(format!("{}{suffix}{}{ext}", part(out.file_stem()), if ext.is_empty() { "" } else { "." }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movements_get_files_of_their_own() {
        let of = |suffix| path_of(Path::new("build/score.mxl"), suffix);
        assert_eq!(of(""), Path::new("build/score.mxl"));
        assert_eq!(of("-2-adagio"), Path::new("build/score-2-adagio.mxl"));
    }

    #[test]
    fn scores_are_exported() {
        let dir = std::env::temp_dir().join(format!("rastrum-exchange-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("w.ras");
        std::fs::write(&input, "#movement(a)[ #part(flute)[ c1 ] #part(oboe)[ d1 ] ] #movement(b)[ #part(flute)[ e1 ] ]").unwrap();
        let run = |more: &[&str]| {
            let argv = ["compile".to_string(), input.display().to_string()].into_iter().chain(more.iter().map(|s| s.to_string()));
            let args = crate::parse_args(argv).unwrap();
            compile(&args, &dir.join("w.musicxml"), "musicxml")
        };
        assert_eq!(run(&[]).unwrap(), [dir.join("w-1-a.musicxml"), dir.join("w-2-b.musicxml")]);
        // One movement is one file, of the name asked for.
        assert_eq!(run(&["--movement", "a", "--part", "oboe"]).unwrap(), [dir.join("w.musicxml")]);
        let xml = std::fs::read_to_string(dir.join("w.musicxml")).unwrap();
        assert!(xml.contains("<step>D</step>") && !xml.contains("<step>C</step>"));
        let args = crate::parse_args(["compile", &input.display().to_string(), "-f", "midi"].map(String::from)).unwrap();
        assert_eq!(compile(&args, &dir.join("w.mid"), "midi").unwrap(), [dir.join("w-1-a.mid"), dir.join("w-2-b.mid")]);
        assert!(std::fs::read(dir.join("w-1-a.mid")).unwrap().starts_with(b"MThd"));
        std::fs::write(&input, "#set info(title: \"Soon\")").unwrap();
        assert!(run(&[]).unwrap_err().contains("no music"));
        std::fs::remove_dir_all(&dir).unwrap();
        let args = crate::parse_args(["compile".to_string(), "a.typ".into()]).unwrap();
        assert!(compile(&args, Path::new("a.mxl"), "mxl").unwrap_err().contains(".ras"));
    }
}
