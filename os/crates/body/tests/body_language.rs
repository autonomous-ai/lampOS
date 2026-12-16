//! The 30 feelings and signals the lamp's body language is to have
//! (team/goals/Goals.md, "Body"), each with the move that shows it: a built-in
//! clip or a skill's move file. A name with no move is listed as missing, so
//! the count is what the build holds, not a number kept by hand.

use std::collections::BTreeSet;
use std::path::Path;

/// (feeling or signal, its move; `None` while it has none). No move stands for
/// two of them.
const LANGUAGE: [(&str, Option<&str>); 30] = [
    // Feelings.
    ("happy", Some("happy")),
    ("excited", Some("excited")),
    ("sad", Some("low-droop")),
    ("shy", Some("shy")),
    ("curious", Some("curious")),
    ("surprised", Some("surprised")),
    ("confused", Some("confused")),
    ("sleepy", Some("sleepy")),
    ("caring", Some("caring")),
    ("proud", None),
    ("playful", Some("pat-wiggle")),
    ("bored", None),
    ("grumpy", None),
    ("scared", Some("scared")),
    ("calm", Some("idle")),
    // Signals.
    ("hello", Some("greeting")),
    ("goodbye", Some("watch-left")),
    ("yes", Some("nod")),
    ("no", Some("headshake")),
    ("thinking", Some("thinking")),
    ("listening", Some("listening")),
    ("acknowledge", Some("acknowledge")),
    ("laugh", Some("laugh")),
    ("shrug", None),
    ("sorry", None),
    ("thank you", None),
    // Doing.
    ("dance", Some("dance_chill")),
    ("stretch", Some("stretching")),
    ("look around", Some("scanning")),
    ("yawn", None),
];

/// The move files the skills carry, by name.
fn skill_moves() -> BTreeSet<String> {
    let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
    std::fs::read_dir(skills)
        .unwrap()
        .filter_map(|skill| std::fs::read_dir(skill.unwrap().path().join("moves")).ok())
        .flatten()
        .filter_map(|file| {
            let path = file.unwrap().path();
            (path.extension()? == "json").then(|| path.file_stem()?.to_str().map(String::from))?
        })
        .collect()
}

#[test]
fn each_of_the_thirty_has_its_own_move_or_is_listed_as_missing() {
    let files = skill_moves();
    let mut taken = BTreeSet::new();
    let mut missing = Vec::new();
    for (word, shown_by) in LANGUAGE {
        let Some(name) = shown_by else {
            assert!(
                pai_body::clips::named(word).is_none() && !files.contains(word),
                "{word} has a move now: name it in LANGUAGE"
            );
            missing.push(word);
            continue;
        };
        assert!(
            pai_body::clips::named(name).is_some() || files.contains(name),
            "{word}: no clip or move file called {name}"
        );
        assert!(taken.insert(name), "{name} stands for two of the thirty");
    }
    assert_eq!(
        missing,
        [
            "proud",
            "bored",
            "grumpy",
            "shrug",
            "sorry",
            "thank you",
            "yawn"
        ]
    );
    assert_eq!(taken.len(), 23);
}
