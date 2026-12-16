# Setup walk review corrections, 30 November 2026

Part of #8971 / PR #9013. This record supersedes the two held parts of source `f8ab2a6101a49f9357b57983f03ae756b2f26173`: its name-derived import-suppression IDs and its missing exact entry phrase. The [earlier incident verification note](../setup-walk-incident-20261130/README.md) remains as a historical run record. This source is default-off; no attended attempt, lamp access, merge or train is represented here.

The corrected sidecar retains a bounded forgotten-import count tied to the original source. Surviving imported rows must match the source, and every original-source ID is unavailable for a new identity or pending reservation before writing. Missing rows cannot return on restart. Old per-person tombstone files and incompatible old readers fail closed. The product operation removes the person's structured sidecar row and scoped state; canonical files, retained copies and opaque root additive metadata remain within the operator procedure in [the trial protocol](../../setup-required-face-trial.md). This is not universal erasure of arbitrary extensions or forensic storage erasure.

The complete phrase “Hey Lamp, redo the setup” now uses the same exact-match setup control as the other supported complete commands. An idle request only arms its current confirmation; a fresh “yes” posts one bound start. Negated and embedded mentions do not arm it. The route test covers the exact phrase with missing proof, valid original input proof and revoked privacy authority.

## Source and host gate

Base `05ee70a8e40384b11c37fa892223c126b9da3247`; prior local head `f8ab2a6101a49f9357b57983f03ae756b2f26173`. The frozen standalone source has 9,862 files, including the preceding verification note. Manifest SHA256 `124633a487f6dcef78d73da1d33f977ec89fbaa0e812cced9748c6ee2ed764f2`; complete source archive SHA256 `0bbbd02aae97d073b3bea57133a75962502c47978d5b5bc0a8df98207f6286d2`. Final retained Voice test executable SHA256: fe8cb9b452932ee830c67a2c3404dbf77e87adbb89b8f528ef5025bc642cbc24. This note is added after the source freeze, not used as runtime input.

Mac x86_64, Rust 1.96.0. Cargo commands use `--locked --offline`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=1`, `TMPDIR=/private/tmp` and the retained external target directory.

- `cargo +1.96.0 fmt --all --check` and `git diff --check`: pass.
- `cargo +1.96.0 test -q --locked --offline -p lamp-msgs --all-targets`: 346 passed; the Messages doctest adds 1 pass (347 total).
- `cargo +1.96.0 test -q --locked --offline -p lamp-eyes --all-targets`: 573 passed, 5 ignored; Eyes has no doctests. The focused gallery component also passed all 24 cases plus the runtime forget-fence regression.
- Voice library selectors `onboarding::`, `turn_ledger::tests::`, `coordinator::setup_input_tests::`, `second_provider::tests::setup_input::` and `turn_taking::tests::setup_capture_rejects`, each with `--test-threads=1 --nocapture`: 572 + 20 + 5 + 5 + 1 = 603 passed. These include the idle request/yes regression and the exact phrase with valid, absent and revoked input proof.
- `cargo +1.96.0 clippy -q --locked --offline -p lamp-msgs -p lamp-eyes -p lamp-voice --all-targets --message-format=short -- -D warnings`: pass. `cargo +1.96.0 build -q --locked --offline --workspace`: pass.
- Documentation checker: `npm test` and `npm run check` in `.github/scripts/docs-links`: 9 tests passed; 203 maintained docs, 2,325 local links, 0 broken.
- The unchanged kit retains its 134-case pass and shell-syntax check. Script SHA256 `a762c4882c95ee7c468a7c7ccf36d0acd9dcd930bd92ddd93222951abe6acadd`; test script SHA256 `3c0dfbe5813e741a9a1ce87ea9a7ade16212fffcf1190443d85693a7ee84e2c6`. The review fixes touch neither script; they were not rerun to obtain another green result.

## Timing and prior failures

Four generated cut-to-fault-offer cases measure 3,041,491–3,044,457 us, including the existing three-second quiet gate, below the four-second host target. Proved-person-input-handler-return to fresh notice measures 165,854 and 149,692 us, below the two-second target. These exercise the actual bounded Voice worker and durable local writes with a generated Eyes peer. They do not measure audible onset, camera response, physical readiness or ARM64-board latency.

The erasure change reuses the original-source import already required by the writer. It adds bounded comparisons over at most 20 source IDs and 20 stored rows before writing, with no new file read, polling, network or interaction-loop work. Board and end-to-end forget latency were not measured.

The complete earlier Voice library run passed 8,633 tests, failed two new cancel-reason census cases and ignored 25; six short-path cases passed separately. The missing absent-face map entry was corrected and both census cases pass in the 20-test ledger run. Its complete integration run remains 295 passed and two timing failures. Early isolated repeats still failed light-call on the candidate. After local compilation finished, the exact f8ab2a610 and prior binaries each passed both timing cases (4/4); light-call medians were 3.184 ms final and 3.124 ms prior. Those comparisons neither erase the full-run failures nor establish their cause. Their action/bus/IPC/ring paths were identical. The missing-parent-workflow packaging test in the standalone tree passes both checks against the real repository. No green full Mac suite is claimed.

The complete earlier library/integration binaries, each failed source version, successful and failed raw logs, generated kit fixture trees and all source manifests remain local. Working evidence: `/private/tmp/third9013-switch-on-20261130/v7-review-fixes`; permanent archives: `/Users/d/lamp-research/setup8971-20261130`. Archives have per-file and whole-archive SHA256 checks; originals remain. No real participant data was handled by these corrections.

Native ARM64 and Linux strict lint are separate head-specific gates; actual runs, the checkout/tree and matched Eyes/Cloud/Voice artifact pins are recorded on PR #9013. Results from the held earlier source do not qualify this source. The current review and trial conditions are in [First's record](https://github.com/autonomous-ai/lampOS/pull/9013#issuecomment-7267813512); current retention decisions are in [the linked owner record](https://github.com/autonomous-ai/lampOS/pull/9013#issuecomment-7267794462). Device timing, recognition quality and physical readiness remain unqualified by these host checks.
