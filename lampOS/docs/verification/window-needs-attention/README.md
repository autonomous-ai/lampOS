# Multi-person conversation-window candidate

Part of #9157, following First's 1 December 07:35 assignment and 07:46
confirmation of the conservative visual proxy. Default off; code-only.

The current simple-call rule answers a line begun within twenty seconds
of the lamp's last words. With `LAMP_WINDOW_NEEDS_ATTENTION=on`, the
candidate holds that line only if a fresh capture overlapping it observes
at least two tracks, exactly one moving mouth on an explicitly away-facing
track, and every other mouth explicitly still. One person, unknown or
ambiguous evidence preserves current admission. Explicit calls and
lamp-owned turns retain priority. Both ordinary and kept lines use the
same decision, before the fifteen-second call carry.

This is visual overlap, not acoustic speaker identification. The reader
uses only the newest observation: if it is after the line ended, the
candidate leaves admission unchanged. Provider delay can therefore reduce
coverage. A physical comparison must measure missed room-talk holds as
well as wrongly held intended replies. No host test establishes a change
in bad moments per hour.

## Source and dependency

The consumer starts at `95795c4e17de28551334753fc09b25d6508e09b8` on
`fourth/window-needs-attention`, based on `lamp-voice` `977389ddb5`.
That starting commit carries #9172's producer unchanged from
`bf99ca7d929e7196aaf98eba65ee746e8ad03132`; both have stable patch ID
`389363afd9a7bf57bf5d135d0dc0c0ae0e9e9d00`. It is a dependency, not a
second producer implementation. Landing requires the parent and a clean
consumer rebase. `source-sha256.txt` pins the candidate's changed runtime
and test sources without a self-referential commit hash.

## Host validation

The native host is macOS Intel, Rust 1.96.0. A source-only lampOS copy in
`/private/tmp`, outside the parent repository and without `.git`, checks
that the consumer does not require the legacy OS at runtime or to build.
The inherited imager test and voice memory-probe packaging audit read
parent-repository files. Full all-target workspace lint and that packaging
audit use the parent checkout; affected-crate all-target lint,
affected tests and workspace build use the standalone copy. Direct
voice dependants are also tested in the parent checkout. Linux CI is a
separate required gate.

The first complete affected-crate run reached the voice library with
8,461 passing, three failing and 26 ignored tests. The three failures were
unchanged timed-process tests; each passed in an exact isolated rerun on
these same bytes, without code changes:

- `coordinator::motor::tests::privacy_does_not_hide_actual_discard_or_close_failure`
- `coordinator::motor::tests::unresolved_cleanup_removes_the_service_mute_restart_token`
- `privacy_bus::tests::a_worker_stalled_past_its_control_queue_is_a_held_up_attempt`

The first two timed out starting their child; the third's delayed worker
reported a three-second-old control message before the expected queue-full
observation. The original failures remain part of this receipt. Per the
joining guide's loaded-Mac timed-process rule, the whole suite is not rerun
to obtain a clean result; green ARM64 remains required. Cargo's unreached
voice targets, doctests, voice-eval and downstream tests are run separately.
The first run also passed 322 tests before the voice library. The explicit
reader timing probe uses the unoptimized host binary; it is a diagnostic,
not an assertion against scheduler wall time.

The unreached-target run passed the voice binary test and all 293 `it`
integration tests, then found the inherited `memory_probe_absent` audit's
parent workflow dependency: one of its two tests passed; the other could
not read `../.github/workflows/lampos-arm64.yml` outside the source-only
copy. That test source is unchanged. The audit runs from the parent
checkout; the remaining runtime targets stay in the standalone copy.

The downstream batch passed 619 cloud tests (four ignored) and 419 control
library tests, then failed the unchanged timed control test
`camera::tests::fps_now_is_the_eyes_rate_whoever_streams_and_however_slowly`:
its frame-rate result was 4.7 fps against a 5–15 fps assertion. The test's
own comments document load-dependent timing. It passed an exact isolated rerun
on the same bytes (1.60 s test runtime), with no control code changes. The
remaining downstream targets are recorded below.

The optional memory/skills/update batch was stopped during its long storage
stress tests after 854.072 s. It has no completed suite summary and is
**incomplete**, not a pass. This private voice change does not change those
crates' API; exact-head ARM64 CI remains the downstream gate.

## Final kept-line boundary correction

Final self-review found that the first owned-kept-line shortcut could add
an admission for an empty or out-of-window line. The final code instead
skips only the new attention reader for an owned line, then uses the old
window, carry and no-words rules. A regression matrix covers one observed
person, unknown attention and two observed people across those boundaries,
comparing enabled and disabled behavior. Ordinary explicit-call priority
is unchanged.

The broad native run above is pinned by
`source-sha256.before-kept-own-fix.txt`. Final formatting, strict parent and
standalone lint, simple-call/kept-caller/attention tests and the standalone
voice build use `source-sha256.txt`. Each stage in `host-gates.json` names
its snapshot. The reader source and component timing are unchanged; the
earlier full-worker integration timing precedes this final correction.

Final corrected-snapshot gates pass: `cargo fmt --all --check`; strict
whole-workspace all-target Clippy in the parent; strict all-target voice
Clippy in the standalone copy; 36 simple-call tests, 17 kept-caller tests,
and 21 attention-filtered tests (one intentionally ignored timing probe);
and `cargo build -p lamp-voice` in the standalone copy. These test filters
overlap, so their counts are not added as unique tests. The first kept-caller
filter selected zero tests; the corrected `held_keeps_caller::` filter ran
17, and the zero-selection attempt remains in the JSON receipt. Final
source hashes match the standalone files. Documentation links: 204 pages,
2,332 local links, zero broken. Exact commands and outcomes are in
`host-gates.json`; no blanket all-native-tests-green claim is made.

Initial failures are retained, not counted as passing checks: Unix-socket
fixtures could not bind inside the sandbox; the unrestricted run then
found a synthetic publisher missing its monotonic clock stamp. That test
fixture now stamps the same clock as the production eyes publisher. Three
existing `Seen` fixtures needed the new line-end field during compilation.
The first formatting gate found the new module declaration out of order;
only that declaration was moved. These corrections did not relax the
hold predicate or freshness checks.

## Self-read and limits

- Wrong person: there is no acoustic binding or recognition-based admission;
  track IDs are parsed only to validate the existing contract, then dropped.
  One-person, observed-empty, unavailable, stale, malformed, foreign-source,
  source-loss and restart cases do not retain an old hold.
- Stop/privacy: existing interruption and privacy handling remain outside
  this candidate. A cached verdict can affect only an overlapping line;
  unavailable attention, source loss and expiry retire it. Existing stop
  regressions run with the broader voice tests. No captured line, name,
  picture, embedding or face ID is added to logs, memory or exports.
- Off: neither a reader nor a topic subscription exists without both
  `LAMP_SIMPLE_CALL=on` and exact `LAMP_WINDOW_NEEDS_ATTENTION=on`. The
  off/no-bus and explicit-call tests cover both admission paths.
- Census: the switch is in worker environment forwarding, the environment
  census and both switch tables; no product unit enables it.
- Latency: no thread, inference, network call or wait is added. Each decision
  drains at most 64 datagrams and accepts at most 4,096 payload bytes. Bus
  declaration, retained-message and source-lease reads are synchronous;
  their filesystem wall time has no hard bound. Freshness is checked again
  after I/O, with a synthetic slow-I/O expiry regression. The predeclared
  decision CPU target is under 1 ms.

Seventh and Reviewer-three are the assigned reads. The draft stays off
pending those reads and a separately authorized, artifact-pinned comparison
against the current loop. No lamp, person recording, deployment or physical
latency/accuracy result is part of this change.

## Decision cost

The predeclared target was under 1 ms CPU for the bounded decision. A first
`holds` call in a fresh, unoptimized full voice test process used **8.562159
ms CPU / 34.726332 ms wall**, missing that target. Its 100 repeated calls
had **0.189571 ms median / 0.358927 ms maximum CPU**, and **0.188300 ms
median / 0.408536 ms maximum wall**. This cold full-debug result is retained;
no runtime change was made to hide or move it.

An optimized component probe used byte-identical copies of
`window_attention.rs` and `window_attention/tests.rs`, preserving their
module layout, linked directly to the same standalone `lamp-bus` and
`lamp-msgs` sources. All resolved dependency versions match the workspace
lockfile; Rustix uses voice's same pinned version and features. Its first
call used **0.251604 ms CPU / 0.246708 ms wall**. The 100 repeated calls had
**0.095616 ms median / 0.232021 ms maximum CPU**, and **0.095059 ms median /
0.245162 ms maximum wall**. This meets the component CPU target in that
probe, but is not a measurement of the complete optimized voice binary or
a lamp. The initial probe compilation failed on the temporary import's
module layout; copying the two files unchanged into their normal relative
layout fixed the measurement harness only.

Both probes time `Reader::holds`, including bounded socket drain,
declaration/latest/source-lease reads, parsing, validation and scratch
clearing. Construction and synthetic publication are outside the interval;
CPU clock calls straddle the wall interval, so a small CPU-over-wall delta
is expected. The capture clock is fixed by the synthetic fixture to
isolate decision cost. The full probe command is in `host-gates.json`; the
optimized probe runs the same ignored test with `--release --offline
--locked --lib` in the temporary component crate. The ordinary bulk run
ignores this diagnostic; the explicit invocation passes it.

The earlier warm-process full-worker debug probe measured the kept-line
admission path including bus I/O: off **97 ns average**, first enabled
reader call **237 microseconds**, repeated **146 microseconds average /
158 microseconds maximum**. These are host component/integration samples,
not matched device response latency or bad-moments-per-hour evidence. The
cold full-binary and physical latency questions remain open for the draft.

On the **final corrected snapshot**, the full-worker debug timing probe
ran explicitly in a fresh test process: off average **11.785 microseconds**,
first enabled decision **19.728638 ms wall**, repeated **220.98 microseconds
average / 446.52 microseconds maximum wall** (100 reads). Initialization
and host scheduling make these cold and warm-process samples different;
this is not a controlled before/after performance claim. The final first
call's wall time remains a limitation. The optimized unchanged-reader
component figures above do not establish full-worker or lamp latency.
