use super::*;

#[test]
fn rejects_silent_returns_and_changed_answers() {
    for code in [
        "fn handle(answer: String) { if quiet { return; } }",
        "fn answer() { if noise { return None; } }",
        "fn answer() { if muted { None } else { Some(text) } }",
        "fn handle() { Verdict::Hold(\"quiet\") }",
        "fn handle() { Decision::NoReply }",
        "fn handle() { text.clear(); }",
        "fn handle() { *answer = substitute; }",
        "fn handle() { packet.reply.replace_range(.., words); }",
        "fn handle() { std::mem::take(&mut answer); }",
        "fn handle() { rewrite_answer(words); }",
        "enum RejectReason { NewPolicy }",
    ] {
        assert!(!scan(code).unwrap().is_empty(), "missed {code}");
    }
}

#[test]
fn ignores_observation_comments_tests_and_unrelated_buffers() {
    let code = r#"
        fn observe() {
            // answer.clear();
            log("Verdict::Hold");
            buffer.clear();
            if let Verdict::Hold(reason) = decision { log(reason); }
        }
        #[cfg(test)] mod fixtures { fn sample() { answer.clear(); } }
        #[tokio::test] async fn check() { reply.clear(); }
    "#;
    assert!(scan(code).unwrap().is_empty());
}

#[test]
fn fingerprints_include_outer_guards_but_ignore_layout() {
    let keys = |code| scan(code).unwrap().into_keys().collect::<Vec<_>>();
    let a = keys("fn run(){ if a { if b { answer.clear(); } } }");
    assert_eq!(
        a,
        keys("fn run() { if a { if b { /*same*/ answer\n.clear(); } } }")
    );
    assert_ne!(a, keys("fn run(){ if c { if b { answer.clear(); } } }"));
    assert_ne!(a, keys("fn run(){ if a { if b { answer.truncate(0); } } }"));
}

#[test]
fn only_the_named_file_and_the_original_number_of_sites_are_covered() {
    let root = std::env::temp_dir().join(format!("voice-rule-check-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let code = "fn run(){answer.clear();}";
    fs::write(root.join("owner.rs"), code).unwrap();
    fs::write(root.join("caller.rs"), code).unwrap();
    let page = "| `speech` | Decide | 20 s | `crates/voice/src/owner.rs` | boundary |";
    let hits = check(&root, page, "");
    assert_eq!(hits.len(), 1);
    let (_, key) = hits[0].split_once(": ").unwrap();
    assert!(key.starts_with("caller.rs run edit "));
    assert!(check(&root, page, key).is_empty());
    fs::write(
        root.join("caller.rs"),
        "fn run(){answer.clear();answer.clear();}",
    )
    .unwrap();
    assert_eq!(check(&root, page, key).len(), 1);
    fs::write(root.join("caller.rs"), "fn run(){}").unwrap();
    assert!(check(&root, page, key).is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[should_panic(expected = "invalid component")]
fn directory_cannot_exempt_a_tree() {
    check(
        Path::new("src"),
        "| `one` | Decide | 1 | `crates/voice/src/../` | check |",
        "",
    );
}
