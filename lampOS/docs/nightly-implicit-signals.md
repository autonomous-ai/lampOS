# Nightly implicit-signal diagnostics

[#9158](https://github.com/autonomous-ai/lampOS/issues/9158) extends the
[nightly collector](nightly-scorecard.md) behind
`LAMP_SCORECARD_IMPLICIT=on`. It is **off unless explicitly set**, absent from
product units. The outer scorecard is also off in its product unit; enabling
the extension still requires that collector, reporting, privacy and
quiet gates. No new subscriptions, live event recorder, voice callback or
network connection are added.

The first builder's
[23:20 scope](https://github.com/autonomous-ai/lampOS/issues/9158#issuecomment-7284516474)
is six incomplete diagnostic rows, with strict observed subsets and unknown
exposure. **These are not yet reward inputs and never qualify a headline.**
They cannot judge satisfaction, answer quality, the person speaking, or unique
interactions. A stop may be helpful; another request may be a continuation.

## Contract and meaning

The existing `lamp-scorecard-measurements/1` envelope holds the original two
rows plus these six, in this order. Each new row uses `nightly_export`, cohort
`nightly-implicit-v1`, integer `events` and `unknown`, and
`durationSeconds:null`. All remain `complete:false`, `clockTrusted:false`,
`build:"unknown"`. The page must show totals with **rate unknown**. A civil
day, service uptime, retained presence state or the span of journal timestamps
is not hours of use.

| Metric / method | What `events` counts now | What remains unknown |
| --- | --- | --- |
| `cut_ins` / `journal_cut_ins_v1` | Distinct journal records of the second/provider route's explicit cut-in note being told to the model. | Acoustic overlap, actual person speech, unique interruptions, and coverage. The current simple-call route suppresses these legacy note paths. |
| `stops` / `journal_stops_v1` | The second route's explicit spoken-stop classification **over** the lamp's answer. | Actual speaker cessation and physical stops. A tap observer, plain Controls Stop and name-detector stop are unknown evidence. The separate **just after** and quiet-run stop markers do not count as overlap. |
| `repeats` / `journal_repeats_v1` | Zero qualified associations in this journal version. | Each recognized simple call/window/call-carry admission contributes unknown evidence. Request IDs reset inside a service invocation; there is no safe admitted-request/answer-end join or semantic repeat label. |
| `pull_aways` / `journal_pull_aways_v1` | Zero qualified associations in this journal version. | Recognized slide-close, enabled plain-mode mute-request and successful volume-action records contribute unknown evidence. They do not prove an applied physical decrease or action within 30 seconds of confirmed speech. |
| `false_starts` / `journal_false_starts_v1` | The exact name-wake/no-answer re-sleep decision after the 15-second guard. | This does not mean no words were spoken: held words can lead to the same decision. Zero final STT words, wordless holds and carried-word stop/never-mind withdrawals contribute unknown evidence separately. |
| `engagement` / `journal_engagement_v1` | The exact simple-call **begun within 20 seconds** Play decision. | This is a policy-admission subset, not delivered audio or engagement quality. A call has priority over that reason, and the source window uses an estimated audio end. Other call admissions contribute unknown evidence. |

`unknown` starts at 1 for unproved coverage/exposure, including an empty scan.
That floor is a coverage marker, **not one measured missing opportunity**.
Unclassifiable matching observations, refused positive markers, malformed
records, loss notices and clock reversals add unknown evidence. These are
observations and gaps, not disjoint people or episodes. Never compute a success
ratio from `events / (events + unknown)` or sum these metrics into unique
interactions. The current producer never emits a positive denominator.

Only complete anchored grammars from the corresponding unit are recognized.
The source pin is `88fde7147bba6cd96628adeb3a113cca65bb9efb`:

- `crates/voice/src/second_provider.rs`: cut-in notes, classified spoken
  stops, final-STT word counts and carried-word withdrawals.
- `crates/voice/src/second_provider/worker.rs`: simple-call Play reasons.
- `crates/voice/src/hand_controls.rs`: name-wake re-sleep guard.
- `crates/controls/src/{main,privacy}.rs`, `crates/actions/src/server.rs`,
  `crates/name/src/main.rs`: unclassified control/action/detector evidence.

The test fixture reproduces these emitted grammars with synthetic numbers;
it is not a device journal or a live coverage result. Source lifecycle records
such as `input_admitted`, `hand_control_cancel` and `turn_finished` go to
session metadata, not journald. This collector does not open those files.

## Identity, bounds and privacy

Deduplication is by the journal's `__CURSOR`, hashed in transient memory.
A valid scalar cursor is 1–512 visible ASCII bytes. Missing, invalid or
oversized cursors turn a matching positive marker into unknown evidence.
At most **4,096 matching record hashes** are retained for one day reduction.
The set never evicts a key: at capacity, further unseen markers remain unknown
and old replays remain duplicates. Re-emitted decisions with different journal
cursors are separate observations, not proof of separate interactions.

No request, PID, runtime/service invocation, boot, cursor, control name,
localized response or free-form string is retained in the counts. Exact
record identifiers are never used as person identifiers. There is no
cross-record or cross-day temporal join: journal receipt time is not input
acquisition time, speaker start or speaker end. The tests explicitly keep
20-second and 30-second candidate associations unknown on both sides of their
boundaries, including request-number reuse.

The existing 32 MiB / 30-second shared nightly allowance, 8 KiB read chunks,
20 ms cancellation polling, seven-day retention, atomic private storage and
16 KiB per-file limits still apply. Regex initialization runs outside the
interactive path and is followed by a fresh permission/budget check before
starting the reader. The target remains at most 100 ms from observed activity
to reader cleanup; local process timings do not establish lamp latency.

## Compatibility and activation

With the implicit switch unset or `off`, newly collected files keep the original
two-row form and identifiers. With it `on`, the six methods have separate
method/cohort-based identities. The new reader accepts both forms. Completed
days are immutable: toggling the switch does not rewrite old days or fill in
missing rows. Switching this diagnostic extension off stops creation of new
rows; withdrawing sharing uses the existing reports-off cleanup and Backend
send-time consent gate.

The old collector/page rejects the eight-row extension. **Ship the reader
while the switch is off, and keep a capable previous-build reader before any
activation.** A rollback to an older reader refuses extended day files rather
than misreading them; do not delete evidence to work around it. The first two
rows' existing contract pin remains unchanged until the new consumer and
Backend acceptance are both explicit. No product enablement or upload
activation is part of this PR.

Builder #4 owns the six consumer method rows against #9135's contract. Backend
must explicitly accept the tested new contract head before any activation.
Two privacy reads, the collector's existing prerequisite/ROW gates, and the
authorized two-night delivery and voice/touch latency checks remain open.

The later core-loop track supplies owner-scoped count-only voice events for
cut-ins and confirmed playout boundaries; the first builder routes control and
volume evidence through #9145's `actions/done`. Validate their actual fields,
ownership, coverage and clock contract before replacing these journal methods.
Receiving a new topic alone does not prove hours of use or remove unknowns.
Use a new method/cohort for changed counting semantics; do not silently mix
journal decisions with accepted live events.

## Local verification

Run from the standalone `lampOS` directory with Cargo output on the build SSD:

```sh
cargo fmt --all --check
cargo clippy -q -p lamp-scorecard --all-targets --locked -- -D warnings
cargo test -q -p lamp-scorecard --locked
node crates/scorecard/scripts/check-journal-parity.mjs
cargo run -q -p lamp-scorecard --example implicit-scorecard --locked
cargo run -q -p lamp-scorecard --example cancellation-probe --locked -- --implicit
cargo run -q -p lamp-scorecard --example reduction-probe --locked -- --implicit
```

Validate the synthetic eight-row envelope against Builder #4's pinned consumer,
including an attempt to mark every diagnostic complete/trusted: none may become
a headline. Repeat builds/tests from a source-only copy. Local fixtures cover
grammar lookalikes, exact journal replay, capacity, private canaries, disabled
process behavior, old two-row files, explicit null exposure and immutable days.
They establish no acoustic result, real-device counts, or cloud delivery.

Actual Rust output passed the #9135 consumer at
`1cd40630cd235964a540a65e3ea7f1529db8748d`, contract SHA-256
`cd7d05e664deac6a9b2a65c74aec74082bcd584cf88ef16f790fae871b046a5e`.
Its six boundary descriptions match the observed subsets above; no unique
episodes, actual playout, repeated intent, or post-speech decreases are claimed.
`scripts/check-implicit-measurements.cjs` under the scorecard crate takes the
consumer directory and its pinned contract SHA as arguments, with the
`implicit-scorecard` example's JSON on stdin. It checks all six rows, unknown
usage, closed/private fields, and 48 attempts to promote a diagnostic method
into a headline. This test is not Backend acceptance or browser verification.

The 30 November macOS debug-build probe used 100,000 synthetic window-admission
records (25,000,000 bytes), fed in chunks of at most 8 KiB, three passes per
mode. Off: 3.82–4.21 s total, 19.3 ms cold grammar initialization and 4.4 ms
worst measured chunk. On: 7.91–8.46 s, 34.8 ms cold initialization and 31.5 ms
worst chunk. Repeated initialization was at most 20 microseconds. These are
local workload bounds under concurrent build load, not a device throughput
promise; the shared 30-second night deadline still cancels slow readers.

Twenty process cancellation trials per mode measured scheduled activity to
return after subprocess-group cleanup: off first 16.2 ms, median 12.9 ms,
p95 22.9 ms, maximum 26.4 ms; on first 10.9 ms, median 4.9 ms, p95 10.9 ms,
maximum 25.9 ms. Scheduler variation is not evidence of a speed improvement.
Neither probe measures Bus detection, acoustic output or lamp storage.
