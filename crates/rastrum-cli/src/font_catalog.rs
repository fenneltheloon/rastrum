//! The fonts that `rastrum fonts` and the installer can download: a Noto font
//! for each language whose script the binary's own fonts lack, and SMuFL music
//! fonts. They go to the user's font folder, where rastrum and every other
//! program finds them.
//!
//! The installer compiles this file too (`rastrum-install/src/fonts.rs`), so
//! it uses nothing else of this crate.
//!
//! Every file is pinned to a commit of the project that publishes it and to
//! its SHA-256, so a download is always the font this version was tested with.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

/// What a file is for, which decides where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Font,
    /// A music font's SMuFL metadata.
    Metadata,
}

/// One file to download.
#[derive(Debug)]
pub struct FontFile {
    pub kind: Kind,
    /// `owner/repository/commit` on GitHub.
    source: &'static str,
    path: &'static str,
    size: u64,
    sha256: &'static str,
}

/// The files of a font, installed together.
#[derive(Debug)]
pub struct Pack {
    pub family: &'static str,
    pub files: &'static [FontFile],
}

/// A language and the Noto font for its script. Several share one.
#[derive(Debug)]
pub struct Language {
    /// Its language tag, for `--languages`.
    pub key: &'static str,
    pub name: &'static str,
    pub font: &'static Pack,
}

#[derive(Debug)]
pub struct MusicFont {
    /// For `--music-fonts`.
    pub key: &'static str,
    /// As the installer lists it. Scores name the pack's family.
    pub name: &'static str,
    pub summary: &'static str,
    pub pack: Pack,
}

/// A font in the binary: shown beside the others, with nothing to choose.
#[derive(Debug)]
pub struct BuiltIn {
    pub covers: &'static str,
    pub family: &'static str,
}

pub static BUILT_IN_TEXT: [BuiltIn; 3] = [
    BuiltIn { covers: "Latin, Greek, Cyrillic", family: "Noto Serif, Noto Sans" },
    BuiltIn { covers: "Music symbols in text", family: "Noto Music" },
    BuiltIn { covers: "Code and equations", family: "DejaVu Sans Mono, New CM Math" },
];

pub static BUILT_IN_MUSIC: [BuiltIn; 1] = [BuiltIn { covers: "Bravura", family: "the default" }];

const fn font(source: &'static str, path: &'static str, size: u64, sha256: &'static str) -> FontFile {
    FontFile { kind: Kind::Font, source, path, size, sha256 }
}

const fn metadata(source: &'static str, path: &'static str, size: u64, sha256: &'static str) -> FontFile {
    FontFile { kind: Kind::Metadata, source, path, size, sha256 }
}

/// A file and where it is installed.
#[derive(Clone, Debug)]
pub struct Download {
    pub file: &'static FontFile,
    pub dst: PathBuf,
}

impl FontFile {
    pub fn url(&self) -> String {
        let path = self.path.replace('[', "%5B").replace(']', "%5D").replace(',', "%2C");
        format!("https://raw.githubusercontent.com/{}/{path}", self.source)
    }

    fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }

    /// Whether `data` is this file, complete and unchanged.
    pub fn matches(&self, data: &[u8]) -> bool {
        data.len() as u64 == self.size && format!("{:x}", Sha256::digest(data)) == self.sha256
    }

    /// Whether `path` already holds this file.
    pub fn is_at(&self, path: &Path) -> bool {
        path.metadata().is_ok_and(|m| m.len() == self.size) && std::fs::read(path).is_ok_and(|d| self.matches(&d))
    }
}

impl Pack {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Its files, for a font folder and a folder of SMuFL metadata.
    pub fn downloads(&'static self, fonts: &Path, smufl: &Path) -> Vec<Download> {
        let dst = |f: &FontFile| match f.kind {
            Kind::Font => fonts.join(f.name()),
            // The name and folder the SMuFL specification gives, where
            // rastrum looks for it.
            Kind::Metadata => {
                let name = format!("{}_metadata.json", self.family.to_lowercase().replace(' ', ""));
                smufl.join(self.family).join(name)
            }
        };
        self.files.iter().map(|file| Download { file, dst: dst(file) }).collect()
    }
}

impl Download {
    /// Put the file in place, unless it is there already (`false`).
    /// `fetch` downloads a URL to a file. The font gets its name only once it
    /// is complete and its checksum is right.
    pub fn install(&self, fetch: &dyn Fn(&str, &Path) -> Result<(), String>) -> Result<bool, String> {
        let new = !self.file.is_at(&self.dst);
        if new {
            if let Some(dir) = self.dst.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            }
            let name = self.dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let part = self.dst.with_file_name(format!("{name}.part"));
            fetch(&self.file.url(), &part)
                .and_then(|()| {
                    if !self.file.is_at(&part) {
                        return Err(format!("the download of {name} is damaged (its checksum is wrong): try again"));
                    }
                    std::fs::rename(&part, &self.dst).map_err(|e| format!("cannot write {}: {e}", self.dst.display()))
                })
                .inspect_err(|_| drop(std::fs::remove_file(&part)))?;
        }
        if cfg!(windows) && self.file.kind == Kind::Font {
            register(&self.dst)?;
        }
        Ok(new)
    }
}

/// Windows lists a user's fonts in the registry; other programs do not see a
/// font that is only in the folder.
fn register(path: &Path) -> Result<(), String> {
    let name = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let out = Command::new("reg")
        .args(["add", r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts", "/v", &format!("{name} (TrueType)"), "/t", "REG_SZ", "/d"])
        .arg(path)
        .arg("/f")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run reg: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("cannot register {}: {}", path.display(), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// `1234567` → `1.2 MB`.
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

/// The fonts of a choice of languages, each once.
pub fn language_packs(languages: &[&'static Language]) -> Vec<&'static Pack> {
    let mut out: Vec<&'static Pack> = Vec::new();
    for l in languages {
        if !out.iter().any(|p| p.family == l.font.family) {
            out.push(l.font);
        }
    }
    out
}

/// What to know about the fonts once they are there: titles and lines.
pub fn advice(packs: &[&'static Pack], music: &[&'static MusicFont]) -> Vec<(&'static str, Vec<String>)> {
    let mut out = vec![];
    let han: Vec<&str> = packs.iter().map(|p| p.family).filter(|f| HAN.contains(f)).collect();
    if han.len() > 1 {
        out.push((
            "Choose a font for Chinese characters",
            vec![
                format!("{} draw some of the same characters differently.", han.join(", ")),
                "Name the one a score should use at its top:".into(),
                format!("  #set text(font: \"{}\")", han[0]),
            ],
        ));
    }
    if let Some(first) = music.first() {
        out.push((
            "Use your music fonts",
            vec![
                "Scores are drawn in Bravura until they name another font, at the top:".into(),
                format!("  #set music(font: \"{}\")", first.pack.family),
            ],
        ));
    }
    out
}

/// The fonts that share the Chinese characters.
const HAN: [&str; 5] = ["Noto Serif SC", "Noto Serif TC", "Noto Serif HK", "Noto Serif JP", "Noto Serif KR"];

/// The blocks of Unicode that the fonts here are for, and a language of each:
/// first and last character. Those of Chinese characters are in [`is_han`].
const BLOCKS: &[(u32, u32, &str)] = &[
    (0x0530, 0x058F, "hy"), (0x0590, 0x05FF, "he"), (0x0600, 0x06FF, "ar"), (0x0700, 0x074F, "syr"), (0x0750, 0x077F, "ar"),
    (0x0780, 0x07BF, "dv"), (0x07C0, 0x07FF, "nqo"), (0x0860, 0x086F, "syr"), (0x0870, 0x08FF, "ar"), (0x0900, 0x097F, "hi"),
    (0x0980, 0x09FF, "bn"), (0x0A00, 0x0A7F, "pa"), (0x0A80, 0x0AFF, "gu"), (0x0B00, 0x0B7F, "or"), (0x0B80, 0x0BFF, "ta"),
    (0x0C00, 0x0C7F, "te"), (0x0C80, 0x0CFF, "kn"), (0x0D00, 0x0D7F, "ml"), (0x0D80, 0x0DFF, "si"), (0x0E00, 0x0E7F, "th"),
    (0x0E80, 0x0EFF, "lo"), (0x0F00, 0x0FFF, "bo"), (0x1000, 0x109F, "my"), (0x10A0, 0x10FF, "ka"), (0x1100, 0x11FF, "ko"),
    (0x1200, 0x139F, "am"), (0x13A0, 0x13FF, "chr"), (0x1400, 0x167F, "iu"), (0x1780, 0x17FF, "km"), (0x18B0, 0x18FF, "iu"),
    (0x19E0, 0x19FF, "km"), (0x1C90, 0x1CBF, "ka"), (0x2D00, 0x2D2F, "ka"), (0x2D30, 0x2D7F, "zgh"), (0x2D80, 0x2DDF, "am"),
    (0x3040, 0x30FF, "ja"), (0x3130, 0x318F, "ko"), (0x31F0, 0x31FF, "ja"), (0xA8E0, 0xA8FF, "hi"), (0xA960, 0xA97F, "ko"),
    (0xAA60, 0xAA7F, "my"), (0xAB00, 0xAB2F, "am"), (0xAB70, 0xABBF, "chr"), (0xAC00, 0xD7FF, "ko"), (0xFB13, 0xFB17, "hy"),
    (0xFB1D, 0xFB4F, "he"), (0xFB50, 0xFDFF, "ar"), (0xFE70, 0xFEFE, "ar"),
];

/// Chinese characters and the punctuation and wide forms used with them.
fn is_han(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x303F | 0x3100..=0x312F | 0x31A0..=0x31EF | 0x3200..=0x9FFF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// The languages to install fonts for so that these characters can be drawn,
/// and the characters that no font here is for. Chinese characters alone may
/// be any of three languages, which are then all given in `han`.
pub fn languages_for(text: &str) -> Needed {
    let mut need = Needed::default();
    let mut han = false;
    for c in text.chars() {
        if is_han(c) {
            han = true;
        } else if let Some((_, _, key)) = BLOCKS.iter().find(|(a, b, _)| (*a..=*b).contains(&(c as u32))) {
            let l = LANGUAGES.iter().find(|l| l.key == *key).expect("a language of the catalogue");
            if !need.languages.iter().any(|n| n.key == l.key) {
                need.languages.push(l);
            }
        } else {
            need.unknown.push(c);
        }
    }
    // Japanese and Korean fonts have them too.
    if han && !need.languages.iter().any(|l| ["ja", "ko"].contains(&l.key)) {
        need.han = ["zh-hans", "zh-hant", "ja"].iter().filter_map(|k| LANGUAGES.iter().find(|l| l.key == *k)).collect();
    }
    need
}

/// What [`languages_for`] finds.
#[derive(Debug, Default)]
pub struct Needed {
    pub languages: Vec<&'static Language>,
    pub han: Vec<&'static Language>,
    pub unknown: String,
}

/// Languages and music fonts in one list, as `rastrum fonts install` takes
/// them: tags, keys, and names of languages and of fonts.
pub fn parse_any(list: &[String]) -> Result<(Vec<&'static Language>, Vec<&'static MusicFont>), String> {
    let (mut languages, mut music) = (vec![], vec![]);
    for item in list.iter().flat_map(|i| i.split(',')).map(str::trim).filter(|i| !i.is_empty()) {
        let is = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(item));
        let l = LANGUAGES.iter().find(|l| is(&[l.key, l.name])).or_else(|| LANGUAGES.iter().find(|l| is(&[l.font.family])));
        let m = MUSIC_FONTS.iter().find(|m| is(&[m.key, m.name, m.pack.family]));
        match (l, m) {
            (Some(l), _) => languages.push(l),
            (_, Some(m)) => music.push(m),
            _ => return Err(format!("there is no language or music font `{item}` to install a font for; `rastrum fonts` lists them (Latin, Greek and Cyrillic need none)")),
        }
    }
    Ok((languages, music))
}

const GOOGLE: &str = "google/fonts/d50d12f162efc7bde4ce60f64b03949c56c9f317";
const LELAND: &str = "MuseScoreFonts/Leland/d91cf5d21045e2c294541676ad386b7ffb4ac881";
const MUSESCORE: &str = "musescore/MuseScore/809efa4aae3886f8e2fed6b925d4a8b619459af5";
const PETALUMA: &str = "steinbergmedia/petaluma/95d295f722128cfc8521c2899366615732896373";
const LEIPZIG: &str = "rism-digital/leipzig/55c1281c708ae8b60c2d745a603504b4161ba82f";
const SEBASTIAN: &str = "fkretlow/sebastian/c1ea2365be94ba44f5baecf3ddd4e118a3fbd6f6";

/// The Noto font of each script: the serif design where there is one, to match
/// Noto Serif, the default text font.
static NASKH_ARABIC: Pack = Pack { family: "Noto Naskh Arabic", files: &[
    font(GOOGLE, "ofl/notonaskharabic/NotoNaskhArabic[wght].ttf", 307592, "67b5a525a661b607971fbd3f96a81b89d3a768e74534fca84f18ac97e6fab72f"),
] };
static NASTALIQ_URDU: Pack = Pack { family: "Noto Nastaliq Urdu", files: &[
    font(GOOGLE, "ofl/notonastaliqurdu/NotoNastaliqUrdu[wght].ttf", 690304, "98a4787f34eb6fde57fb9a1121a8f216301196ab0da98ea110cad581be8abbcd"),
] };
static ARMENIAN: Pack = Pack { family: "Noto Serif Armenian", files: &[
    font(GOOGLE, "ofl/notoserifarmenian/NotoSerifArmenian[wdth,wght].ttf", 292528, "9354b74384d093d59f9a4ad958e188808d58b6f15debeaab18e07bc432f8ce0c"),
] };
static BENGALI: Pack = Pack { family: "Noto Serif Bengali", files: &[
    font(GOOGLE, "ofl/notoserifbengali/NotoSerifBengali[wdth,wght].ttf", 981812, "083180a7b47cf3b101ed55a8724aa1b38869daa9baf23b7cf198f9d225365aba"),
] };
static MYANMAR: Pack = Pack { family: "Noto Serif Myanmar", files: &[
    font(GOOGLE, "ofl/notoserifmyanmar/NotoSerifMyanmar-Regular.ttf", 260396, "f88d1da5a75a8e09ff0b073fe3c861d095a72e94fea3235f09f80e6c5b2c9933"),
    font(GOOGLE, "ofl/notoserifmyanmar/NotoSerifMyanmar-Bold.ttf", 270276, "4188186da169f55df6cba7b01b9e08c9f44516e0ad66766fc8b46e806b423a7e"),
] };
static CANADIAN_ABORIGINAL: Pack = Pack { family: "Noto Sans Canadian Aboriginal", files: &[
    font(GOOGLE, "ofl/notosanscanadianaboriginal/NotoSansCanadianAboriginal[wght].ttf", 292524, "81b0f7e7ca48b28e343bb6a523a066743acedfbb29f374cbe4501e6d5f08f7af"),
] };
static CHEROKEE: Pack = Pack { family: "Noto Sans Cherokee", files: &[
    font(GOOGLE, "ofl/notosanscherokee/NotoSansCherokee[wght].ttf", 224360, "865d9e644f5011f2020a10325b7242f85c9c8ef0edece00e5ed743e5dfb275fd"),
] };
static DEVANAGARI: Pack = Pack { family: "Noto Serif Devanagari", files: &[
    font(GOOGLE, "ofl/notoserifdevanagari/NotoSerifDevanagari[wdth,wght].ttf", 757692, "1191e07bfeb062d80e252eb85b0eafdfbda1e350707a2a60628668e8f677dbbb"),
] };
static ETHIOPIC: Pack = Pack { family: "Noto Serif Ethiopic", files: &[
    font(GOOGLE, "ofl/notoserifethiopic/NotoSerifEthiopic[wdth,wght].ttf", 1057996, "49d5daa6c3477a427f5d4f8a5ae9ea7f0a04ea7f865fc21f7e08fc4aed70d92a"),
] };
static GEORGIAN: Pack = Pack { family: "Noto Serif Georgian", files: &[
    font(GOOGLE, "ofl/notoserifgeorgian/NotoSerifGeorgian[wdth,wght].ttf", 381592, "a13a90c44a612ab80f79032d3edbbc7f6757f0c6b1613dba1a92f38077cccc57"),
] };
static GUJARATI: Pack = Pack { family: "Noto Serif Gujarati", files: &[
    font(GOOGLE, "ofl/notoserifgujarati/NotoSerifGujarati[wght].ttf", 378356, "b76ad2086be5faa06a2e0d89e2ff58691d3754d1bb20f9dff0d7b10516c18831"),
] };
static GURMUKHI: Pack = Pack { family: "Noto Serif Gurmukhi", files: &[
    font(GOOGLE, "ofl/notoserifgurmukhi/NotoSerifGurmukhi[wght].ttf", 144664, "0d15ba8362035a032156c0516038cb8ed93507f7a7762df3e65eaad9218d764b"),
] };
static HEBREW: Pack = Pack { family: "Noto Serif Hebrew", files: &[
    font(GOOGLE, "ofl/notoserifhebrew/NotoSerifHebrew[wdth,wght].ttf", 183600, "93caef921360788dc3b0e32136bb26f16bc57717ec482d48fc7fd43820617165"),
] };
static HK: Pack = Pack { family: "Noto Serif HK", files: &[
    font(GOOGLE, "ofl/notoserifhk/NotoSerifHK[wght].ttf", 16828640, "66108860e321aa413e7cb346448b4a418b779d94ae392accb32d163c024ae661"),
] };
static JP: Pack = Pack { family: "Noto Serif JP", files: &[
    font(GOOGLE, "ofl/notoserifjp/NotoSerifJP[wght].ttf", 13574352, "2fd527ba12b6a44ec30d796d633360da0aeba6c5d4af1304ce12bb4dc15a7dfc"),
] };
static KANNADA: Pack = Pack { family: "Noto Serif Kannada", files: &[
    font(GOOGLE, "ofl/notoserifkannada/NotoSerifKannada[wght].ttf", 495384, "3d97c98dd59251a85fcc6e95edf9be02b60147e92486927390247f1cd4d5eb37"),
] };
static KHMER: Pack = Pack { family: "Noto Serif Khmer", files: &[
    font(GOOGLE, "ofl/notoserifkhmer/NotoSerifKhmer[wdth,wght].ttf", 498288, "50ad032042491e98b440e41490d26b716d8d43886eebfafa9735f6284c1980e2"),
] };
static KR: Pack = Pack { family: "Noto Serif KR", files: &[
    font(GOOGLE, "ofl/notoserifkr/NotoSerifKR[wght].ttf", 23795420, "11f8d5de6f1b79195efba3828aaa2ec95c1178f5ae976fb23c8d53250a9938f3"),
] };
static LAO: Pack = Pack { family: "Noto Serif Lao", files: &[
    font(GOOGLE, "ofl/notoseriflao/NotoSerifLao[wdth,wght].ttf", 217332, "c35bb3fbbdbd88c0d8ce5ee13e4854cb51471d9b809108570876b48c8f970df6"),
] };
static MALAYALAM: Pack = Pack { family: "Noto Serif Malayalam", files: &[
    font(GOOGLE, "ofl/notoserifmalayalam/NotoSerifMalayalam[wght].ttf", 242048, "eed354cadb35992df6e8b32fdb7edb399989b165f0f25e7a921009683db26e8e"),
] };
static NKO: Pack = Pack { family: "Noto Sans NKo", files: &[
    font(GOOGLE, "ofl/notosansnko/NotoSansNKo-Regular.ttf", 79696, "97954444367ad6708c36e85a89aec2830720e34968398d9caf07e7c3307c7993"),
] };
static ORIYA: Pack = Pack { family: "Noto Serif Oriya", files: &[
    font(GOOGLE, "ofl/notoseriforiya/NotoSerifOriya[wght].ttf", 241144, "9fa2a08cb6a677d155a823bc58b4c587613780bd43013fd362369c251001502a"),
] };
static SC: Pack = Pack { family: "Noto Serif SC", files: &[
    font(GOOGLE, "ofl/notoserifsc/NotoSerifSC[wght].ttf", 25125512, "050080d9255a86808f2945bffac582b31ef32bc36411ce29563b4961670c66f9"),
] };
static SINHALA: Pack = Pack { family: "Noto Serif Sinhala", files: &[
    font(GOOGLE, "ofl/notoserifsinhala/NotoSerifSinhala[wdth,wght].ttf", 1026928, "2b0df6b8bde56d3b934ba89fada82486b1ec50ee06842c81be36496f8c9b5ac9"),
] };
static SYRIAC: Pack = Pack { family: "Noto Sans Syriac", files: &[
    font(GOOGLE, "ofl/notosanssyriac/NotoSansSyriac[wght].ttf", 171996, "775585cc3c12877115d588f70af3aa140c78cb440f9d42c98273bf05bed3f6b1"),
] };
static TAMIL: Pack = Pack { family: "Noto Serif Tamil", files: &[
    font(GOOGLE, "ofl/notoseriftamil/NotoSerifTamil[wdth,wght].ttf", 420124, "4b10fe56ee22907a80136c16dbe386ee20f3bf116332b35128bb35eeb775d91e"),
] };
static TC: Pack = Pack { family: "Noto Serif TC", files: &[
    font(GOOGLE, "ofl/notoseriftc/NotoSerifTC[wght].ttf", 16851596, "0077e18f57c6908f4a000969880940bdb0dad057c0e8d98b49dc364c3d1b09c6"),
] };
static TELUGU: Pack = Pack { family: "Noto Serif Telugu", files: &[
    font(GOOGLE, "ofl/notoseriftelugu/NotoSerifTelugu[wght].ttf", 543100, "32210d8d514d9aad43bf927fbd47c7e3066ee6a20c0258678f2ee45915012a26"),
] };
static THAANA: Pack = Pack { family: "Noto Sans Thaana", files: &[
    font(GOOGLE, "ofl/notosansthaana/NotoSansThaana[wght].ttf", 114724, "a296795c892a9ec2b0f4d3af315568506ef9fd55920386170992d3935d8866ca"),
] };
static THAI: Pack = Pack { family: "Noto Serif Thai", files: &[
    font(GOOGLE, "ofl/notoserifthai/NotoSerifThai[wdth,wght].ttf", 292188, "34a7ad11647c845303aabdde639059806c56b84719e5d2ceb28eb038711bdf53"),
] };
static TIBETAN: Pack = Pack { family: "Noto Serif Tibetan", files: &[
    font(GOOGLE, "ofl/notoseriftibetan/NotoSerifTibetan[wght].ttf", 2063504, "060ec022b04c306de3f58d051fb0e1cf81a5b610c5910fbfc43bba154c057cda"),
] };
static TIFINAGH: Pack = Pack { family: "Noto Sans Tifinagh", files: &[
    font(GOOGLE, "ofl/notosanstifinagh/NotoSansTifinagh-Regular.ttf", 117568, "b08755bdee9835ebbca1095460e36a9e2f3ae396919fd0fa2377d9b4a3388f7e"),
] };

/// The languages offered, by name. Latin, Greek and Cyrillic are not here: the
/// fonts in the binary cover them.
pub static LANGUAGES: &[Language] = &[
    Language { key: "am", name: "Amharic", font: &ETHIOPIC },
    Language { key: "ar", name: "Arabic", font: &NASKH_ARABIC },
    Language { key: "hy", name: "Armenian", font: &ARMENIAN },
    Language { key: "as", name: "Assamese", font: &BENGALI },
    Language { key: "bn", name: "Bengali", font: &BENGALI },
    Language { key: "my", name: "Burmese", font: &MYANMAR },
    Language { key: "yue", name: "Cantonese", font: &HK },
    Language { key: "chr", name: "Cherokee", font: &CHEROKEE },
    Language { key: "zh-hans", name: "Chinese (Simplified)", font: &SC },
    Language { key: "zh-hant", name: "Chinese (Traditional)", font: &TC },
    Language { key: "dv", name: "Dhivehi", font: &THAANA },
    Language { key: "ka", name: "Georgian", font: &GEORGIAN },
    Language { key: "gu", name: "Gujarati", font: &GUJARATI },
    Language { key: "he", name: "Hebrew", font: &HEBREW },
    Language { key: "hi", name: "Hindi", font: &DEVANAGARI },
    Language { key: "iu", name: "Inuktitut", font: &CANADIAN_ABORIGINAL },
    Language { key: "ja", name: "Japanese", font: &JP },
    Language { key: "kn", name: "Kannada", font: &KANNADA },
    Language { key: "km", name: "Khmer", font: &KHMER },
    Language { key: "ko", name: "Korean", font: &KR },
    Language { key: "ckb", name: "Kurdish (Sorani)", font: &NASKH_ARABIC },
    Language { key: "lo", name: "Lao", font: &LAO },
    Language { key: "ml", name: "Malayalam", font: &MALAYALAM },
    Language { key: "mr", name: "Marathi", font: &DEVANAGARI },
    Language { key: "ne", name: "Nepali", font: &DEVANAGARI },
    Language { key: "nqo", name: "N'Ko", font: &NKO },
    Language { key: "or", name: "Odia", font: &ORIYA },
    Language { key: "ps", name: "Pashto", font: &NASKH_ARABIC },
    Language { key: "fa", name: "Persian", font: &NASKH_ARABIC },
    Language { key: "pa", name: "Punjabi", font: &GURMUKHI },
    Language { key: "sa", name: "Sanskrit", font: &DEVANAGARI },
    Language { key: "sd", name: "Sindhi", font: &NASKH_ARABIC },
    Language { key: "si", name: "Sinhala", font: &SINHALA },
    Language { key: "syr", name: "Syriac", font: &SYRIAC },
    Language { key: "zgh", name: "Tamazight", font: &TIFINAGH },
    Language { key: "ta", name: "Tamil", font: &TAMIL },
    Language { key: "te", name: "Telugu", font: &TELUGU },
    Language { key: "th", name: "Thai", font: &THAI },
    Language { key: "bo", name: "Tibetan", font: &TIBETAN },
    Language { key: "ti", name: "Tigrinya", font: &ETHIOPIC },
    Language { key: "ur", name: "Urdu", font: &NASTALIQ_URDU },
    Language { key: "ug", name: "Uyghur", font: &NASKH_ARABIC },
    Language { key: "yi", name: "Yiddish", font: &HEBREW },
];

/// The music fonts offered. Bravura is not here: it is in the binary.
pub static MUSIC_FONTS: &[MusicFont] = &[
    MusicFont {
        key: "leland",
        name: "Leland",
        summary: "MuseScore's default, after Leland Smith's SCORE; with Edwin, its text font",
        pack: Pack {
            family: "Leland",
            files: &[
                font(LELAND, "Leland.otf", 89132, "293788a40584b1908e3a0f219833f6a13e9a1aaf671e08fd26ad18fad2631b35"),
                metadata(LELAND, "leland_metadata.json", 150602, "41a3dcd41aac3e0512aaceacec6147a4fcb8bae6002bbab6c1055987c5f84f79"),
                font(MUSESCORE, "fonts/edwin/Edwin-Roman.otf", 120408, "edf9bddcdf7a62d0d799151d863556cf5e0958ad0a01e9f1d46afbaaa5a36e1c"),
                font(MUSESCORE, "fonts/edwin/Edwin-Italic.otf", 122520, "07fb34383b545f162603513798d11fd27382a562d512535ac652a32ffbc8692f"),
                font(MUSESCORE, "fonts/edwin/Edwin-Bold.otf", 121404, "3cb6aebf02120af63c4b49cce8e653fb77e584961425a181485b77c6ad38d81c"),
                font(MUSESCORE, "fonts/edwin/Edwin-BdIta.otf", 123632, "611c3974acb6d23f60e1214b543475436da9849c44cd839a04b75b19c042d0f1"),
            ],
        },
    },
    MusicFont {
        key: "petaluma",
        name: "Petaluma",
        summary: "handwritten, after the Real Book; with Petaluma Script for the text",
        pack: Pack {
            family: "Petaluma",
            files: &[
                font(PETALUMA, "redist/otf/Petaluma.otf", 397440, "33e43610a2a753985b19a9e7bd83dd93aa789f749db7dbed84d3b7f75348d993"),
                font(PETALUMA, "redist/otf/PetalumaScript.otf", 193560, "3b4be972cc9f857a7c1019ff49cd07cb083d5cc99058c0fb8563897fc75c32c8"),
                metadata(PETALUMA, "redist/petaluma_metadata.json", 369544, "5f8e67c8b6e2a9d6f16f933307903149957a9335b8b1577f056daa9564f7bed1"),
            ],
        },
    },
    MusicFont {
        key: "emmentaler",
        name: "Emmentaler (MScore)",
        summary: "LilyPond's font, in MuseScore's SMuFL version, called MScore",
        pack: Pack {
            family: "MScore",
            files: &[
                font(MUSESCORE, "fonts/mscore/MScore.otf", 168000, "15233615956e93f9f5295b8a6602a5add1216f462c03a6b6852255e135f16336"),
                metadata(MUSESCORE, "fonts/mscore/metadata.json", 110324, "7f6646e640ff5e0d601c08cd60c6eb04bfef187a174ae286e620d667ba747f7a"),
            ],
        },
    },
    MusicFont {
        key: "finale-maestro",
        name: "Finale Maestro",
        summary: "the classic Finale look",
        pack: Pack {
            family: "Finale Maestro",
            files: &[
                font(MUSESCORE, "fonts/finalemaestro/FinaleMaestro.otf", 280952, "cdc6db8f7549df8b78014c2657f228b3f0e90666c1b8282f205a1ee907c7d60b"),
                metadata(MUSESCORE, "fonts/finalemaestro/FinaleMaestro.json", 385983, "6764d2e4913c9bdda22a3f3eebed042c87ffd3ac003532ab3692d44caff634da"),
            ],
        },
    },
    MusicFont {
        key: "finale-broadway",
        name: "Finale Broadway",
        summary: "handwritten Broadway copyist style; with Finale Broadway Text",
        pack: Pack {
            family: "Finale Broadway",
            files: &[
                font(MUSESCORE, "fonts/finalebroadway/FinaleBroadway.otf", 77564, "f8c325518258fa621ac9de80d9068b702c876687b807da94889bc0aa85b282e0"),
                font(MUSESCORE, "fonts/finalebroadway/FinaleBroadwayText.otf", 64544, "9d861522cf6832349b81b5a6663d6e9788d33503791e3cce772a8f76c63372db"),
                metadata(MUSESCORE, "fonts/finalebroadway/FinaleBroadway.json", 60792, "fe8dda177feb95916e108790b5e16fc6ba17dc06b2cfa8436664b334ee324cf6"),
            ],
        },
    },
    MusicFont {
        key: "musejazz",
        name: "MuseJazz",
        summary: "handwritten jazz charts; with MuseJazz Text",
        pack: Pack {
            family: "MuseJazz",
            files: &[
                font(MUSESCORE, "fonts/musejazz/MuseJazz.otf", 133744, "8cae35be929e6a61e9519887af7f1ff8b80d1d8b882814e5fbf910f008bd4c2b"),
                font(MUSESCORE, "fonts/musejazz/MuseJazzText.otf", 217872, "fd465faeb8df396327ad6d1f30d4deca1a0b079db757617d207aa61b85e7c3a7"),
                metadata(MUSESCORE, "fonts/musejazz/metadata.json", 115459, "7c2aa3ca71883d2be5656bd09bbadb0d5a4e450488494186d1da57a38c427932"),
            ],
        },
    },
    MusicFont {
        key: "leipzig",
        name: "Leipzig",
        summary: "Verovio's default, a traditional engraved look",
        pack: Pack {
            family: "Leipzig",
            files: &[
                font(LEIPZIG, "Leipzig.otf", 137912, "6472fd92527a2124ef37743793010ec91b8ec85f1a5e43f08fa65a786be26666"),
                metadata(LEIPZIG, "leipzig_metadata.json", 179050, "15d5e61ab634b492720e9613e6e6866153c8035fe72feb354ad564219838735c"),
            ],
        },
    },
    MusicFont {
        key: "sebastian",
        name: "Sebastian",
        summary: "a traditional engraved look",
        pack: Pack {
            family: "Sebastian",
            files: &[
                font(SEBASTIAN, "fonts/Sebastian.otf", 172004, "661ff0227af5816ffba947e432365d7c3d42a23a28793a70b3db1eda6a3d027b"),
                metadata(SEBASTIAN, "fonts/Sebastian.json", 282430, "b659c1e3bc10e416bb9ad7763d6dca7a50c8e523b2224138002813f65f69f34d"),
            ],
        },
    },
    MusicFont {
        key: "gootville",
        name: "Gootville",
        summary: "rounded and bold, after LilyPond's Gonville",
        pack: Pack {
            family: "Gootville",
            files: &[
                font(MUSESCORE, "fonts/gootville/Gootville.otf", 40612, "43fac30a9607ad3d6bc7501c351c763fa9c0a9ed3f5a5fc5c3a09213c56263b0"),
                metadata(MUSESCORE, "fonts/gootville/metadata.json", 180494, "dd21bb5e57dd1b2104699e82110719545576befbf1a08920727c12900f8a8a74"),
            ],
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices() {
        let list = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let keys = |s: &[&str]| parse_any(&list(s)).map(|(l, m)| l.iter().map(|l| l.key).chain(m.iter().map(|m| m.key)).collect::<Vec<_>>());
        assert_eq!(keys(&["Japanese", "leland,ar"]).unwrap(), ["ja", "ar", "leland"]);
        assert_eq!(keys(&["Noto Serif Hebrew", "MScore"]).unwrap(), ["he", "emmentaler"]);
        assert!(keys(&["klingon"]).is_err());
    }

    #[test]
    fn languages_of_characters() {
        let keys = |t| {
            let n = languages_for(t);
            (n.languages.iter().map(|l| l.key).collect::<Vec<_>>(), n.han.iter().map(|l| l.key).collect::<Vec<_>>(), n.unknown)
        };
        assert_eq!(keys("日本の歌"), (vec!["ja"], vec![], String::new()));
        assert_eq!(keys("月光"), (vec![], vec!["zh-hans", "zh-hant", "ja"], String::new()));
        assert_eq!(keys("שלום مرحبا"), (vec!["he", "ar"], vec![], " ".into()));
        assert_eq!(keys("🎻").2, "🎻");
        for b in BLOCKS.windows(2) {
            assert!(b[0].1 < b[1].0, "{:X} is out of order", b[1].0);
        }
        for (_, _, key) in BLOCKS {
            assert!(LANGUAGES.iter().any(|l| l.key == *key), "{key}");
        }
    }

    /// A file is put in place once it is whole, and not fetched again.
    #[test]
    fn installs_a_file_once() {
        static FILE: FontFile = font("x/y/z", "a.otf", 3, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let dir = std::env::temp_dir().join(format!("rastrum-font-{}-{}", env!("CARGO_PKG_NAME"), std::process::id()));
        let d = Download { file: &FILE, dst: dir.join("fonts/a.otf") };
        let write = |text: &'static str| move |_: &str, to: &Path| std::fs::write(to, text).map_err(|e| e.to_string());
        if !cfg!(windows) {
            assert!(d.install(&write("abd")).unwrap_err().contains("damaged"));
            assert_eq!(std::fs::read_dir(dir.join("fonts")).unwrap().count(), 0);
            assert_eq!(d.install(&write("abc")), Ok(true));
            assert_eq!(d.install(&|_, _| Err("fetched again".into())), Ok(false));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn languages_share_fonts() {
        let list = parse_any(&["hi".into(), "mr".into(), "ja".into()]).unwrap().0;
        let families: Vec<_> = language_packs(&list).iter().map(|p| p.family).collect();
        assert_eq!(families, ["Noto Serif Devanagari", "Noto Serif JP"]);
    }

    #[test]
    fn catalogue_is_sound() {
        for w in LANGUAGES.windows(2) {
            let name = |l: &Language| l.name.to_lowercase().replace('\'', "");
            assert!(name(&w[0]) < name(&w[1]), "{} is out of order", w[1].name);
        }
        for m in MUSIC_FONTS {
            assert_eq!(m.pack.files.iter().filter(|f| f.kind == Kind::Metadata).count(), 1, "{}", m.key);
        }
        for f in LANGUAGES.iter().flat_map(|l| l.font.files).chain(MUSIC_FONTS.iter().flat_map(|m| m.pack.files)) {
            assert_eq!(f.sha256.len(), 64);
            assert!(!f.url().contains(['[', ']', ' ', ',']), "{}", f.url());
        }
    }
}
