//! Getting at the document: plain or compressed (`.mxl`), in UTF-8 or
//! UTF-16.

/// The most a compressed file may unpack to. The longest scores are tens of
/// megabytes.
const LIMIT: usize = 512 << 20;

/// The MusicXML in a file's bytes.
pub(super) fn text(data: &[u8]) -> Result<String, String> {
    if !data.starts_with(b"PK") {
        return decode(data);
    }
    let zip = Zip::open(data)?;
    // The container says which file is the score. Without one, take the first
    // that can be it.
    let named = match zip.read("META-INF/container.xml") {
        Some(container) => {
            let container = decode(&container?)?;
            let doc = parse(&container)?;
            let root = doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path"));
            root.map(str::to_string)
        }
        None => None,
    };
    let score = |n: &&Entry| !n.name.starts_with("META-INF") && [".musicxml", ".xml"].iter().any(|e| n.name.to_lowercase().ends_with(e));
    let name = named.or_else(|| zip.entries.iter().find(score).map(|e| e.name.clone())).ok_or("the compressed file has no MusicXML in it")?;
    decode(&zip.read(&name).ok_or_else(|| format!("the compressed file has no `{name}` in it"))??)
}

/// Parse a document. MusicXML files name a DTD, which is not loaded.
pub(super) fn parse(text: &str) -> Result<roxmltree::Document<'_>, String> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    roxmltree::Document::parse_with_options(text, options).map_err(|e| format!("the file is not well-formed XML: {e}"))
}

fn decode(data: &[u8]) -> Result<String, String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| unit([c[0], c[1]])).collect();
        String::from_utf16(&units).map_err(|_| "the file is not valid UTF-16".to_string())
    };
    match data {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [b'<', 0, ..] => wide(data, u16::from_le_bytes),
        [0, b'<', ..] => wide(data, u16::from_be_bytes),
        _ => {
            let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data);
            let head = String::from_utf8_lossy(&data[..data.len().min(200)]).to_lowercase();
            match std::str::from_utf8(data) {
                Ok(s) => Ok(s.to_string()),
                // Every byte is a character in ISO 8859-1.
                Err(_) if head.contains("iso-8859-1") || head.contains("windows-1252") => Ok(data.iter().map(|b| *b as char).collect()),
                Err(_) => Err("the file is not text in UTF-8 or UTF-16".into()),
            }
        }
    }
}

struct Entry {
    name: String,
    method: u16,
    packed: usize,
    size: usize,
    header: usize,
}

/// A ZIP archive, by its central directory.
struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

impl<'a> Zip<'a> {
    fn open(data: &'a [u8]) -> Result<Zip<'a>, String> {
        let broken = || "the compressed file is damaged".to_string();
        let u16_at = |i: usize| data.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        let u32_at = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        // The end record is the last thing but for a comment.
        let from = data.len().saturating_sub(22 + 0xffff);
        let end = (from..data.len().saturating_sub(21)).rev().find(|&i| data[i..].starts_with(b"PK\x05\x06")).ok_or_else(broken)?;
        let count = u16_at(end + 10).ok_or_else(broken)?;
        let mut at = u32_at(end + 16).ok_or_else(broken)?;
        let mut entries = vec![];
        for _ in 0..count {
            if !data.get(at..).is_some_and(|d| d.starts_with(b"PK\x01\x02")) {
                return Err(broken());
            }
            let field = |o: usize| u16_at(at + o).map(usize::from).ok_or_else(broken);
            let long = |o: usize| u32_at(at + o).ok_or_else(broken);
            let len = field(28)?;
            let name = data.get(at + 46..at + 46 + len).ok_or_else(broken)?;
            entries.push(Entry { name: String::from_utf8_lossy(name).into_owned(), method: field(10)? as u16, packed: long(20)?, size: long(24)?, header: long(42)? });
            at += 46 + len + field(30)? + field(32)?;
        }
        Ok(Zip { data, entries })
    }

    /// The contents of a file, or `None` if there is none of that name.
    fn read(&self, name: &str) -> Option<Result<Vec<u8>, String>> {
        let e = self.entries.iter().find(|e| e.name == name)?;
        let broken = || format!("`{name}` in the compressed file is damaged");
        let read = || {
            let head = self.data.get(e.header..e.header.checked_add(30)?)?;
            let skip = |i: usize| u16::from_le_bytes([head[i], head[i + 1]]) as usize;
            let start = e.header + 30 + skip(26) + skip(28);
            self.data.get(start..start.checked_add(e.packed)?)
        };
        let Some(packed) = read() else { return Some(Err(broken())) };
        Some(match e.method {
            0 => Ok(packed.to_vec()),
            8 if e.size <= LIMIT => miniz_oxide::inflate::decompress_to_vec_with_limit(packed, LIMIT).map_err(|_| broken()),
            8 => Err(format!("`{name}` in the compressed file is too large")),
            _ => Err(format!("`{name}` is compressed in a way Rastrum cannot read")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        let s = "<a>é</a>";
        let le: Vec<u8> = [0xff, 0xfe].into_iter().chain(s.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let be: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(text(&le).unwrap(), s);
        assert_eq!(text(&be).unwrap(), s);
        assert_eq!(text(format!("\u{feff}{s}").as_bytes()).unwrap(), s);
        assert_eq!(text(b"<?xml encoding='ISO-8859-1'?><a>\xe9</a>").unwrap(), "<?xml encoding='ISO-8859-1'?><a>é</a>");
        assert!(text(&[0x80, 0x81]).is_err());
    }

    #[test]
    fn damaged_archives_are_errors() {
        assert!(text(b"PK\x03\x04").is_err());
        let mut end = b"PK\x05\x06".to_vec();
        end.extend([0, 0, 0, 0, 1, 0, 1, 0, 9, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0]);
        assert!(text(&end).is_err());
    }
}
