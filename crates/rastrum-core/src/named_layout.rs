//! The layouts a project defines in its `rastrum.toml`: named outputs, each a
//! score or a part score of some of the players.
//!
//! ```toml
//! [layouts.flutes]
//! template = "parts"
//! parts = ["flute1", "flute2"]
//! name = "Flutes 1–2"
//! ```
//!
//! A layout is engraved from the whole project, so its cues read any part,
//! whether or not the layout shows it.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::Options;

/// One `[layouts.<name>]` table.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct NamedLayout {
    /// What the title block calls it: the `instrument` header field.
    pub name: Option<String>,
    /// `score` (the default), `parts`, `lead-sheet` or `blank`.
    pub template: Option<String>,
    /// With the `parts` template: a part score of its own for each player.
    pub per_player: bool,
    /// The labels of the players it shows; `None`: every player, or with
    /// `per_player` everyone whom no other part score shows.
    pub parts: Option<Vec<String>>,
    /// The movements it holds, by handle or number; `None`: all.
    pub movements: Option<Vec<String>>,
    /// `written` or `concert`.
    pub transpose: Option<String>,
    /// Header fields, as `#set info(…)` sets them, in plain text.
    pub info: BTreeMap<String, String>,
    /// Style settings, over the score's own.
    pub style: Map<String, Value>,
}

/// The layouts of a project, by name.
pub type NamedLayouts = BTreeMap<String, NamedLayout>;

/// The layout that changes the full score itself.
pub const SCORE: &str = "score";

impl NamedLayout {
    /// Whether it is a part score: one player's, or one that several share.
    pub fn is_part_score(&self) -> bool {
        self.template.as_deref() == Some("parts")
    }

    /// The layout of one player's part score, of a `per_player` layout.
    pub fn for_player(&self, label: &str) -> NamedLayout {
        NamedLayout { per_player: false, parts: Some(vec![label.to_string()]), ..self.clone() }
    }

    /// Whether it shows the player with this label.
    pub fn shows(&self, label: &str) -> bool {
        self.parts.as_ref().map_or(true, |p| p.iter().any(|x| x == label))
    }

    /// Set the options to engrave this layout. What they already say of the
    /// movements, the transposition and the style wins, as the command line
    /// does over a file.
    pub fn apply(&self, opts: &mut Options) {
        opts.part = None;
        opts.template = Some(self.template.clone().unwrap_or_else(|| "score".into()));
        if let Some(parts) = &self.parts {
            opts.parts = Some(parts.clone());
            opts.parts_by_label = true;
            // One player's: the part score `#set part(@label, …)` is for.
            if let ([one], true) = (&parts[..], self.is_part_score()) {
                (opts.part, opts.template) = (Some(one.clone()), None);
            }
        }
        if opts.movements.is_none() {
            opts.movements.clone_from(&self.movements);
        }
        if opts.transpose.is_none() {
            opts.transpose.clone_from(&self.transpose);
        }
        opts.info.clone_from(&self.info);
        if let Some(name) = &self.name {
            opts.info.insert("instrument".into(), name.clone());
        }
        if !self.style.is_empty() {
            let mut style: Map<String, Value> = crate::style::flatten(&self.style).into_iter().collect();
            style.extend(opts.style.as_object().map(crate::style::flatten).into_iter().flatten());
            opts.style = Value::Object(style);
        }
    }

    /// What is wrong with it, apart from the labels it names (see
    /// [`problem_with_labels`](Self::problem_with_labels)): the key and the
    /// message.
    pub fn problem(&self, name: &str) -> Option<(&'static str, String)> {
        let one_of = |all: &[&str]| all.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) {
            return Some(("", format!("a layout's name is made of letters, digits, `-` and `_`, which `{name}` is not: it names the file")));
        }
        if let Some(t) = self.template.as_deref().filter(|t| !crate::style::TEMPLATES.contains(t)) {
            return Some(("template", format!("there is no template `{t}`: the templates are {}", one_of(crate::style::TEMPLATES))));
        }
        if self.per_player && !self.is_part_score() {
            return Some(("per-player", format!("`per-player` is for part scores: give the layout `{name}` the template `parts`")));
        }
        if self.per_player && self.name.is_some() {
            return Some(("name", "a `per-player` layout is many part scores, each with its player's name: leave out `name`".into()));
        }
        if name == SCORE && self.is_part_score() {
            return Some(("template", "the layout `score` is the full score, so it cannot have the `parts` template: give it another name".into()));
        }
        if self.parts.as_ref().is_some_and(|p| p.is_empty()) {
            return Some(("parts", format!("the layout `{name}` has no parts: name some, or leave out `parts` for all of them")));
        }
        if let Some(t) = self.transpose.as_deref().filter(|t| !["written", "concert"].contains(t)) {
            return Some(("transpose", format!("`transpose` is `written` or `concert`, not `{t}`")));
        }
        if let Some(k) = self.info.keys().find(|k| !crate::rules::INFO_FIELDS.contains(&k.as_str())) {
            return Some(("info", format!("there is no header field `{k}`: the fields are {}", one_of(crate::rules::INFO_FIELDS))));
        }
        let style = Value::Object(self.style.clone());
        if crate::style::flatten(&self.style).iter().any(|(k, _)| k.ends_with("layout.template")) {
            return Some(("style", format!("the template is a setting of the layout itself: write `template` under [layouts.{name}]")));
        }
        crate::Style::resolve(&[&style]).1.into_iter().next().map(|p| ("style", p))
    }

    /// What is wrong with the labels it names, or with its own name, in a
    /// project whose players and movements are these.
    pub fn problem_with_labels(&self, name: &str, labels: &[String], movements: &[Option<String>]) -> Option<(&'static str, String)> {
        for p in self.parts.iter().flatten() {
            if !labels.contains(p) {
                let near = crate::model::closest(p, labels).map(|n| format!("; did you mean `{n}`?")).unwrap_or_default();
                return Some(("parts", format!("the layout `{name}` names the part `{p}`, and no part is labelled `{p}`{near} (the parts are: {})", labels.join(", "))));
            }
        }
        for m in self.movements.iter().flatten() {
            let found = m.parse::<usize>().map_or_else(|_| movements.iter().any(|h| h.as_deref() == Some(m)), |n| (1..=movements.len()).contains(&n));
            if !found {
                return Some(("movements", format!("the layout `{name}` names the movement `{m}`, and there is none with that handle or number")));
            }
        }
        // Their files would be one and the same.
        if labels.iter().any(|l| l == name) && !(self.is_part_score() && !self.per_player && self.shows(name)) {
            return Some(("", format!("the layout `{name}` has the label of a part, so it must be that player's part score: give it `template = \"parts\"` and `parts = [\"{name}\"]`, or another name")));
        }
        None
    }
}

/// What a project gives that lists no layouts, or a score of no project: the
/// full score, and a part score for each player.
pub fn default_layouts() -> NamedLayouts {
    let parts = NamedLayout { template: Some("parts".into()), per_player: true, ..Default::default() };
    NamedLayouts::from([(SCORE.into(), NamedLayout::default()), ("parts".into(), parts)])
}

/// The players that get a part score each from the `per_player` layout `layout`
/// of `layouts`, of those labelled `labels`.
pub fn players_of(layout: &NamedLayout, layouts: &NamedLayouts, labels: &[String]) -> Vec<String> {
    match &layout.parts {
        // (A layout named after a player is that player's part score.)
        Some(p) => labels.iter().filter(|l| p.contains(l) && !layouts.contains_key(*l)).cloned().collect(),
        None => labels.iter().filter(|l| !layouts.values().any(|x| x.is_part_score() && !(x.per_player && x.parts.is_none()) && x.shows(l))).cloned().collect(),
    }
}

/// Whether the main file chooses a template (`#set layout(template: …)`).
pub fn sets_template(src: &str, loader: crate::Loader) -> bool {
    crate::parse(src, loader).doc.style.iter().any(|e| e.key == "layout.template")
}

/// The labels of a project's players and the handles of its movements.
/// `None` if the project has errors.
pub fn project_labels(src: &str, loader: crate::Loader) -> Option<(Vec<String>, Vec<Option<String>>)> {
    let parsed = crate::parse(src, loader);
    if parsed.diags.iter().any(|d| d.is_error()) {
        return None;
    }
    let doc = &parsed.doc;
    let parts = if doc.movements.is_empty() { doc.parts.clone() } else { crate::work::roster(doc) };
    Some((parts.into_iter().map(|p| p.handle).collect(), doc.movements.iter().map(|m| m.handle.as_ref().map(|h| h.0.clone())).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engrave, Output};

    const TRIO: &str = "#set info(title: [Trio])\n#set part(page: (paper: \"a5\"))\n#meter(4/4)\n\
        #part(flute, name: \"Flute\")[ c'1 | #cue(@oboe)[R] | e |. ]\n\
        #part(flute2, instrument: flute, name: \"Flute 2\")[ a1 | R | c |. ]\n\
        #part(oboe, name: \"Oboe\", short: \"Ob.\")[ R | f4 g a b | c1 |. ]\n";

    fn layout(json: Value) -> NamedLayout {
        serde_json::from_value(json).unwrap()
    }

    fn engraved(src: &str, l: &NamedLayout) -> Output {
        let mut opts = Options::default();
        l.apply(&mut opts);
        engrave(src, &opts).unwrap_or_else(|d| panic!("{d:?}"))
    }

    fn texts(o: &Output) -> Vec<&str> {
        o.systems.iter().flat_map(|s| s.texts.iter().map(|t| t.text.as_str())).collect()
    }

    #[test]
    fn a_shared_part_cues_players_it_does_not_show() {
        let l = layout(serde_json::json!({"template": "parts", "parts": ["flute", "flute2"], "name": "Flutes 1–2"}));
        let out = engraved(TRIO, &l);
        assert_eq!(out.parts, ["Flute", "Flute 2"]);
        assert_eq!(out.systems[0].staves.len(), 2);
        assert_eq!(out.header["instrument"], "Flutes 1–2");
        assert_eq!(out.style.layout.template, "parts");
        assert_eq!(out.style.page.size, "a5");
        let t = texts(&out);
        assert!(t.contains(&"Ob.") && t.contains(&"Flute 2"), "{t:?}");
    }

    #[test]
    fn labels_name_one_player_each() {
        // `flute` is the label of one player and the instrument of two.
        let score = engraved(TRIO, &layout(serde_json::json!({"parts": ["flute", "oboe"]})));
        assert_eq!(score.parts, ["Flute", "Oboe"]);
        assert_eq!(score.style.page.size, "auto");
        // One player's layout is that player's part score.
        let src = format!("{TRIO}#set part(@flute, info: (subtitle: [Solo]))\n");
        let one = engraved(&src, &layout(serde_json::json!({"template": "parts", "parts": ["flute"], "style": {"page": {"size": "a4"}}})));
        assert_eq!((one.parts.len(), one.style.page.size.as_str()), (1, "a4"));
        assert_eq!(one.header["subtitle"], "Solo");
    }

    #[test]
    fn a_player_with_nothing_in_a_movement() {
        let src = "#movement(a)[ #part(fl1, name: \"Fl 1\")[ c1 ] #part(fl2, name: \"Fl 2\")[ d1 ] #part(vc)[ e1 ] ]\n\
                   #movement(b)[ #part(fl2)[ c1 ] #part(vc)[ e1 ] ]\n#movement(c)[ #part(vc)[ e1 ] ]\n";
        let l = layout(serde_json::json!({"template": "parts", "parts": ["fl1", "fl2"]}));
        let out = engraved(src, &l);
        assert_eq!(out.header["instrument"], "Fl 1, Fl 2");
        // The third movement is tacet; the second names who plays.
        assert_eq!(out.systems.iter().map(|s| s.staves.len()).collect::<Vec<_>>(), [2, 1]);
        assert!(out.systems[1].texts.iter().any(|t| t.text.starts_with("Fl 2")), "{:?}", out.systems[1].texts);
        assert_eq!(out.movements.len(), 3);
        let l = layout(serde_json::json!({"parts": ["fl2", "vc"], "movements": ["b"]}));
        assert_eq!(engraved(src, &l).movements.len(), 1);
    }

    #[test]
    fn a_layout_shows_the_parts_it_names() {
        // Hidden everywhere else, and unknown labels are errors.
        let src = format!("{TRIO}#show @oboe: none\n");
        assert_eq!(engraved(&src, &layout(serde_json::json!({"parts": ["oboe"]}))).parts, ["Oboe"]);
        let mut opts = Options::default();
        layout(serde_json::json!({"template": "parts", "parts": ["flute", "obo"]})).apply(&mut opts);
        let e = engrave(TRIO, &opts).unwrap_err();
        assert!(e.iter().any(|d| d.code == "E0108" && d.message.contains("@obo")), "{e:?}");
    }

    #[test]
    fn the_host_wins_and_info_is_plain_text() {
        let l = layout(serde_json::json!({"transpose": "concert", "style": {"page.size": "a4", "bar-numbers": {"show": "all"}}, "info": {"subtitle": "No #1"}}));
        let mut opts = Options { style: serde_json::json!({"page.size": "a3"}), transpose: Some("written".into()), ..Default::default() };
        l.apply(&mut opts);
        assert_eq!(opts.transpose.as_deref(), Some("written"));
        let out = engrave(TRIO, &opts).unwrap();
        assert_eq!((out.style.page.size.as_str(), out.style.bar_numbers.show.as_str()), ("a3", "all"));
        assert_eq!(out.header["subtitle"], "No \\#1");
    }

    #[test]
    fn mistakes() {
        let what = |name: &str, json: Value| {
            let l = layout(json);
            let labels = ["flute1", "flute2"].map(String::from);
            l.problem(name).or_else(|| l.problem_with_labels(name, &labels, &[Some("a".into()), None])).map(|(k, m)| format!("{k}: {m}")).unwrap_or_default()
        };
        assert_eq!(what("flutes", serde_json::json!({"template": "parts", "parts": ["flute1", "flute2"], "movements": ["a", "2"]})), "");
        assert_eq!(what("flute1", serde_json::json!({"template": "parts", "parts": ["flute1"]})), "");
        for (name, json, part) in [
            ("a/b", serde_json::json!({}), ": a layout's name"),
            ("x", serde_json::json!({"template": "part"}), "template: there is no template `part`"),
            ("x", serde_json::json!({"per-player": true}), "per-player: "),
            ("score", serde_json::json!({"template": "parts"}), "template: the layout `score`"),
            ("x", serde_json::json!({"parts": []}), "parts: "),
            ("x", serde_json::json!({"parts": ["flute3"]}), "did you mean `flute"),
            ("x", serde_json::json!({"movements": ["3"]}), "movements: "),
            ("x", serde_json::json!({"transpose": "up"}), "transpose: "),
            ("x", serde_json::json!({"info": {"titel": "x"}}), "info: "),
            ("x", serde_json::json!({"style": {"page.sise": "a4"}}), "style: "),
            ("x", serde_json::json!({"style": {"layout": {"template": "parts"}}}), "style: the template"),
            ("flute1", serde_json::json!({}), ": the layout `flute1` has the label"),
        ] {
            assert!(what(name, json.clone()).contains(part), "{name} {json}: {}", what(name, json.clone()));
        }
    }

    #[test]
    fn players_of_a_shared_part_get_none_of_their_own() {
        let l: NamedLayouts = serde_json::from_value(serde_json::json!({
            "flutes": {"template": "parts", "parts": ["a", "b"]},
            "small": {"parts": ["c"]},
            "parts": {"template": "parts", "per-player": true},
        })).unwrap();
        let labels = ["a", "b", "c"].map(String::from);
        assert_eq!(players_of(&l["parts"], &l, &labels), ["c"]);
        // Named, they get both.
        let each = layout(serde_json::json!({"template": "parts", "per-player": true, "parts": ["c", "a"]}));
        assert_eq!(players_of(&each, &l, &labels), ["a", "c"]);
        assert_eq!(players_of(&default_layouts()["parts"], &default_layouts(), &labels), labels);
    }
}
