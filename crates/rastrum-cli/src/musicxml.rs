//! Writing scores as MusicXML files, plain (`.musicxml`) and compressed
//! (`.mxl`, a zip file).

use std::io::Write;
use std::path::{Path, PathBuf};

use rastrum_core::musicxml::MusicXmlFile;
use rastrum_core::Options;

use crate::{Args, Project};

/// Whether an output format is MusicXML. `.xml` is what files were called
/// before MusicXML 4.0.
pub fn is_format(format: &str) -> bool {
    matches!(format, "musicxml" | "xml" | "mxl")
}

/// The score or part score that the arguments ask for (see
/// [`crate::document`]), as MusicXML in `out`.
pub fn compile(args: &Args, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
    if args.input.as_ref().and_then(|p| p.extension()).is_some_and(|e| e == "typ") {
        return Err("MusicXML is written from a score (.ras), not from a Typst document".into());
    }
    crate::one_part(args)?;
    write(&Project::open(args)?, &crate::engrave_opts(args), out, format)
}

/// Export a score or part score. A MusicXML file holds one movement, so a
/// work with movements gives a file for each, unless one is asked for. The files written.
pub fn write(project: &Project, opts: &Options, out: &Path, format: &str) -> Result<Vec<PathBuf>, String> {
    let opts = project.with_music_font(opts);
    let export = match rastrum_core::musicxml::export(&project.src, &|p: &str| project.load(p), &opts) {
        Ok(x) => x,
        Err(diags) => {
            project.report(&diags);
            return Err(String::new());
        }
    };
    project.report(&export.diagnostics);
    if export.files.is_empty() {
        return Err("there is no music to write as MusicXML".into());
    }
    let one = opts.movements.as_ref().is_some_and(|m| m.len() == 1);
    let mut written = vec![];
    for file in &export.files {
        let path = if one { out.to_path_buf() } else { path_of(out, file) };
        let bytes = if format == "mxl" { compressed(&file.xml).map_err(|e| e.to_string())? } else { file.xml.clone().into_bytes() };
        std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        eprintln!("wrote {}", path.display());
        written.push(path);
    }
    Ok(written)
}

/// The file of a movement: `score-1-allegro.musicxml` for `score.musicxml`.
fn path_of(out: &Path, file: &MusicXmlFile) -> PathBuf {
    let suffix = file.suffix();
    if suffix.is_empty() {
        return out.to_path_buf();
    }
    let part = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = part(out.extension());
    out.with_file_name(format!("{}{suffix}{}{ext}", part(out.file_stem()), if ext.is_empty() { "" } else { "." }))
}

/// A `.mxl` file: a zip of the score and of the container file that names it.
pub fn compressed(xml: &str) -> std::io::Result<Vec<u8>> {
    const CONTAINER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container>\n  <rootfiles>\n    <rootfile full-path=\"score.musicxml\" media-type=\"application/vnd.recordare.musicxml+xml\"/>\n  </rootfiles>\n</container>\n";
    let mut zip = Zip::default();
    // Programs tell the file by its first entry, which is stored as it is.
    zip.add("mimetype", b"application/vnd.recordare.musicxml", false)?;
    zip.add("META-INF/container.xml", CONTAINER.as_bytes(), true)?;
    zip.add("score.musicxml", xml.as_bytes(), true)?;
    Ok(zip.finish())
}

/// A zip file being written.
#[derive(Default)]
struct Zip {
    bytes: Vec<u8>,
    directory: Vec<u8>,
    entries: u16,
}

impl Zip {
    fn add(&mut self, name: &str, data: &[u8], deflate: bool) -> std::io::Result<()> {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let body = if deflate {
            let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
            e.write_all(data)?;
            e.finish()?
        } else {
            data.to_vec()
        };
        // What the entry and its record in the directory share. The time is
        // always the first a zip can hold, so equal scores give equal files.
        let mut shared = vec![];
        shared.extend(20u16.to_le_bytes()); // version needed
        shared.extend(0u16.to_le_bytes()); // flags
        shared.extend((if deflate { 8u16 } else { 0 }).to_le_bytes());
        shared.extend(0u16.to_le_bytes()); // time
        shared.extend(0x21u16.to_le_bytes()); // date: 1 January 1980
        shared.extend(crc.sum().to_le_bytes());
        shared.extend((body.len() as u32).to_le_bytes());
        shared.extend((data.len() as u32).to_le_bytes());
        shared.extend((name.len() as u16).to_le_bytes());
        shared.extend(0u16.to_le_bytes()); // extra field

        let offset = self.bytes.len() as u32;
        self.bytes.extend(b"PK\x03\x04");
        self.bytes.extend(&shared);
        self.bytes.extend(name.as_bytes());
        self.bytes.extend(body);

        self.directory.extend(b"PK\x01\x02");
        self.directory.extend(20u16.to_le_bytes()); // version made by
        self.directory.extend(&shared);
        self.directory.extend([0; 10]); // comment, disk, attributes
        self.directory.extend(offset.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.entries += 1;
        Ok(())
    }

    fn finish(mut self) -> Vec<u8> {
        let offset = self.bytes.len() as u32;
        self.bytes.extend(&self.directory);
        self.bytes.extend(b"PK\x05\x06");
        self.bytes.extend([0; 4]); // disks
        self.bytes.extend(self.entries.to_le_bytes());
        self.bytes.extend(self.entries.to_le_bytes());
        self.bytes.extend((self.directory.len() as u32).to_le_bytes());
        self.bytes.extend(offset.to_le_bytes());
        self.bytes.extend([0; 2]); // comment
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movements_get_files_of_their_own() {
        let file = |movement, handle: Option<&str>, title: Option<&str>| MusicXmlFile { movement, handle: handle.map(Into::into), title: title.map(Into::into), xml: String::new() };
        let of = |f| path_of(Path::new("build/score.mxl"), &f);
        assert_eq!(of(file(None, None, None)), Path::new("build/score.mxl"));
        assert_eq!(of(file(Some(2), None, None)), Path::new("build/score-2.mxl"));
        assert_eq!(of(file(Some(2), Some("adagio"), Some("Adagio"))), Path::new("build/score-2-adagio.mxl"));
        assert_eq!(of(file(Some(3), None, Some("Rondo: Allegro, ma non troppo"))), Path::new("build/score-3-rondo-allegro-ma-non-troppo.mxl"));
    }

    #[test]
    fn scores_are_exported() {
        let dir = std::env::temp_dir().join(format!("rastrum-musicxml-{}", std::process::id()));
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
        std::fs::write(&input, "#set info(title: \"Soon\")").unwrap();
        assert!(run(&[]).unwrap_err().contains("no music"));
        std::fs::remove_dir_all(&dir).unwrap();
        let args = crate::parse_args(["compile".to_string(), "a.typ".into()]).unwrap();
        assert!(compile(&args, Path::new("a.mxl"), "mxl").unwrap_err().contains(".ras"));
    }

    #[test]
    fn compressed_files_are_zips() {
        let z = compressed("<score-partwise/>").unwrap();
        assert!(z.starts_with(b"PK\x03\x04"));
        // The type of the file stands at the start, uncompressed.
        assert_eq!(&z[30..38], b"mimetype");
        assert_eq!(&z[38..72], b"application/vnd.recordare.musicxml");
        let end = z.len() - 22;
        assert_eq!(&z[end..end + 4], b"PK\x05\x06");
        assert_eq!(z[end + 10], 3);
        let directory = u32::from_le_bytes(z[end + 16..end + 20].try_into().unwrap()) as usize;
        assert_eq!(&z[directory..directory + 4], b"PK\x01\x02");
        assert_eq!(z, compressed("<score-partwise/>").unwrap());
    }
}
