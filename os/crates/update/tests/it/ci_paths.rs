//! Markdown-only changes skip builds. Every file read by a crate must
//! remain in READ_DOCS for review and full coverage on mixed changes.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Each Rust file under `dir`.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// The paths of `docs/…/*.md` and `team/builders/…` named in strings in `text`'s
/// code, its line comments left out, from `docs/` or `team/builders/` on.
fn named_in(text: &str) -> Vec<String> {
    let mut named = Vec::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or_default();
        for (index, part) in code.split('"').enumerate() {
            // The odd parts are inside quotes.
            if index % 2 == 0 {
                continue;
            }
            for start in ["docs/", "team/builders/"] {
                let Some(at) = part.find(start) else {
                    continue;
                };
                if at > 0 && !part[..at].ends_with('/') {
                    continue;
                }
                let path = &part[at..];
                let plain = path
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c));
                if plain && (start == "team/builders/" || path.ends_with(".md")) {
                    named.push(path.to_owned());
                }
            }
        }
    }
    named
}

#[test]
fn every_doc_a_crate_reads_is_registered_for_review() {
    let lampos = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&lampos.join("crates"), &mut files);
    assert!(files.len() > 100, "{} files", files.len());
    let mut read = Vec::new();
    for file in &files {
        // This file's own examples, in the test below, are not reads.
        if file.ends_with("update/tests/it/ci_paths.rs") {
            continue;
        }
        let text = fs::read_to_string(file).unwrap_or_default();
        for path in named_in(&text) {
            read.push((path, file.strip_prefix(&lampos).unwrap_or(file).to_owned()));
        }
    }
    assert!(
        read.iter().any(|(path, _)| path == "docs/switches.md"),
        "the scan found what it should: {read:?}"
    );
    let Ok(script) = fs::read_to_string(lampos.join("../.github/scripts/lampos-pr-crates.py"))
    else {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none());
        return;
    };
    let entries = script
        .split_once("READ_DOCS = {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0;
    for (path, file) in read {
        let prefix = if path.starts_with("team/builders/") {
            ""
        } else {
            "os/"
        };
        let expected = format!(r#""{prefix}{path}","#);
        assert!(
            entries.lines().any(|line| line.trim() == expected),
            "{} reads {path}, missing from READ_DOCS",
            file.display()
        );
    }
}

#[test]
fn the_scan_sees_paths_in_strings_and_not_in_comments_or_prose() {
    let text = r#"
        let page = include_str!("../../../docs/install.md");
        let other = fs::read_to_string(root.join("docs/verification/x/README.md"));
        // See docs/memory.md for why.
        #[ignore = "requires the pinned model; see docs/endpoint-pilot.md"]
        let role = Path::new("../team/builders/pipeline.md");
        let picture = include_bytes!("../../../docs/verification/x/face.png");
    "#;
    assert_eq!(
        named_in(text),
        [
            "docs/install.md",
            "docs/verification/x/README.md",
            "team/builders/pipeline.md"
        ]
    );
}
