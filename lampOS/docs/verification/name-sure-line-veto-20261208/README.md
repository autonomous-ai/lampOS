# Sure-line veto: development replay, 8 Dec 2026

Part of #9660, based on lamp-voice `4a4279679e`. No audio/model/device run.
The original 7–8 Dec lamp-dbda recordings were already inspected; the
original labels and split are retained. This is not fresh validation.

## Exact production replay

`replay.rs` compiles the current production `name_rule.rs` directly and
applies `veto_sure_for_another_name` off/on after its original `decide`.
It reads only numeric/class metadata, never audio or transcript. Input:
Fourth's retained `.harness/kr4-on-arm-residuals-20261208/rust-input.tsv`.
The [summary](replay-summary.json) pins source, input and the independent
800-row metadata table by SHA-256.

From `lampOS/`:

```sh
rustc --edition 2024 -D warnings -O docs/verification/name-sure-line-veto-20261208/replay.rs -o /tmp/sure-line-replay
/tmp/sure-line-replay < /path/to/rust-input.tsv > /tmp/sure-line-results.tsv
```

All 739 lined off-results match the saved ON-arm baseline, whose bars are
`0.999,0.1,0.5,0.3,off,off,off`. The other 61 cases retain their saved quiet
outcomes (`0.999,0.9,-5`, carrier on); the candidate does not read them.

| Cohort | Calls admitted off / on | Non-calls admitted off / on |
| --- | --- | --- |
| All | 345/400 / 345/400 | 24/400 / 23/400 |
| Original held-out half | 182/209 / 182/209 | 11/206 / 10/206 |
| Original tune half | 163/191 / 163/191 | 13/194 / 13/194 |

Only case 0239 changes: Sure with an explicit other-name line. None of the
400 labelled call outcomes changes; this does **not** mean all 400 calls
were admitted. IDs/labels never enter the production predicate. The study's
separate setting named `frozen` is not this ON-arm baseline.

Retained inputs do not prove this class was available to that live request
before dispatch, or reconstruct conversation/carrier authority. A rule
refusal alone is not a suppressed reply. No goal gain is claimed.

## Gates

Host checks so far: all 22 standalone production name-rule tests pass;
all six added integrated `sure_line_veto` tests pass. The latter include
provider final-STT ordering before dispatch, zero simulated added wait,
an already pending second read, request isolation, and preserved conversation
and quiet-call carry. `cargo fmt --all --check` passes; the pinned documentation
checker reports 215 documents / 2,577 local links / zero broken.

Exact focused commands:

```sh
rustc --edition 2024 -D warnings --test crates/voice/src/second_provider/name_rule.rs -o /tmp/sure-rule-tests
/tmp/sure-rule-tests --test-threads=2 --quiet
cargo test --offline -q -j 4 -p lamp-voice --lib sure_line_veto -- --test-threads=2
```

Cargo uses `TMPDIR=/tmp`, `CARGO_TARGET_DIR=/Volumes/LampSSD/cargo-target/fourth-asker-observer`,
`nice -n 19`, four build jobs at most and two test/numeric threads.
Final strict all-target clippy passes for Voice and its six direct consumers
(Control, Cloud, Skills, Update, Memory, Voice Eval), after correcting the
example match described below. `cargo build --offline -q -j 4 --workspace`
also passes. Broad host tests and native Linux ARM64 checks remain pending.

```sh
cargo clippy --offline -q -j 4 -p lamp-voice -p lamp-control -p lamp-cloud -p lamp-skills -p lamp-update -p lamp-memory -p lamp-voice-eval --all-targets --message-format=short -- -D warnings
```
Host timing (`--bench`) measures paired 100 x 739 pure-function batches:
baseline plus guard off/on, excluding parsing, locking, journal and dispatch.
It is not individual-evaluation p99 or hardware latency. Device latency,
first-use feedback, slow STT and matched played results remain unmeasured.

Final source host timing, optimized standalone Rust, nice 19, 201 alternating
paired batches (first reported separately, 200 retained), ns/evaluation
averaged inside each 73,900-evaluation batch:

| Arm | First batch | Median batch | p99 batch | Maximum batch |
| --- | --- | --- | --- | --- |
| Off | 3.63 | 3.76 | 4.06 | 4.19 |
| On | 3.71 | 3.69 | 3.90 | 3.94 |

These near-equal nanosecond averages are noisy CPU microbenchmarks, not a
claim of improved latency or proof of the individual-evaluation target.
An earlier sandbox timing attempt could not set nice; it is excluded.

Independent read-only source-boundary audit retained privately at
`/private/tmp/fourth-sure-veto-audit.txt`. It confirms the guard placement and
notes the broad class semantics, unchanged cache lifetime and independent
reply-authority paths. It is not a final code READ-OK or a lamp clearance.

The first all-target clippy invocation found an exhaustive-match compile
error in the existing `name_rule_replay` example. Its match now includes
`sure_another_name`; that historical replay still calls only the unchanged
legacy decision and does not enable this guard. The initial exit 101 and
missing `Err(Refused::SureAnotherName)` arm are recorded here; the shared
clippy log is replaced by the rerun. Final all-target clippy passes.

A second independent audit read the final patch against `4a4279679e` and
found no material P1/P2 issue. It verified the production source hash above,
request snapshot, placement, census and disclosed broad-class/reply-authority
limits. It did not rerun tests or regenerate private cohort totals; retained
report `/private/tmp/fourth-sure-veto-final-read.txt`. It noted that the new
provider test does not activate actual prefix/name-repair paths, and the
worker test does not separately exercise every independent authority or
assert caller-state mutation. Those unchanged paths were source-reviewed,
not newly executed by that auditor. This does not replace a PR READ-OK.
