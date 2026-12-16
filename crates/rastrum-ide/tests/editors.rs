//! The editor files kept by hand stay in step with the compiler.

use std::path::Path;

fn editors() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../editors"))
}

fn read(p: &str) -> String {
    std::fs::read_to_string(editors().join(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
}

/// Commands that may be written bare (`c4 fermata`): the alphabetic names.
fn bare_commands() -> Vec<&'static str> {
    rastrum_core::commands::all_names()
        .filter(|n| !n.is_empty() && n.split('-').all(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphabetic())))
        .filter(|n| !["let", "include", "set", "show"].contains(n))
        .collect()
}

#[test]
fn tree_sitter_highlights_name_every_command() {
    let q = read("tree-sitter-rastrum/queries/highlights.scm");
    let missing: Vec<&str> = bare_commands().into_iter().filter(|n| !q.contains(&format!("\"{n}\""))).collect();
    assert!(missing.is_empty(), "add these to the #any-of? list in highlights.scm: {missing:?}");
}

#[test]
fn query_copies_match_the_grammar() {
    for q in ["highlights", "folds", "locals", "textobjects", "injections", "indents"] {
        assert_eq!(read(&format!("nvim/queries/rastrum/{q}.scm")), read(&format!("tree-sitter-rastrum/queries/{q}.scm")), "editors/nvim/queries/rastrum/{q}.scm is out of date: copy it from tree-sitter-rastrum");
    }
    for q in ["highlights", "folds"] {
        assert_eq!(read(&format!("zed/languages/rastrum/{q}.scm")), read(&format!("tree-sitter-rastrum/queries/{q}.scm")), "editors/zed/languages/rastrum/{q}.scm is out of date");
    }
}

#[test]
fn notepad_plus_plus_names_every_command() {
    let udl = read("notepad++/rastrum.udl.xml");
    let line = udl.lines().find(|l| l.contains("name=\"Keywords2\"")).unwrap();
    let missing: Vec<&str> = bare_commands().into_iter().filter(|n| !line.split(|c: char| c.is_whitespace() || c == '>' || c == '<').any(|w| w == *n)).collect();
    assert!(missing.is_empty(), "add these to Keywords2 in rastrum.udl.xml: {missing:?}");
}
