# Local name-isolation evidence (#9112)

30 November 2026. Rust 1.96.0, native `x86_64-apple-darwin` and cross-target
`aarch64-unknown-linux-gnu`. The implementation is pinned by
[source hashes](source-sha256.json), relative to the standalone `lampOS/` root.
The starting integration base was `097f4f78c`. A later rebase containing only
unrelated updater changes does not change those implementation hashes.

## Before and after

Four new `sitter_swap_9112_*` regressions failed on the old identity policy
and passed after the change. They cover the first missing look, B arriving
within five seconds, A returning after three seconds through A's enrolled
match, and the full recognition threshold. Synthetic prints establish policy,
not model accuracy. Tracker tests include 0.2, 1 and 3 second gaps with an
explicit missing look, nearby boxes, two faces, reordering and camera resets.
The lamp ROW must determine whether a physical fast swap actually produces
that missing look.

The voice baseline failed its scope assertion: after A's known files were
removed while f1 remained visible, SESSION admitted both `recall` and
`remember` as synthetic A. This was not a socket setup failure. Three new
engine tests exercise 192 transitions across sixteen combinations of own-track,
sticky, session and carried-memory switches, before and after cache refresh.
They check prompt context, memory reads/writes, notes and hits. The separate
existing fresh-empty-view conversation hold is preserved; a visible unknown
face and unavailable eyes remain distinct from a fresh empty view.

Independent source review found camera-generation/reopen, publication-reader
A/B/A interleaving, and capture-time freshness gaps. Those were corrected,
including the follow-up unchanged-refresh and failed-print deadline cases.
There are deterministic regressions for each library boundary. This local
read is not either of the required official TWO READS.

## Completed local checks

Commands below run from `lampOS/` with two build jobs unless specified.

| Command | Result |
|---|---|
| `cargo fmt --all --check` | Passed on the source-only copy; final `cargo fmt -p lamp-voice --check` also passed after its equivalent assertion-only lint correction. |
| `cargo clippy -q --offline --locked -p lamp-eyes -p lamp-msgs --all-targets -- -D warnings` | Passed. |
| `cargo clippy --offline -q -p lamp-voice --lib --tests --message-format=short -- -D warnings` | Passed after replacing one test's cloned single-item array with `std::slice::from_ref`. |
| `cargo test -q --offline --locked -p lamp-eyes -p lamp-msgs -- --test-threads=2` | 844 passed, 5 existing ignores, no failures, across library/binary/example/doc suites. The eyes library has 503 passes. |
| `cargo test --offline -q -p lamp-voice --lib -- second_provider::tests::person_scope_seen memory_scope::tests session_person::tests --test-threads=2` | 178 passed, no failures or ignores. |
| `cargo test -q --offline --locked -p lamp-voice --lib -- speaking_faces::tests known_faces::tests --test-threads=2` | 134 passed, no failures or ignores, including both publication interleavings. |
| `cargo build -q --offline --locked --workspace` | Passed from the source-only copy. |
| `cargo clippy -q --release --offline --locked -p lamp-eyes -p lamp-voice -p lamp-msgs --all-targets --target aarch64-unknown-linux-gnu -- -D warnings` | Passed in the offline Linux build container with one build job; the sequential gate advanced to the release build. |

The source-only native build/tests ran outside the parent repository. Linux
mounted only the standalone source at `/src`, with networking disabled. The
first expanded Linux voice-test check was killed at its 5 GiB container cap;
the rerun used 12 GiB. Initial sandbox runs also refused local Unix sockets;
the authorized local-socket reruns above passed. No tests were newly ignored:
`who.rs` grew from 131 to 140 test attributes, `bus_out.rs` from 25 to 29 and
`permit.rs` from 9 to 10. Old tests that expected the removed carryover paths
now require the new policy.

The 178-test run and native source-only copy preceded the equivalent one-line
assertion lint correction; final strict native/Linux clippy checked that
corrected assertion. All production source hashes and both new file-reader
tests match the pinned implementation. Terminal results of the full Linux
release build and exact-PR-head CI are tracked on the PR; this receipt does
not claim completion of those runs.

Documentation checks use `.github/scripts/docs-links`: `npm ci --ignore-scripts`,
`npm test`, `npm run check`; nine checker tests passed. The final check covered
201 documents and 2,314 local links, with no broken links.

Initial PR CI rejected one plain-language switch summary because it exceeded
the release notes' 110-character limit. The shortened sentence passes the
repository-root gate `cargo test --offline --locked --manifest-path
.github/tools/lampos-promote/Cargo.toml`: 58 tests passed, including all sixteen
notes tests. This correction changes documentation only; the Rust hashes above
remain unchanged.

## Limits

No lamp, model inference on real people, enrollment trial or hardware latency
was measured. No recognition-rate or day-one/day-seven claim follows from
these tests. Existing enrollment protocols and already-admitted voice requests
are not redesigned here. Revocation targets the completed lost-face look;
the existing voice refresher runs every 200 ms, which is not an end-to-end
latency measurement. The [two-person ROW](README.md), exact-head CI, TWO READS
and the product owner's yes are still merge gates.
