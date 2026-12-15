//! `LAMP_SHORT_LINE_TEXT` (#9784) journals the heard words of a short answered
//! line, so it is a kit's tool on a test lamp only, set by the kit's own `/run`
//! drop-in and taken off at its put-back: no unit file under `lampOS/deploy/`
//! (the product's or a lamp's own) ever sets it (the PM, 14 Dec), so a change
//! that turns many switches on at once can't switch on a journal of heard words.
use std::{fs, path::Path};

use lamp_voice::second_provider::SHORT_LINE_TEXT_ENVIRONMENT;

/// Every file under `dir`, with its text, skipping what is not text.
fn texts(dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            texts(&path, out);
        } else if let Ok(text) = fs::read_to_string(&path) {
            out.push((path.display().to_string(), text));
        }
    }
}

#[test]
fn no_unit_under_deploy_sets_the_short_line_text_switch() {
    assert_eq!(SHORT_LINE_TEXT_ENVIRONMENT, "LAMP_SHORT_LINE_TEXT");
    let mut files = Vec::new();
    texts(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy"),
        &mut files,
    );
    assert!(
        files
            .iter()
            .any(|(path, _)| path.ends_with("product/lamp-voice.service")),
        "the product's lamp-voice unit was not read"
    );
    let setting: Vec<_> = files
        .iter()
        .filter(|(_, text)| {
            text.lines().any(|line| {
                !line.trim_start().starts_with('#') && line.contains(SHORT_LINE_TEXT_ENVIRONMENT)
            })
        })
        .map(|(path, _)| path.as_str())
        .collect();
    assert!(
        setting.is_empty(),
        "{SHORT_LINE_TEXT_ENVIRONMENT} set in {setting:?}"
    );
}
