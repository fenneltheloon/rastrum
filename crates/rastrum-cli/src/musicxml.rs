//! Compressed MusicXML files (`.mxl`), which are zip files.

use std::io::Write;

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

/// A zip of files, given by name.
#[cfg(feature = "embed-typst")]
pub fn zipped(files: &[(String, Vec<u8>)]) -> std::io::Result<Vec<u8>> {
    let mut zip = Zip::default();
    for (name, data) in files {
        zip.add(name, data, true)?;
    }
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
        shared.extend((if name.is_ascii() { 0u16 } else { 0x800 }).to_le_bytes()); // flags: names in UTF-8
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
