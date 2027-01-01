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
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n\n#part(${6:flute})[\n  ${0:c4 d e f | g1 |.}\n]\n",
    },
    Template {
        id: "piano",
        title: "Piano",
        doc: "A piano score: two staves, with dynamics between them.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:96})[${7:Moderato}]\n\n#part(piano)[\n  #staff[ ${0:c4 d e f | g1 |.} ]\n  #staff[ c1 | c1 |. ]\n]\n",
    },
    Template {
        id: "satb",
        title: "Choir (SATB)",
        doc: "Soprano, alto, tenor and bass, each with lyrics.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n\n#part(soprano)[ ${0:e4 e d d | c b c2 |.}\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(alto)[ c4 c b b | g g g2 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(tenor)[ g4 g g g | e d e2 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n#part(bass)[ c4 c g g | c g c2 |.\n  #lyrics[ Glo- ri- a in ex- cel- sis ] ]\n",
    },
    Template {
        id: "string-quartet",
        title: "String quartet",
        doc: "Two violins, viola and cello.",
        snippet: "#set info(title: [${1:String Quartet}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:72})[${7:Adagio}]\n\n#part(violin1, name: \"Violin I\", short: \"Vln. I\")[ ${0:g'2 e | c1 |.} ]\n#part(violin2, name: \"Violin II\", short: \"Vln. II\")[ e2 c | g1 |. ]\n#part(viola, short: \"Vla.\")[ c2 g | e1 |. ]\n#part(cello, short: \"Vc.\")[ c2 c | c1 |. ]\n",
    },
    Template {
        id: "lead-sheet",
        title: "Lead sheet",
        doc: "A melody with chord symbols, four bars to a system.",
        snippet: "#set layout(template: \"lead-sheet\")\n#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n\n#chords[ ${6:C} s1 F s1 G7 s1 C s1 ]\n#part(voice)[\n  ${0:e4 d c d | e e e2 | d4 d d2 | c1 |.}\n]\n",
    },
    Template {
        id: "work",
        title: "Work in movements",
        doc: "A work in several movements, each with its own music.",
        snippet: "#set info(title: [${1:Suite}], composer: [${2:Composer}])\n\n#movement(${3:prelude}, title: \"${4:Prelude}\")[\n  #meter(4/4)\n  #part(${5:cello})[ ${0:c4 d e f | g1 |.} ]\n]\n\n#movement(${6:minuet}, title: \"${7:Minuet}\")[\n  #meter(3/4)\n  #part(${5:cello})[ g2. | c2. |. ]\n]\n",
    },
    Template {
        id: "voice-piano",
        title: "Voice and piano",
        doc: "A song: a voice with lyrics, over a piano.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:80})[${7:Andante}]\n\n#part(voice)[ ${0:e,4 d c d | e1 |.}\n  #lyrics[ Here are words to sing ] ]\n#part(piano)[\n  #staff[ <c e>2 <b d> | <c e>1 |. ]\n  #staff[ c2 g | c1 |. ]\n]\n",
    },
    Template {
        id: "rock-band",
        title: "Rock or pop band",
        doc: "Vocals with lyrics and chord symbols, guitar, bass and drums.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:120})[${7:Driving}]\n\n#chords[ C s1 G s1 ]\n#part(voice, name: \"Vocals\", short: \"Voc.\")[ ${0:e,4 d c d | e1 |.}\n  #lyrics[ Here are words to sing ] ]\n#part(electric-guitar)[ <c g' c>4 r8 <c g' c> r2 | <g d' g>1 |. ]\n#part(bass-guitar)[ c8 c c c c c c c | g1 |. ]\n#part(drums)[\n  #voices[ hh8 hh <hh sn> hh hh hh <hh sn> hh | cr1 |. ][ bd4 r bd r | bd1 |. ]\n]\n",
    },
    Template {
        id: "jazz-combo",
        title: "Jazz combo",
        doc: "Trumpet and saxophone over piano, bass and drums, with chord symbols.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:132})[${7:Medium swing}]\n\n#part(trumpet)[ ${0:d,4 f a g | e1 |.} ]\n#part(tenor-sax)[ r1 | r1 |. ]\n#part(piano)[\n  #staff[ #chords[ Dm7 s2 G7 s2 Cmaj7 s1 ] <f a c>2 <f a b> | <e g b>1 |. ]\n  #staff[ d2 g, | c1 |. ]\n]\n#part(double-bass)[ d4 f g g, | c1 |. ]\n#part(drums)[\n  #voices[ rd4 rd8 rd rd4 rd8 rd | rd1 |. ][ bd4 hhp bd hhp | bd1 |. ]\n]\n",
    },
    Template {
        id: "concert-band",
        title: "Concert band",
        doc: "Woodwinds, saxophones, brass and percussion.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:100})[${7:Allegro}]\n\n#part(flute)[ ${0:c4 d e f | g1 |.} ]\n#part(oboe)[ r1 | r1 |. ]\n#part(clarinet)[ r1 | r1 |. ]\n#part(bass-clarinet)[ r1 | r1 |. ]\n#part(bassoon)[ r1 | r1 |. ]\n#part(alto-sax)[ r1 | r1 |. ]\n#part(tenor-sax)[ r1 | r1 |. ]\n#part(baritone-sax)[ r1 | r1 |. ]\n#part(horn)[ r1 | r1 |. ]\n#part(trumpet)[ r1 | r1 |. ]\n#part(trombone)[ r1 | r1 |. ]\n#part(euphonium)[ r1 | r1 |. ]\n#part(tuba)[ r1 | r1 |. ]\n#part(timpani)[ r1 | r1 |. ]\n#part(drums, name: \"Percussion\", short: \"Perc.\")[ r1 | r1 |. ]\n",
    },
    Template {
        id: "orchestra",
        title: "Orchestra",
        doc: "Woodwinds, brass, timpani and strings.",
        snippet: "#set info(title: [${1:Title}], composer: [${2:Composer}])\n#key(${3:C})\n#meter(${5:4/4})\n#tempo(4=${6:100})[${7:Allegro}]\n\n#part(flute)[ ${0:c4 d e f | g1 |.} ]\n#part(oboe)[ r1 | r1 |. ]\n#part(clarinet)[ r1 | r1 |. ]\n#part(bassoon)[ r1 | r1 |. ]\n#part(horn)[ r1 | r1 |. ]\n#part(trumpet)[ r1 | r1 |. ]\n#part(trombone)[ r1 | r1 |. ]\n#part(tuba)[ r1 | r1 |. ]\n#part(timpani)[ r1 | r1 |. ]\n#part(violin1, name: \"Violin I\", short: \"Vln. I\")[ r1 | r1 |. ]\n#part(violin2, name: \"Violin II\", short: \"Vln. II\")[ r1 | r1 |. ]\n#part(viola)[ r1 | r1 |. ]\n#part(cello)[ r1 | r1 |. ]\n#part(double-bass)[ r1 | r1 |. ]\n",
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
                Ok(o) => assert!(o.diagnostics.is_empty(), "{}: {:?}", t.id, o.diagnostics),
                Err(d) => panic!("{}: {}\n{src}", t.id, d.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join("; ")),
            }
        }
    }
}
