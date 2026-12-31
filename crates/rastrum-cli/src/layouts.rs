//! The layouts of a project's `rastrum.toml` on the command line and in
//! editors: which one the arguments ask for, what is wrong with them, and
//! where they are written. What a layout is, and how it is engraved, is in
//! [`rastrum_core::named_layout`].

use std::ops::Range;
use std::path::{Path, PathBuf};

use rastrum_core::named_layout::{self, NamedLayout, NamedLayouts, SCORE};

use crate::{overlay, plain_opts, typeset_ras, watch, Args, Project};

/// The layout the arguments ask for: the one of `--layout`; else of `--part`,
/// the layout named after that player or the one with a part score for each;
/// else, for the full score, `score`.
pub fn chosen(args: &Args) -> Option<(String, NamedLayout)> {
    let (layouts, label) = (&args.layouts, args.parts.first());
    let named = |name: &str| layouts.get(name).map(|l| (name.to_string(), l.clone()));
    match (&args.named_layout, label) {
        (Some(name), _) => named(name),
        _ if args.template.is_some() || !args.only.is_empty() => None,
        (None, Some(label)) => named(label).or_else(|| layouts.iter().find(|(_, l)| l.per_player && l.shows(label)).map(|(n, l)| (n.clone(), l.for_player(label)))),
        (None, None) => named(SCORE),
    }
}

/// One file (or a file for each page or movement) that `build` writes.
pub struct Planned {
    pub layout: String,
    pub def: NamedLayout,
    pub file: PathBuf,
}

/// What `rastrum build` writes for a score at `out`, or `rastrum parts` into
/// the folder `parts`: every layout that `rastrum.toml` lists, or without any
/// the full score and a part score for each player. `--layout` and `--part`
/// pick from it.
pub fn plan(args: &Args, project: &Project, out: Option<&Path>, parts: &Path, fmt: &str) -> Result<Vec<Planned>, String> {
    let listed = !args.layouts.is_empty();
    let layouts = if listed { args.layouts.clone() } else { named_layout::default_layouts() };
    let load = |p: &str| project.load(p);
    let labels = if listed { named_layout::project_labels(&project.src, &load).map(|(l, _)| l).ok_or(vec![]) } else { rastrum_core::part_score_labels(&project.src, &load) };
    let labels = match labels {
        Ok(l) => l,
        Err(_) => {
            project.report(&rastrum_core::check_project(&project.src, &load));
            return Err(String::new());
        }
    };
    let one = |name: &str, def: NamedLayout| {
        let file = if def.is_part_score() { parts.join(format!("{name}.{fmt}")) } else { beside(out.unwrap_or(parts), name) };
        Planned { layout: name.to_string(), def, file }
    };
    let mut plan = vec![];
    // The full score first.
    let order = layouts.iter().filter(|(n, _)| *n == SCORE).chain(layouts.iter().filter(|(n, _)| *n != SCORE));
    for (name, def) in order {
        if args.named_layout.as_ref().is_some_and(|n| n != name) || out.is_none() && !def.is_part_score() {
            continue;
        }
        // `--part` names part scores; the full score comes with them.
        if !args.parts.is_empty() && name != SCORE {
            continue;
        }
        if def.per_player {
            plan.extend(named_layout::players_of(def, &layouts, &labels).iter().map(|l| Planned { layout: name.clone(), ..one(l, def.for_player(l)) }));
        } else {
            plan.push(one(name, def.clone()));
        }
    }
    for label in &args.parts {
        let args = Args { parts: vec![label.clone()], layouts: layouts.clone(), ..args.clone() };
        let player = NamedLayout { template: Some("parts".into()), ..Default::default() }.for_player(label);
        let (layout, def) = chosen(&args).unwrap_or(("parts".into(), player));
        plan.push(Planned { layout, ..one(label, def) });
    }
    if plan.is_empty() {
        return Err(match &args.named_layout {
            Some(n) if out.is_none() => format!("the layout `{n}` is not a part score: write it with `rastrum build --layout {n}`"),
            Some(n) => format!("the layout `{n}` has no players left: other layouts show them all"),
            None => "rastrum.toml lists no part scores: add a layout with `template = \"parts\"`".into(),
        });
    }
    Ok(plan)
}

/// Write what is planned.
pub fn write(args: &Args, project: &Project, plan: &[Planned]) -> Result<(), String> {
    for p in plan {
        let mut opts = plain_opts(args);
        p.def.apply(&mut opts);
        typeset_ras(args, project, &opts, &p.file)?;
    }
    Ok(())
}

/// `rastrum layouts`: what `rastrum build` writes, without writing it.
pub fn list(args: &Args) -> Result<(), String> {
    let project = Project::open(args)?;
    let (out, parts, fmt) = crate::build_paths(args)?;
    let plan = plan(args, &project, Some(&out), &parts, &fmt)?;
    let here = std::env::current_dir().and_then(std::fs::canonicalize).unwrap_or_default();
    let shown = |p: &Path| p.strip_prefix(&here).unwrap_or(p).display().to_string();
    if args.json {
        let all: Vec<_> = plan.iter().map(|p| serde_json::json!({ "layout": p.layout, "file": p.file, "template": template(&p.def), "parts": p.def.parts, "movements": p.def.movements })).collect();
        println!("{}", serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let from = args.config.as_deref().filter(|_| !args.layouts.is_empty()).map_or("no layouts are listed, so these are the defaults".to_string(), |c| format!("as {} lists them", shown(c)));
    println!("{} gives, {from}:\n", shown(&project.path));
    let rows: Vec<[String; 4]> = std::iter::once(["LAYOUT", "TEMPLATE", "PLAYERS", "FILE"].map(String::from))
        .chain(plan.iter().map(|p| [p.layout.clone(), template(&p.def).into(), p.def.parts.as_ref().map_or("all".into(), |p| p.join(", ")), shown(&p.file)]))
        .collect();
    let width = |i: usize| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0);
    let (a, b, c) = (width(0), width(1), width(2));
    for [l, t, p, f] in &rows {
        println!("{l:<a$}  {t:<b$}  {p:<c$}  {f}");
    }
    Ok(())
}

/// The name of a layout's template.
pub fn template(def: &NamedLayout) -> &str {
    def.template.as_deref().unwrap_or("score")
}

/// An error if the project is pinned (`[project] rastrum`) to a version that
/// this is not.
pub fn version_problem(pin: &str) -> Option<String> {
    let have = env!("CARGO_PKG_VERSION");
    let numbers: Vec<&str> = pin.split('.').collect();
    if numbers.len() > 3 || numbers.iter().any(|n| n.is_empty() || !n.chars().all(|c| c.is_ascii_digit())) {
        return Some(format!("`rastrum` is a version, such as `{have}`, or the start of one, not `{pin}`"));
    }
    if have.split(['.', '-']).zip(&numbers).all(|(h, n)| h == *n) {
        return None;
    }
    let whole = if numbers.len() == 3 { format!(" (`cargo install rastrum-cli --version {pin}`)") } else { String::new() };
    Some(format!("this project is for Rastrum {pin}, and this is Rastrum {have}, which may engrave it differently: use that version{whole}, change `rastrum` under [project], or add `--any-version` to try"))
}

/// Remember the project's layouts. An error if `--layout` names none of them.
pub fn set(args: &mut Args, config: PathBuf, layouts: NamedLayouts) -> Result<(), String> {
    let missing = args.named_layout.as_ref().filter(|n| !layouts.contains_key(*n));
    if let Some(name) = missing {
        let there = if layouts.is_empty() { "it has none".to_string() } else { format!("its layouts are: {}", layouts.keys().cloned().collect::<Vec<_>>().join(", ")) };
        return Err(format!("{} has no layout `{name}` ({there})", config.display()));
    }
    args.config = Some(config);
    args.layouts = layouts;
    Ok(())
}

/// The arguments for an input that belongs to no project.
pub fn no_project(args: Args) -> Result<Args, String> {
    match &args.named_layout {
        Some(name) => Err(format!("`--layout {name}` names a layout of a project, and the input belongs to none: define it in a rastrum.toml, under [layouts.{name}]")),
        None => Ok(args),
    }
}

/// Read the layouts again: `rastrum.toml` may have changed since the last
/// compilation.
pub fn reload(args: &mut Args) -> Result<(), String> {
    let Some(config) = args.config.clone() else { return Ok(()) };
    watch::depend_on([config.clone()]);
    match crate::find_config(config.parent().unwrap_or(Path::new(".")))? {
        Some((_, cfg)) => set(args, config, cfg.layouts),
        None => Ok(()),
    }
}

/// An error if the layouts the arguments use have a mistake: all of them for
/// a command that reads them all.
pub fn check(args: &Args) -> Result<(), String> {
    let (Some(config), Some(main)) = (&args.config, &args.input) else { return Ok(()) };
    let all = args.named_layout.is_none() && matches!(args.cmd.as_str(), "build" | "parts" | "check" | "layouts");
    let chosen = chosen(args);
    let only = chosen.as_ref().map(|(name, _)| name.as_str());
    if let (false, Some((name, def))) = (all, &chosen) {
        if def.per_player && !matches!(args.cmd.as_str(), "build" | "parts" | "layouts") {
            return Err(format!("the layout `{name}` is a part score for each player: write them with `rastrum build --layout {name}`, or pick one with `--part`"));
        }
    }
    if args.layouts.is_empty() || !all && only.is_none() {
        return Ok(());
    }
    let text = std::fs::read_to_string(config).map_err(|e| format!("cannot read {}: {e}", config.display()))?;
    match problem(&text, main, only.filter(|_| !all)) {
        Some((message, at)) => Err(format!("{}:{}: {message}", config.display(), overlay::line_column(&text, at.start).0)),
        None => Ok(()),
    }
}

/// What is wrong with the layouts of a `rastrum.toml` (or with `only` that
/// one) whose main file is `main`: the message and the bytes it is about.
pub fn problem(text: &str, main: &Path, only: Option<&str>) -> Option<(String, Range<usize>)> {
    let layouts = toml::from_str::<crate::Config>(text).ok()?.layouts;
    if layouts.is_empty() {
        return None;
    }
    let dir = main.parent().unwrap_or(Path::new("."));
    let src = overlay::read(main).unwrap_or_default();
    let load = |p: &str| overlay::read(&dir.join(p)).map_err(|e| e.to_string());
    let labels = named_layout::project_labels(&src, &load);
    if named_layout::sets_template(&src, &load) {
        let message = format!("the project's layouts say which templates it is engraved with, and {} sets one too: remove its `#set layout(template: …)`, and write `template` in a layout", main.display());
        return Some((message, text.find("[layouts").map_or(0..0, |i| i..i + "[layouts".len())));
    }
    for (name, layout) in layouts.iter().filter(|(n, _)| only.map_or(true, |o| o == *n)) {
        let found = layout.problem(name).or_else(|| labels.as_ref().and_then(|(parts, movements)| layout.problem_with_labels(name, parts, movements)));
        if let Some((key, message)) = found {
            let at = place(text, name, key).unwrap_or(0..0);
            return Some((message, at));
        }
    }
    None
}

/// Where a key of a layout is written, or with no such key the layout's name.
fn place(text: &str, name: &str, key: &str) -> Option<Range<usize>> {
    let doc = toml_edit::ImDocument::parse(text).ok()?;
    let (name, layout) = doc.get("layouts")?.as_table_like()?.get_key_value(name)?;
    layout.get(key).and_then(|v| v.span()).or_else(|| name.span())
}

/// Where a score layout is written: beside the full score, which `out` is.
pub fn beside(out: &Path, name: &str) -> PathBuf {
    if name == SCORE {
        return out.to_path_buf();
    }
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    out.with_file_name(format!("{}-{name}.{}", part(out.file_stem()), part(out.extension())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "#part(fl1)[ c1 | #cue(@ob)[R] |. ]\n#part(fl2)[ a1 | R |. ]\n#part(ob)[ R | c1 |. ]\n";
    const TOML: &str = "[project]\nmain = \"score.ras\"\noutput = \"build/\"\n[layouts.score]\n[layouts.parts]\ntemplate = \"parts\"\nper-player = true\n[layouts.flutes]\ntemplate = \"parts\"\nparts = [\"fl1\", \"fl2\"]\n[layouts.winds]\nparts = [\"fl1\", \"ob\"]\nstyle.page.size = \"a5\"\n";

    fn project(name: &str, toml: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rastrum-layouts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("score.ras"), MAIN).unwrap();
        std::fs::write(dir.join("rastrum.toml"), toml).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    fn run(dir: &Path, argv: &[&str]) -> Result<(), String> {
        let argv = [argv[0].to_string(), dir.join("score.ras").display().to_string()].into_iter().chain(argv[1..].iter().map(|s| s.to_string()));
        let mut args = crate::in_project(Args { strict_version: true, ..crate::parse_args(argv).unwrap() })?;
        reload(&mut args)?;
        check(&args)?;
        crate::run_command(&args)
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = ["build", "build/score.parts"].iter().filter_map(|d| std::fs::read_dir(dir.join(d)).ok()).flatten().map(|e| e.unwrap().path()).filter(|p| p.is_file()).map(|p| p.strip_prefix(dir.join("build")).unwrap().to_string_lossy().into_owned()).collect();
        out.sort();
        out
    }

    #[test]
    fn build_writes_every_layout() {
        let dir = project("build", TOML);
        // (MIDI is quicker to write than pages.)
        run(&dir, &["build", "-f", "mid"]).unwrap();
        // The flutes share a part, so they get none of their own.
        assert_eq!(files(&dir), ["score-winds.mid", "score.mid", "score.parts/flutes.mid", "score.parts/ob.mid"]);
        std::fs::remove_dir_all(dir.join("build")).unwrap();
        std::fs::create_dir(dir.join("build")).unwrap();
        run(&dir, &["build", "--layout", "winds", "-f", "mid"]).unwrap();
        run(&dir, &["parts", "--layout", "flutes", "-f", "mid"]).unwrap();
        assert_eq!(files(&dir), ["score-winds.mid", "score.parts/flutes.mid"]);
        assert!(run(&dir, &["parts", "--layout", "winds"]).unwrap_err().contains("not a part score"));
        assert!(run(&dir, &["compile", "--layout", "parts"]).unwrap_err().contains("for each player"));
        run(&dir, &["compile", "--layout", "flutes", "-f", "mid"]).unwrap();
        assert!(dir.join("score-flutes.mid").is_file());
        let e = run(&dir, &["compile", "--layout", "flute"]).unwrap_err();
        assert!(e.ends_with("has no layout `flute` (its layouts are: flutes, parts, score, winds)"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_layout_named_after_an_output_changes_it() {
        let dir = project("same", "[project]\nmain = \"score.ras\"\n[layouts.score]\ntranspose = \"concert\"\n[layouts.fl1]\ntemplate = \"parts\"\nparts = [\"fl1\"]\nname = \"First\"\n");
        let opts = |argv: &[&str]| {
            let argv = argv.iter().map(|s| s.to_string()).chain([dir.join("score.ras").display().to_string()]);
            crate::engrave_opts(&crate::in_project(crate::parse_args(argv).unwrap()).unwrap())
        };
        assert_eq!(opts(&["compile"]).transpose.as_deref(), Some("concert"));
        assert_eq!(opts(&["compile", "--part", "fl1"]).info["instrument"], "First");
        assert_eq!(opts(&["compile", "--part", "fl2"]).transpose, None);
        assert_eq!(opts(&["compile", "--only", "fl2"]).transpose, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A project builds what it lists and nothing else; without a list, the
    /// full score and every part.
    #[test]
    fn the_list_is_all_there_is() {
        let of = |toml: &str, argv: &[&str]| {
            let dir = project("list", &format!("[project]\nmain = \"score.ras\"\n{toml}"));
            let argv = argv.iter().map(|s| s.to_string()).chain([dir.join("score.ras").display().to_string()]);
            let args = crate::in_project(crate::parse_args(argv).unwrap()).unwrap();
            let (out, parts, fmt) = crate::build_paths(&args).unwrap();
            let plan = plan(&args, &Project::open(&args).unwrap(), Some(&out), &parts, &fmt).unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            plan.iter().map(|p| format!("{}: {}", p.layout, p.file.strip_prefix(&dir).unwrap().display())).collect::<Vec<_>>()
        };
        let all = ["score: score.pdf", "parts: score.parts/fl1.pdf", "parts: score.parts/fl2.pdf", "parts: score.parts/ob.pdf"];
        assert_eq!(of("", &["build"]), all);
        assert_eq!(of("[layouts.score]\n[layouts.parts]\ntemplate = \"parts\"\nper-player = true\n", &["layouts"]), all);
        assert_eq!(of("[layouts.small]\nparts = [\"ob\"]\n", &["build"]), ["small: score-small.pdf"]);
        assert_eq!(of("", &["build", "--part", "ob"]), ["score: score.pdf", "parts: score.parts/ob.pdf"]);
    }

    #[test]
    fn a_project_can_pin_its_version() {
        let have = env!("CARGO_PKG_VERSION");
        assert_eq!(version_problem(have), None);
        assert_eq!(version_problem(have.rsplit_once('.').unwrap().0), None);
        assert!(version_problem("99.1.2").unwrap().contains("--version 99.1.2"));
        assert!(version_problem("latest").unwrap().contains("is a version"));
        let toml = "[project]\nmain = \"score.ras\"\nrastrum = \"99.0\"\n";
        let dir = project("pin", toml);
        assert!(run(&dir, &["check"]).unwrap_err().contains("for Rastrum 99.0"));
        run(&dir, &["check", "--any-version"]).unwrap();
        let (message, at) = crate::config_problem(toml, &dir).unwrap();
        assert!(message.contains("for Rastrum 99.0") && &toml[at] == "\"99.0\"");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The layouts, not the files, choose the templates.
    #[test]
    fn a_template_in_the_score_is_an_error() {
        let dir = project("template", TOML);
        std::fs::write(dir.join("score.ras"), format!("#set layout(template: \"parts\")\n{MAIN}")).unwrap();
        assert!(run(&dir, &["build"]).unwrap_err().contains("sets one too"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mistakes_are_shown_where_they_are() {
        let dir = project("wrong", TOML);
        let at = |toml: &str| problem(toml, &dir.join("score.ras"), None).map(|(m, r)| (m, toml[r].to_string()));
        assert_eq!(at(TOML), None);
        let (m, place) = at(&TOML.replace("\"ob\"", "\"oboe\"")).unwrap();
        assert!(m.contains("no part is labelled `oboe`") && place == "[\"fl1\", \"oboe\"]", "{m} at {place}");
        assert_eq!(at(&TOML.replace("layouts.winds", "layouts.ob")).unwrap().1, "ob");
        assert_eq!(at(&TOML.replacen("\"parts\"", "\"part\"", 1)).unwrap().1, "\"part\"");
        std::fs::write(dir.join("rastrum.toml"), TOML.replace("\"ob\"", "\"oboe\"")).unwrap();
        // Only what uses the layout fails.
        let e = run(&dir, &["build"]).unwrap_err();
        assert!(e.contains("rastrum.toml:12: the layout `winds`"), "{e}");
        run(&dir, &["parts", "--layout", "flutes", "-f", "mid"]).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
