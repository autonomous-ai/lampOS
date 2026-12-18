//! Deployment boundaries stay in the registered workflow; this tool has no signer.
#[test]
fn promotion_is_manual_separate_and_branch_protected() {
    let workflow = include_str!("../../../workflows/lampos-arm64.yml");
    // Promotion and reuse skip both build jobs. Pushes and trains skip ask,
    // while an ordinary PR needs a successful, ready decision.
    for job in ["arm64", "arm64-release"] {
        let header = workflow
            .split_once(&format!("\n  {job}:\n"))
            .unwrap()
            .1
            .split_once("\n    steps:\n")
            .unwrap()
            .0;
        assert!(header.contains("needs: [route, reuse, ask]\n"), "{job}");
        assert!(header.contains(concat!(
            "if: ${{ !cancelled() && !inputs.promote_sequence && needs.reuse.outputs.run_id == ''\n",
            "      && (needs.ask.result == 'skipped' || (needs.ask.result == 'success' ",
            "&& needs.ask.outputs.ready == 'yes')) }}\n",
        )), "{job}");
        assert!(header.contains("name: lampOS — build and test on Linux ARM64 ("));
    }
    let publish = workflow
        .split("\n  publish:\n")
        .nth(1)
        .unwrap()
        .split("\n    steps:\n")
        .next()
        .unwrap();
    // Built and tested here, or the train's tested build of this same tree (#6556).
    assert!(publish.contains("if: ${{ !cancelled() && ((needs.arm64.result == 'success' && needs.arm64-release.result == 'success' && needs.arm64-test.result == 'success') || needs.reuse.outputs.run_id != '') && github.event_name == 'push' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch)"));
    // The Studio may build lamp-voice's artifact; the signing key stays on GitHub-hosted.
    assert!(publish.contains("    runs-on: ubuntu-22.04-arm\n"));
    let promotion = workflow
        .split("  promote-stable:\n")
        .nth(1)
        .unwrap()
        .split("  report-full-run-failure:\n")
        .next()
        .unwrap();
    for boundary in [
        "github.event_name == 'workflow_dispatch'",
        "inputs.promote_sequence != ''",
        "github.ref == format('refs/heads/{0}', github.event.repository.default_branch)",
        "github.repository_id == '1259624583' && github.repository_owner_id == '98006261'",
        "vars.LAMPOS_STABLE_PROMOTION == 'on'",
        "environment: lampos-update-publish",
        "group: lampos-promote-stable",
        "cancel-in-progress: false",
        "contents: write",
        "actions: read",
        "LAMPOS_UPDATE_PUBLIC_KEY",
        "PROMOTE_SEQUENCE: ${{ inputs.promote_sequence }}",
        "RENAME_GATE_PASS: ${{ inputs.rename_gate_pass }}",
        "LAMPOS_RENAME_GATE_PASS: ${{ vars.LAMPOS_RENAME_GATE_PASS }}",
        "test \"$PROMOTE_FULL\" = false",
        "--sequence \"$PROMOTE_SEQUENCE\"",
    ] {
        assert!(promotion.contains(boundary), "missing {boundary}");
    }
    assert!(!promotion.contains("secrets."));
    assert!(!promotion.contains("LAMPOS_UPDATE_KEY:"));
    assert!(!promotion.contains("needs: arm64"));
    assert_eq!(
        workflow
            .matches("'.github/tools/lampos-promote/**'")
            .count(),
        2
    );
    let clippy = include_str!("../../../workflows/lampos-clippy.yml");
    assert_eq!(
        clippy.matches("'.github/tools/lampos-promote/**'").count(),
        2
    );
    assert!(clippy.contains("cargo clippy --locked --manifest-path .github/tools/lampos-promote/Cargo.toml --all-targets -- -D warnings"));
}

/// The stable notes step (#3976) reads the receipt this tool prints, and it
/// can't fail the job (`continue-on-error`): a field renamed here would leave
/// the notes unwritten with only a log line. Every key the script takes from
/// `receipt` is one the receipt has.
#[test]
fn the_stable_notes_read_only_fields_the_receipt_has() {
    let receipt = serde_json::to_value(lampos_promote::Receipt {
        outcome: "promoted",
        sequence: 8389,
        commit: "c".repeat(40),
        source_run: 1,
        source_attempt: 1,
        promotion_run: 2,
        promotion_attempt: 1,
        previous_asset: Some(3),
        stable_asset: 4,
        envelope_sha256: "0".repeat(64),
    })
    .unwrap();
    let script = include_str!("../../../scripts/lampos-stable-notes.py");
    let mut read = std::collections::BTreeSet::new();
    for opening in ["receipt[\"", "receipt['", "receipt.get(\"", "receipt.get('"] {
        for (at, _) in script.match_indices(opening) {
            let rest = &script[at + opening.len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            read.insert(name);
        }
    }
    assert!(
        read.contains("previous_asset") && read.contains("commit"),
        "{read:?}"
    );
    for name in &read {
        assert!(
            receipt.get(name).is_some(),
            "the notes read {name}, which the receipt lacks"
        );
    }
}

/// The promotion's own `cargo run … -- --sequence` names no `--bin`: with a
/// second binary in the package (`lampos-notes`, #3976) it runs the promoter
/// only through `default-run`. That step runs only at a promotion, so a lost
/// `default-run` would pass every pull request's run and refuse the next
/// promotion (Reviewer-three's read of #4400). The notes' step names its own.
#[test]
fn the_promotion_runs_the_promoter_and_the_notes_name_their_binary() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        manifest.contains("\ndefault-run = \"lampos-promote\"\n"),
        "Cargo.toml lost default-run"
    );
    let workflow = include_str!("../../../workflows/lampos-arm64.yml");
    let promotion = workflow
        .split("  promote-stable:\n")
        .nth(1)
        .unwrap()
        .split("  report-full-run-failure:\n")
        .next()
        .unwrap();
    let runs: Vec<&str> = promotion
        .lines()
        .filter(|line| {
            line.contains(
                "cargo run --locked --manifest-path .github/tools/lampos-promote/Cargo.toml",
            )
        })
        .collect();
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert!(runs.iter().any(|line| !line.contains("--bin")
        && line.contains("-- --sequence \"$PROMOTE_SEQUENCE\" | tee")));
    assert!(
        runs.iter()
            .any(|line| line.contains("--bin lampos-notes -- --sequence \"$PROMOTE_SEQUENCE\""))
    );
    // The notes' step is never a gate on the promotion that has stood.
    let notes = promotion
        .split("- name: fill the stable notes' built-but-not-on part\n")
        .nth(1)
        .unwrap();
    assert!(
        notes.trim_start().starts_with("continue-on-error: true"),
        "{notes}"
    );
}

/// The notes' "Built but not on yet" is read at the promoted build's own
/// commit, the receipt's (`Receipt::commit`, from the signed manifest), and
/// the notes binary is built there: the checkout is lamp-voice's head at
/// dispatch, which may be past the build (9276 on 31 Oct: the list would
/// have left out `LAMP_WINDOW_FROM_START`, turned on after it, Second on
/// #4710). The commit is taken only as 40 hex digits.
#[test]
fn the_notes_are_read_at_the_promoted_builds_commit() {
    let workflow = include_str!("../../../workflows/lampos-arm64.yml");
    let notes = workflow
        .split("- name: fill the stable notes' built-but-not-on part\n")
        .nth(1)
        .unwrap()
        .split("\n\n")
        .next()
        .unwrap();
    let at = |text: &str| {
        notes
            .find(text)
            .unwrap_or_else(|| panic!("the notes' step lacks {text}: {notes}"))
    };
    let commit = at("[\"commit\"])' \"$RUNNER_TEMP/promotion-receipt.json\")");
    let checked = at("[[ \"$commit\" =~ ^[0-9a-f]{40}$ ]] || {");
    let fetched = at("git fetch --depth 1 origin \"$commit\"");
    let added = at("git worktree add --detach \"$RUNNER_TEMP/promoted\" \"$commit\"");
    let entered = at("cd \"$RUNNER_TEMP/promoted\"");
    let run = at("--bin lampos-notes -- --sequence \"$PROMOTE_SEQUENCE\"");
    assert!(
        commit < checked
            && checked < fetched
            && fetched < added
            && added < entered
            && entered < run,
        "{notes}"
    );
}

#[test]
fn privileged_jobs_follow_the_repository_and_owner_ids_across_a_rename() {
    let identity =
        "github.repository_id == '1259624583' && github.repository_owner_id == '98006261'";
    for (workflow, count) in [
        (include_str!("../../../workflows/lampos-arm64.yml"), 6),
        (include_str!("../../../workflows/lampos-cdn-probe.yml"), 1),
        (include_str!("../../../workflows/lampos-dev-feed.yml"), 1),
        (include_str!("../../../workflows/lampos-harness-pin.yml"), 1),
        (
            include_str!("../../../workflows/lampos-studio-watchdog.yml"),
            1,
        ),
    ] {
        assert_eq!(workflow.matches(identity).count(), count);
        assert!(!workflow.contains("github.repository == 'autonomous-ai/lampOS'"));
    }
}
