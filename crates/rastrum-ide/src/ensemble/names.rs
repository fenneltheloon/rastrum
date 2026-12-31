//! What the shorthand calls the instruments.

use std::collections::HashMap;
use std::sync::LazyLock;

use rastrum_core::instruments::INSTRUMENTS;

/// Abbreviations and names besides those of the instrument table, without
/// accents and in small letters. Those of Boosey & Hawkes, Chester Novello
/// and Daniels, and common ones of bands and theatres.
const NAMES: &[(&str, &[&str])] = &[
    ("piccolo", &["pic", "pc"]),
    ("flute", &["flt", "flauto", "flauti", "flote", "floten"]),
    ("alto-flute", &["afl", "aflt", "a fl", "alto fl", "flute in g"]),
    ("bass-flute", &["bfl", "bflt", "bass fl"]),
    ("oboe", &["hautbois", "oboi", "oboen"]),
    ("oboe-d-amore", &["obda", "oboe damore", "oboe d amore", "ob d amore", "obdam"]),
    ("english-horn", &["ca", "cora", "cor a", "cor ang", "coranglais", "enghn", "eng hn", "eng horn", "ehn", "e hn", "corno inglese", "englischhorn"]),
    ("clarinet", &["clt", "clar", "bbcl", "clarinet in bb", "bb clarinet", "cl in bb", "cl bb", "clarinetto", "clarinetti", "klarinette", "klarinetten"]),
    ("clarinet-a", &["acl", "clarinet in a", "a clarinet", "cl in a", "cl a", "cla"]),
    ("clarinet-eb", &["ebcl", "eb cl", "e flat clarinet", "eflat clarinet", "clarinet in eb", "eb clarinet", "cl in eb", "cl eb", "escl", "piccolo clarinet"]),
    ("alto-clarinet", &["altocl", "alto cl", "alcl"]),
    ("bass-clarinet", &["bscl", "b cl", "bass cl", "bassklarinette"]),
    ("contra-alto-clarinet", &["cacl", "contra alto clarinet", "contralto clarinet", "contra alto cl"]),
    ("contrabass-clarinet", &["cbcl", "cbscl", "dbcl", "cb cl", "contrabass cl"]),
    ("bassoon", &["bn", "bssn", "bsson", "fg", "fagotto", "fagotti", "fagotte"]),
    ("contrabassoon", &["cbn", "dbn", "dbsn", "cb bsn", "contra bassoon", "double bassoon", "dbl bsn", "contra", "cfg", "kfg", "kontrafagott", "contrafagotto"]),
    ("recorder", &["rec"]),
    ("soprano-sax", &["ssax", "sopsax", "sop sax", "ssx", "s sax", "soprano sax"]),
    ("alto-sax", &["asax", "altosax", "asx", "a sax", "alto sax"]),
    ("tenor-sax", &["tsax", "tensax", "tsx", "t sax", "tenor sax"]),
    ("baritone-sax", &["barsax", "barisax", "bar sax", "bsax", "bsx", "bari sax", "baritone sax", "bari"]),
    ("bass-sax", &["basssax", "bassax"]),
    ("horn", &["hrn", "horn in f", "f horn", "cor", "cors", "corno", "corni", "horner", "fhn"]),
    ("trumpet", &["trp", "trpt", "tp", "trumpet in bb", "bb trumpet", "tromba", "trombe", "trompete", "trompeten", "trompette"]),
    ("trumpet-c", &["tptc", "ctpt", "tpt in c", "trumpet in c", "c trumpet", "tpt c", "c tpt"]),
    ("piccolo-trumpet", &["pictpt", "picctpt", "picc tpt", "ptpt"]),
    ("cornet", &["cnt", "crt", "cort", "cornetto", "cornetti", "cornet in bb", "bb cornet"]),
    ("soprano-cornet", &["sop cornet", "sopcnt", "sop cnt", "eb cornet", "soprano cornet in eb"]),
    ("flugelhorn", &["flg", "flgh", "flghn", "fgh", "flug", "flugelhorn in bb", "flugel horn"]),
    ("tenor-horn", &["thn", "tenor hn", "eb horn", "eb tenor horn"]),
    ("trombone", &["trb", "trbn", "tb", "tromboni", "posaune", "posaunen", "pos", "tenor trombone", "ttbn"]),
    ("bass-trombone", &["btrb", "bstbn", "b tbn", "bass tbn", "bass trb"]),
    ("contrabass-trombone", &["cbtbn", "cb tbn", "contrabass tbn"]),
    ("euphonium", &["eup", "euphonium in c", "baritone bc"]),
    ("euphonium-tc", &["euph tc"]),
    ("baritone-tc", &["bari tc", "bar tc", "baritone in bb"]),
    ("trombone-tc", &["tbn tc", "trombone in bb"]),
    ("tuba-eb", &["bass in eb", "eb tuba"]),
    ("tuba-bb", &["bass in bb", "bb tuba", "bbb bass"]),
    ("tuba", &["tu", "tub"]),
    ("timpani", &["tmp", "timps", "timb", "timbales chromatiques", "kettledrums", "pauken", "pk", "timpanist"]),
    ("percussion", &["percs", "percussionist", "perc player", "batterie", "schlagzeug", "schlzg"]),
    ("drums", &["dr", "drs", "drum", "dms", "drum set", "drum kit", "ds"]),
    ("snare-drum", &["side drum"]),
    ("bass-drum", &["gc"]),
    ("glockenspiel", &["glsp", "gsp"]),
    ("xylophone", &["xyl"]),
    ("vibraphone", &["vbp"]),
    ("tubular-bells", &["tbells", "t bells", "bells"]),
    ("harp", &["hrp", "hfe", "harfe", "arpa", "harpe"]),
    ("celesta", &["celeste", "clst"]),
    ("piano", &["pft", "pianoforte", "klavier", "klav", "pn"]),
    ("harpsichord", &["hpd", "hps", "hpschd", "hpscd", "cemb", "clavecin", "continuo", "cont"]),
    ("electric-piano", &["epf", "epno", "e piano"]),
    ("keyboard", &["kbd", "kb", "kybd", "keybd", "key", "kbds"]),
    ("synth", &["syn", "synthesiser"]),
    ("accordion", &["accdn", "accord", "akk"]),
    ("violin", &["vl", "vlns", "violino", "violini", "violine", "violinen", "violon", "violons"]),
    ("viola", &["vle", "vas", "viole", "bratsche", "bratschen"]),
    ("cello", &["vcl", "vcello", "vlc", "violoncelle", "violoncelli", "celli"]),
    ("double-bass", &["dbs", "dbass", "d bass", "string bass", "stbass", "str bass", "kb bass", "kontrabass", "contrabbasso", "contrebasse", "acoustic bass", "upright bass", "sbass"]),
    ("guitar", &["guit", "git", "acoustic guitar", "classical guitar", "agtr"]),
    ("electric-guitar", &["elgtr", "e gtr", "elec gtr", "elec guitar", "electric gtr"]),
    ("bass-guitar", &["bgtr", "ebass", "elbass", "e bass", "elec bass", "electric bass", "bass gtr"]),
    ("mandolin", &["mdn", "mandoline"]),
    ("soprano", &["soprano voice"]),
    ("mezzo-soprano", &["mez", "mzs", "ms", "mezzo soprano"]),
    ("alto", &["alto voice", "altus"]),
    ("countertenor", &["ct", "counter tenor"]),
    ("tenor", &["ten", "tenor voice"]),
    ("baritone", &["baritone voice"]),
    ("bass", &["bass voice", "bs voice"]),
    ("voice", &["vocal", "vocalist", "singer", "vce", "lead vocals"]),
];

/// Instruments publishers list that Rastrum does not have.
const MISSING: &[&str] = &[
    "wagner tuba", "wtuba", "ttuba", "tenor tuba", "heckelphone", "hph", "heck", "bass oboe", "cimbasso", "basset horn", "bshn", "bassethorn", "d clarinet", "dcl", "c clarinet",
    "bass trumpet", "btpt", "alto trombone", "atbn", "ondes martenot", "ondes", "tape", "electronics", "elec", "narrator", "speaker", "mellophone", "sousaphone", "saxhorn", "ophicleide",
];

/// One spelling for each name: small letters, no accents, one space.
pub(super) fn plain(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        out.push(match c {
            '♭' => 'b',
            'à'..='å' => 'a',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ò'..='ö' => 'o',
            'ù'..='ü' => 'u',
            '\'' | '’' | '-' | '_' | ' ' => {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
                continue;
            }
            c => c,
        });
    }
    // `B-flat`, `E flat`.
    out.trim_end().replace("b flat", "bb").replace("e flat", "eb").replace("bflat", "bb").replace("eflat", "eb")
}

pub(super) enum Found {
    Id(&'static str),
    /// Known by name, but not in the instrument table.
    Missing,
}

/// The instrument of a name in its plain form, and if `plural` also with an `s`
/// more.
pub(super) fn find(name: &str, plural: bool) -> Option<Found> {
    // The names here, then ids and aliases of the table, then its names.
    static KNOWN: LazyLock<HashMap<String, Option<&'static str>>> = LazyLock::new(|| {
        let table = || INSTRUMENTS.iter().filter(|i| !i.is_sketch());
        let mut m: HashMap<String, Option<&'static str>> = table().map(|i| (plain(i.name), Some(i.id))).collect();
        m.extend(table().flat_map(|i| i.aliases.iter().map(|a| (plain(a), Some(i.id)))));
        m.extend(table().map(|i| (plain(i.id), Some(i.id))));
        m.extend(MISSING.iter().map(|n| (n.to_string(), None)));
        m.extend(NAMES.iter().flat_map(|(id, names)| names.iter().map(|n| (n.to_string(), Some(*id)))));
        m
    });
    let exact = |n: &str| KNOWN.get(n).map(|id| id.map_or(Found::Missing, Found::Id));
    // In the list of a band, `bass drums` are two players.
    if !plural || name == "bass drums" {
        return exact(name);
    }
    exact(name).or_else(|| name.strip_suffix('s').filter(|n| n.len() > 1).and_then(exact)).or_else(|| name.strip_suffix("es").filter(|n| n.len() > 2).and_then(exact))
}

/// The instrument a name most likely stands for, for "did you mean".
pub(super) fn suggest(name: &str) -> Option<&'static str> {
    rastrum_core::instruments::suggest(&name.replace(' ', "-"))
}

/// The shortest name [`super::write()`] gives an instrument.
pub(super) fn short(id: &'static str) -> &'static str {
    match id {
        "piccolo" => "picc",
        "alto-flute" => "afl",
        "bass-flute" => "bfl",
        "flute" => "fl",
        "oboe" => "ob",
        "oboe-d-amore" => "obda",
        "english-horn" => "corA",
        "clarinet" => "cl",
        "clarinet-a" => "clA",
        "clarinet-eb" => "Ebcl",
        "alto-clarinet" => "altocl",
        "bass-clarinet" => "bcl",
        "contrabass-clarinet" => "cbcl",
        "bassoon" => "bn",
        "contrabassoon" => "cbn",
        "soprano-sax" => "ssax",
        "alto-sax" => "asax",
        "tenor-sax" => "tsax",
        "baritone-sax" => "barsax",
        "horn" => "hn",
        "trumpet" => "tpt",
        "trumpet-c" => "tptC",
        "piccolo-trumpet" => "pictpt",
        "cornet" => "cnt",
        "flugelhorn" => "flg",
        "trombone" => "tbn",
        "bass-trombone" => "btbn",
        "contrabass-trombone" => "cbtbn",
        "euphonium" => "euph",
        "tuba" => "tba",
        "timpani" => "timp",
        "percussion" => "perc",
        "glockenspiel" => "glock",
        "vibraphone" => "vib",
        "marimba" => "mar",
        "xylophone" => "xyl",
        "harp" => "hp",
        "celesta" => "cel",
        "piano" => "pf",
        "organ" => "org",
        "harpsichord" => "hpd",
        "keyboard" => "kbd",
        "violin" => "vn",
        "viola" => "va",
        "cello" => "vc",
        "double-bass" => "db",
        "bass" => "bass voice",
        "guitar" => "acoustic guitar",
        "electric-guitar" => "egtr",
        "bass-guitar" => "ebass",
        id => id,
    }
}
