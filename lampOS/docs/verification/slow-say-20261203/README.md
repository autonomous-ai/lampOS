# Slow speech opt-in, 3 December 2026

PR #9461, Fourth on Mac 2. Source head: 63af498cbd7052a7a53111e8a8992f6edbb16984. Base: ad74973ba91725e5c41a35c4eef147ecf265e7cf (`lamp-voice`). Local Tasks sockets stand in for the agent; no lamp, credential, model, playback or deployment was used.

`think/slow` accepts strict optional boolean `say`, default false. The bridge prepares `no_news: !say`. Omitted/false is text/events only; true permits ordinary Task news subject to existing quiet/presence and output gates. No direct speech call, pose or light change. An exact old-parser refusal permits a single legacy resend only for explicit true; silent admission refuses without retry or confirmation. Both Tasks and Voice must support no-news for the silent contract.

## Commands and results

From `lampOS`, with `/Users/autonomous/.cargo/bin` on PATH, `CARGO_TARGET_DIR=/Volumes/LampSSD/targets/fourth/kit-integration`, `CARGO_INCREMENTAL=0`, and temporary build files on the SSD:

- `cargo clean -p lamp-bridge` before the fresh Bridge build (dedicated Fourth target; avoids stale cross-worktree package artifacts).
- `cargo test -q -p lamp-bridge --lib slow:: -- --nocapture`: 16 passed; these overlap the full library slice below.
- `cargo test -q -p lamp-bridge --lib`: 66 passed.
- `cargo test -q -p lamp-bridge --test bridge slow_ -- --nocapture`: 1 passed, exercising omitted/false/true, final answer identity and caller disconnect through real WebSocket/Unix boundaries.
- `cargo test -q -p lamp-bridge --test bridge uncertain_ -- --nocapture`: 1 passed, with uncertain confirmation recovery and bounded exhaustion.
- `cargo test -q -p lamp-tasks engine::tests`: 135 passed, 1 ignored. Includes immutable no-news replay, restart and readable answer coverage.
- `cargo test -q -p lamp-tasks protocol::tests`: 8 passed.
- `cargo test -q -p lamp-tasks a_spoken_task_right_after_a_kit_answer_is_not_held_for_a_telling`: 1 passed. Silent jobs release the pane; ordinary spoken jobs retain their telling wait.
- `cargo test -q -p lamp-voice task_news::tests`: 90 passed, 1 ignored. Includes all news kinds, progress and fixed/changed periodic beats, plus ordinary/legacy positive cases.
- `cargo fmt --all -- --check`: pass.
- `cargo clippy -q -p lamp-bridge -p lamp-tasks -p lamp-voice --all-targets --message-format=short -- -D warnings`: pass.
- `.github/scripts/docs-links`: `npm test` (9 passed), `npm run check` (212 documents, 2,532 local links, zero broken).
- `python3 dev/reference/gen.py`: generated the service field. The generator also tried to undo upstream README pasteability edits; that unrelated generated README change was restored. Comparing `generate()` output afterward proves services, topics and example tests match, with only that existing README drift. A clean whole-generator `--check` is not claimed.
- `git diff --check`: pass.

302 focused Rust passes, 2 ignored, excluding the overlapping 16-test rerun. These are not a full workspace suite. ARM64/Linux and the physical row remain separate gates.

## Host latency

First Unix admission: 5.77 ms; repeated admissions: 0.64–1.43 ms. Full WebSocket admission: 4.02 ms omitted, 2.60 ms false, 2.67 ms true. The boundary ends at the stub's durable-confirmation reply, not real agent completion or heard speech. A silent socket dependency reached its deadline in 2,006.57 ms; independent invalid intake took 0.01 ms. Adding `say` adds no exchange for current Tasks; the warm admission target remains below 250 ms. Lamp cold/warm and slow-dependency timing is unverified.

## Rebase and limitations

The original six no-news commits were carried from base 7b77ce6b15 / head 90c290bfa3 onto ad74973ba9. First-three range differences preserve the upstream engine test helper's session parameter and the deliberate removal of `dev/vi/think-slow_vi.md`. Last three are equal. The new opt-in commit is additional behavior, requiring a fresh read; old reads are not presented as covering it. Platform Tasks EN/VI documentation was updated.

The first reference-generation attempt lacked Cargo on PATH. After correcting PATH, the local disk filled while compiling the reference helper; one Bridge wire build also exited 101 during that period with an empty log. Only this task's generated reference cache was moved to the SSD, and build temporary files redirected there. The recorded successful checks are the subsequent completed runs; interrupted attempts are not passes.

Required lamp row: default/false silent answer (including a long job past a periodic beat), true through normal news gates, stored answer still readable, and an immediate spoken follow-up after a silent answer. Fifth/lead own the night gate and deployment. No issue was closed or product promoted here.

Text logs have trailing blank lines normalized; the range-diff also has trailing spaces removed from context lines for Git whitespace checks.
