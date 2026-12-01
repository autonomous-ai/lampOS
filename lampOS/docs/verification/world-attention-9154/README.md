# World attention consumer: host verification (#9154)

Fourth, 1 December 2026. Code-only work; no lamp, camera, microphone,
provider, model or personal recording was used. All scene inputs are
authored numeric tracks or synthetic lines. Both switches remain off.

## Current stack and review boundary (10:20 task)

First requested ready-for-review dark landing on 1 December at 10:20.
The branch now starts at #9214 `fac4fc006bb127c56e03635c08a611d3ff9f1640`,
including its unchanged #9172 attention producer `95795c4e17`. The duplicate
producer carry `43f68accf2` was dropped: both have stable patch ID
`389363afd9a7bf57bf5d135d0dc0c0ae0e9e9d00`. The eleven #9161 world commits
are carried after that base, ending at `ccbe208e88`, followed by the three
consumer commits. The consumer-only review begins after `ccbe208e88`.

The old consumer head was `9df49ddf3f`; the rebase tip before new validation
was `19024ef39f`. All world runtime and WorldState contract bytes are unchanged.
The sole rebase resolution retains both independent reuse-decision notes.
One added actual-program bus regression checks serialized `attention:unknown`
at startup and after an unavailable observation, versus `attention:observed`
for an observed empty room with the same zero counts. Existing stale-source,
retirement and no-legacy-fallback tests remain required.

TWO READS: Seventh and Reviewer-three, on the new head. Previous approvals
and artifact hashes below describe the old head, not this combined stack.
The PR targets `lamp-voice`; #9214 and #9161 dependencies/order remain explicit.
After those parents land, remove their unchanged carries by rebase. All product
switches remain off; ready-for-review does not authorize activation. The
physical ROWs still gate any switch-on. No policy, reply permission, core-loop
override or product unit is changed by this consumer. Two away-facing tracks
still cannot establish EachOther. #9134's identity repair is not in this stack.

The native measurements and fingerprints below are retained historical
receipts for the old head. New-head gates and fingerprints are recorded
separately in `rebase-gates.json`; hardware latency is not remeasured here.
Formatting and strict all-target workspace Clippy passed. The three affected
crates passed 1,001 tests with zero failures or ignores, including 19 attention
bus/executable tests and the new JSON distinction regression (also run alone).
Documentation: 205 documents, 2,337 local links, zero broken. Full native
workspace tests/build were not rerun; new-head Linux/ARM64 CI follows on the PR.

## What the tests establish

- Unknown, observed empty and observed tracks remain distinct; missing
  attention never borrows independent legacy counts while enabled.
- Counts are coherent from one bounded observation. Only one track's
  conjunction of facing and mouth motion, plus a fresh nonempty heard
  line, can say Lamp. Split-track and two-away cases remain Unknown.
- Payload size/shape, declaration, envelope, source, clock, capture age,
  sequence and restart boundaries are checked. IDs are discarded at
  reduction. Output and diagnostics expose counts and closed states.
- Capture expires at 2 s even with a healthy eyes publisher, or a foreign
  publisher keeping the topic alive. SourceGone and quick restart with
  reused `f1` retire the old heard context. Queued pre-boundary heard
  events cannot restore it.
- Every attention message in the bounded drain applies retirement before
  the final state is published. A queued unavailable/empty observation
  followed by a positive cannot carry the earlier sitter's heard line.
  Rejected envelopes, declarations and read/bound failures retire through
  trusted local read time, even without an accepted cursor. Invalid
  claimed timestamps cannot poison recovery. A message gap also retires
  the old line while allowing the complete new capture to supply counts.
- The actual program has 17 subscriptions with attention off, 18 on,
  and creates no bus when `LAMP_WORLD` is off. Only exact `on` enables
  attention. Off omits the new optional field and retains the old schema.
- An unchanged-count snapshot renews before its short lease expires only
  when newer evidence extends it. After stopping world, the retained
  positive expires with its source capture, including the bus's existing
  50 ms transport grace. The reducer itself uses the strict deadline.

The retained-value test first waits for the received sequence to reach
the retained file: bus publication sends its datagram before writing that
file. The initial test killed world in that interval and found the older
Unknown. Fixing that test synchronization did not change product code or
weaken the post-stop positive/expiry assertions.

Reviewer-three and Reviewer-four subsequently held #9183 for two runtime
bugs: coalescing discarded a queued retirement boundary, and rejection
retired heard evidence only through the preceding accepted capture. Before
the fixes, the author's refusal regression failed (one pass, one failure
in that unit subset), and both real-bus queued-boundary regressions failed
(zero passes, two failures). The fixes apply each message's retirement
effects and use trusted read time for rejection. The 64-message bound and
the final-state-only publication remain. Diagnostics now count every
accepted attention message, not only the coalesced tail. The declaration
regression begins without any accepted capture; the refusal cases cover
foreign source, missing clock, future/repeated time, malformed JSON and
oversized payload, followed by recovery on a new line.

## Reproduce

From the standalone `lampOS` source directory, with Rust 1.96.0:

```sh
cargo fmt --all --check
cargo clippy --offline --locked -p lamp-world -p lamp-msgs -p lamp-voice-eval --all-targets -- -D warnings
cargo test --offline --locked -p lamp-world -p lamp-msgs -p lamp-voice-eval
cargo build --offline --locked --workspace
cargo run --release --offline --locked -p lamp-world --example world_attention_cost
cargo test --release --offline --locked -p lamp-world --test attention the_enabled_program_subscribes_and_reports_first_and_warm_arrival_latency -- --nocapture
```

The parent checkout also runs full-workspace, all-target strict Clippy:
an existing updater test includes an imager script outside standalone
`lampOS`, so that broader lint belongs in the parent checkout. Standalone
builds and the three affected crates' tests do not gain that dependency.
The cost example has a unique `world_attention_cost` target so a workspace
`--examples` build cannot overwrite the eyes parent's `attention_cost`. The
rename changed no runtime or test body. The original and renamed-probe
measurements remain in the JSON receipt as history. The later retirement
fixes change runtime code and require new measurements and binary hashes.

Historical source hashes accompany the old record in `source-sha256.json`.
New-head source hashes accompany the rebase results in `rebase-gates.json`.

## Historical native check receipt (before this rebase)

Mac 2, Darwin x86_64, Rust `1.96.0 (ac68faa20 2026-05-25)`, two Cargo
jobs, existing SSD target cache. The standalone tree contains source and
fixtures with no `.git`, outside the parent repository. All ten
fingerprinted files match the checked copy byte for byte.

- `cargo fmt --all --check`: pass in the standalone tree.
- Full parent-workspace all-target strict Clippy: pass.
- Standalone all-target strict Clippy for `lamp-world`, `lamp-msgs` and
  `lamp-voice-eval`: pass.
- Those three crates' standalone tests after the retirement fixes:
  **1,000 passed, zero failed, zero ignored**, including all 18
  real-bus/executable attention tests, the
  existing program tests, schema checks, exporter and switch inventories.
- Standalone `cargo build --offline --locked --workspace`: pass.
- Documentation link checker: **203 documents, 2,325 local links, zero
  broken**. The new plain switch description is 98 characters. No
  product service enables `LAMP_WORLD_ATTENTION`.

The initial two real-bus runs each passed 14/15 before the retained-write
synchronization fix described above; they are not relabelled passes.
The earlier 995-test run included that synchronization fix and passed
without a runtime change for that failure. The later review regressions
described above required runtime fixes; the current 1,000-test run includes
five additional cases and passes with those fixes. Formatting, both strict
Clippy gates, the standalone workspace build and both release measurements
were rerun successfully for the changed runtime. Linux CI and hardware
results are separate from these native checks and are recorded on the
draft PR.

## Measurement boundaries and release limits

Before implementation, the host target was under 1 ms for validation and
reduction of up to 16 tracks, and under 100 ms from publishing an input to
receiving the derived world snapshot. The latter includes the existing
50 ms idle poll; it is not a hard scheduler bound. The release cost probe
times envelope/payload validation, reduction and snapshot construction,
with message preparation outside the timer. Its off case measures the
ignored-input/library baseline; production off does not subscribe at all.
The executable probe alternates one and two synthetic tracks, publishes a
heard line and measures through receipt of the changed output: the first
input after startup and 11 rapid repeated samples. Process launch is
outside that boundary. This short burst is not a sustained 2 Hz cadence
measurement and makes no acoustic or camera-latency claim.

Release results are retained in [`host-timing.json`](host-timing.json),
including all 12 bus timings and the host executable SHA-256s:

| Reducer, 10,000 samples per mode, 16 synthetic tracks | First (µs) | Median (µs) | p95 (µs) | Maximum (µs) |
|---|---:|---:|---:|---:|
| Before fixes, off, original probe name | 5.040 | 0.048 | 0.049 | 5.040 |
| Before fixes, on, original probe name | 27.821 | 4.952 | 5.355 | 41.033 |
| Before fixes, off, unique probe name | 9.047 | 0.054 | 0.070 | 10.512 |
| Before fixes, on, unique probe name | 78.090 | 5.140 | 9.310 | 82.085 |
| After retirement fixes, off | 7.341 | 0.048 | 0.065 | 7.341 |
| After retirement fixes, on | 37.974 | 4.992 | 5.445 | 38.863 |

After the retirement fixes, the running release program measured
**53.772 ms first**, **0.4525 ms median across all 12**, and **57.548 ms
p95/maximum** from input publication to output receipt (nearest-rank
p95). The 11 rapid repeats ranged from 0.346 to 57.548 ms. The earlier
pre-fix run remains recorded: first/p95/max 56.094 ms, median 0.499 ms,
repeats 0.346–50.595 ms. Both use the same boundary and pass the stated
host aims in these samples. They establish neither a hard bound nor
real-lamp responsiveness. The complete path includes synchronous bus I/O
and the 50 ms idle poll, so reducer time is not end-to-end latency.

The current unstamped `voice/heard` path uses fresh wall and monotonic
timestamps from provider text arrival. It does not establish who spoke.
Known false includes unchecked. Per-face facing and mouth unknowns are
never counted as positive. The host tests establish these boundaries,
not real classification accuracy, lamp CPU/NPU cost or physical latency.

Activation remains separate: both parents must land, this consumer needs
its two reads, and First's artifact-pinned 10:00 lamp-dbda ROWs on #9134
and #9172 must pass. This document gives no installation authorization.
