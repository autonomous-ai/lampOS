# hear-m2 bench kit (cases 1, 3, 4, 2 and 8 B) — test-only, not for merging

This branch is train 8.2's tree (main `c9734a2ce5`, tree `131c619e11`, = 22254) with hear-m2's bench tests applied:
case 1/3/4 host tests (`host/tests.rs` tail), the combined app store check (`personal_apps.rs` tail),
the seven agent states (`job/starts/agents.rs`), case 8 B (`due_reminder.rs` tail), and case 2's
test PRs #11275, #11276 and #11280 with #11276's store check moved to #11523's link rule.

Run from the repo root, offline, with one target folder:

    CARGO_TARGET_DIR=<target> bench-kit/run-bench.sh .

For a later train: `git archive <head> os sdk skills models robots agents` into a fresh folder, then
apply this branch's test changes (`git diff c9734a2ce5 <this branch> -- os`) on top.

Expected on 8.2: case34 = all pass (614 on 8.1 with the layouts; without them, the 8 `case_four*` /
`case4_profile_matrix` tests are skipped), bus 1, setup-lock 35, actions 4, skills-it 1, voice 4,
voice-it 50, eyes 15 (2 s waits: load-sensitive), update 95, stable 3, c2-reset 105, c2-round 1,
c2-forget 1 (about 5 min, needs free disk).

Not in the kit until Monday (Mac 2's locked disk): the seven starting layouts (`CASE4_ROOT`),
`moves.rs`'s `case_one_saved_preferences` and Voice's `privacy_pipeline` case 1 test.
