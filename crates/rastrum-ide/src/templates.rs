//! Starting points for new scores, offered as completions at the top of a
//! file and by the editors' "new score" commands. Each is an LSP snippet:
//! `${1:Title}` is a placeholder the editor lets you tab through.

/// A score template.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Template {
    /// Short id: `piano`.
    pub id: &'static str,
    pub title: &'static str,
    pub doc: &'static str,
    /// The text, as an LSP snippet.
    pub snippet: &'static str,
}

pub const TEMPLATES: &[Template] = &[
    Template {
        id: "melody",
        title: "Single staff",
        doc: "One instrument on one staff: a melody, an exercise, a part.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:c}, ${4:major})\n#time(${5:4/4})\n\n#part(${6:flute})[\n  ${0:c'4 d e f | g1 |.}\n]\n",
    },
    Template {
        id: "piano",
        title: "Piano",
        doc: "A piano score: two staves, with dynamics between them.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:c}, ${4:major})\n#time(${5:4/4})\n#tempo(4=${6:96})[${7:Moderato}]\n\n#part(piano)[\n  #staff[ ${0:c''4 d e f | g1 |.} ]\n  #staff[ c1 | c1 |. ]\n]\n",
    },
    Template {
        id: "satb",
        title: "Choir (SATB)",
        doc: "Soprano, alto, tenor and bass, each with lyrics.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:c}, ${4:major})\n#time(${5:4/4})\n\n#part(soprano)[ ${0:e'4 e d d | c1 |.}\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(alto)[ c'4 c b b | c1 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(tenor)[ g4 g g g | e1 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(bass)[ c4 c g, g | c1 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n",
    },
    Template {
        id: "string-quartet",
        title: "String quartet",
        doc: "Two violins, viola and cello.",
        snippet: "#set info(title: [${1:String Quartet}], composer: [${2:Composer}])\n#key(${3:c}, ${4:major})\n#time(${5:4/4})\n#tempo(4=${6:72})[${7:Adagio}]\n\n#part(violin1, name: \"Violin I\", short: \"Vln. I\")[ ${0:g''2 e | c1 |.} ]\n#part(violin2, name: \"Violin II\", short: \"Vln. II\")[ e''2 c | g1 |. ]\n#part(viola, short: \"Vla.\")[ c'2 g | e1 |. ]\n#part(cello, short: \"Vc.\")[ c2 c | c1 |. ]\n",
    },
    Template {
        id: "lead-sheet",
        title: "Lead sheet",
        doc: "A melody with chord symbols, four bars to a system.",
        snippet: "#set layout(template: \"lead-sheet\")\n#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:c}, ${4:major})\n#time(${5:4/4})\n\n#chords[ \"${6:C}\" s1 \"F\" s1 \"G7\" s1 \"C\" s1 ]\n#part(voice)[\n  ${0:e'4 d c d | e e e2 | d4 d d2 | c1 |.}\n]\n",
    },
    Template {
        id: "work",
        title: "Work in movements",
        doc: "A work in several movements, each with its own music.",
        snippet: "#set info(title: [${1:Suite}], composer: [${2:Composer}])\n\n#movement(${3:prelude}, title: \"${4:Prelude}\")[\n  #time(4/4)\n  #part(${5:cello})[ ${0:c4 d e f | g1 |.} ]\n]\n\n#movement(${6:minuet}, title: \"${7:Minuet}\")[\n  #time(3/4)\n  #part(${5:cello})[ g2. | c2. |. ]\n]\n",
    },
];

/// The template with this id.
pub fn template(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// A snippet as plain text: placeholders replaced by their defaults.
pub fn expand(snippet: &str) -> String {
    let mut out = String::new();
    let mut rest = snippet;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(r) = rest.strip_prefix('{') {
            // `${1:default}`: keep the default (which has no nested braces here).
            let end = r.find('}').unwrap_or(r.len());
            let inner = &r[..end];
            out.push_str(inner.split_once(':').map_or("", |(_, d)| d));
            rest = r.get(end + 1..).unwrap_or("");
        } else {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_engraves() {
        for t in TEMPLATES {
            let src = expand(t.snippet);
            let r = rastrum_core::engrave(&src, &rastrum_core::Options::default());
            match r {
                Ok(o) => assert!(o.diagnostics.iter().all(|d| !d.is_error()), "{}: {:?}", t.id, o.diagnostics),
                Err(d) => panic!("{}: {}\n{src}", t.id, d.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("; ")),
            }
        }
    }
}
