# Nightly scorecard collection

`lamp-scorecard` is the lamp-side producer for
[#9115](https://github.com/autonomous-ai/lampOS/issues/9115). Its product service
has `LAMP_SCORECARD=off`; the implicit extension is also off. The uploader is
Backend's separate component; this process has no network, microphone, camera,
speaker, motion or light access.
When explicitly enabled, it reads the journal through `journalctl` and writes
counts-only day bundles.
It never rotates, flushes, vacuums or restarts journald or another service.

The feature needs two quiet nights on an authorized lamp with the uploader,
plus the default-on and privacy reviews, before its activation gate is complete.
Local tests do not establish delivery, acoustic latency, or a two-night ROW.

The standalone rebase of #9163 includes #9131's collector because that parent
has not merged. Installation adds the binary, disabled service, fixed service
censuses and reset path even while collection is off. Systemd may create its
empty 0700 state directory; the disabled process exits successfully before
accessing the bus, state, runtime identity or journal. No implicit rows are
collected until both switches are enabled explicitly. Turning the collector
off also stops its retention and consent-cleanup work; it does not erase
previously collected days. Backend must still enforce consent at send time.
The installed unit joins Cloud's fixed health/exit-note census even while off.

The product reset plan now has **66 paths**, keeping #9211's peek state and
adding scorecard state. The current setup reader accepts **96** paths; the
obsolete #9128 prerequisite accepting only 65 is not carried here. Before this
plan ships, the previous installed/rollback setup must already accept 66 paths
(the #9211 reader does). Being default-off does not waive this install gate:
an older 64- or 65-path reader refuses the plan before wiping.

## What the first file says

The envelope is the existing closed
[`lamp-scorecard-measurements/1`](../tools/fleet-health/DATA_FORMAT.md), with
two records per completed local day by default:

| Metric | Method | Meaning |
| --- | --- | --- |
| Setup | `journal_setup_diagnostics_v1` | Fixed diagnostic-line counters remain in local provenance. `passed`, `opportunities`, and `unknown` are all zero because a journal supplies no setup-attempt denominator. |
| Presence | `journal_presence_markers_v1` | Exact duplicate rising markers are removed; consecutive gaps of at most 60 seconds form a cluster. `events` counts clusters, `durationSeconds` is null, and `unknown` is 1. |

An optional, default-off `LAMP_SCORECARD_IMPLICIT` extension adds six
[incomplete interaction diagnostics](nightly-implicit-signals.md) after the
separate consumer/Backend acceptance. It adds no headline score or reward.

Both original records have `complete:false`, `clockTrusted:false`, `build:"unknown"`,
`sample:false`, `channel:"current"`, and cohort `nightly-journal-v1`. Clock
synchronization now does not prove the historical entries' clock or build.
The journal cap on the current image is 20 MB and may retain only a few hours;
an empty scan never proves no events happened during a whole day.

The source digest binds the exact local `source.json` bytes, including its
newline. That file contains only fixed-vocabulary diagnostic counters,
timestamps, scan-quality counts and hashes. Raw messages, speech, names,
hostnames, paths, PIDs and boot identifiers are never retained there or in the
upload. The original journal is not copied to disk. One bounded line and
ephemeral parser values exist only while reducing the pipe. The optional
implicit reducer also keeps at most 4,096 transient journal cursor hashes for
deduplication; none are saved.

The existing `lamp-voice-eval export` service list includes `lamp-scorecard`
for counts of omitted journal lines. This adds a fixed part label to those
counts; it adds no exported message shape or free-text field.

There is no wake accuracy, answer correctness, or recognition score without
labels. There is no latency row: the existing first-provider-audio and
whole-piece speaker-handoff lines do not identify the first speaker write.
The additional journal diagnostic methods proposed on #9115 require a separate
fleet-health contract change before this producer can emit them. Before upload
rollout, the page's separate contract change must keep qualified headlines
beside newer diagnostics.

## When it runs and stops

The clock must be synchronized according to the existing read-only kernel
check. `lamp-local-time` follows `/etc/localtime`; no zone silently becomes
UTC. Work starts only in **03:00–06:00 local**, after **20 continuously
observed quiet minutes**. Required observations are fresh resting
`voice/state`, quiet `room/state`, report sharing enabled, and Voice's
validated, open 50 ms microphone-privacy lease. Unknown room state is not
quiet. Voice/room observations last less than three seconds; report state
lasts less than fifteen seconds.

Speech events, touch/pet/gesture events, held controls and hand pressure reset
the watch. Speech contents are never parsed. Invalid, lost, restarted, stale
or discontinuous observations reset it too. Restarting this process starts a
new watch. A wall-clock step, loss of synchronization, changed day boundaries,
privacy closure, activity or the end of the night window cancels collection.

The collector checks its gates between at most 8 KiB reads and at 20 ms
intervals when the pipe is idle. It owns one subprocess group, kills it on
cancellation/failure, and reaps its leader. A descendant holding stdout cannot
remove the deadline. The target is **at most 100 ms from observed activity to
stopping the journal reader**. This is distinct from microphone/touch detection
and from user-visible response latency, which require device measurements.
No new work runs synchronously in the voice process.
The product unit stops its whole control group, including a reader surviving
its parent, with a two-second stop deadline.

| Bound | Value |
| --- | --- |
| Nightly passes | One, durably reserved before identity lookup or collection |
| Shared collection allowance | 30 seconds and 32 MiB of pipe input across all days |
| Catch-up | The last seven completed local days, most recent first |
| Parser ceilings | 128 MiB input, 256 KiB per line, two million lines; the nightly allowance is stricter |
| Output | At most 16 KiB each for `measurements.json` and local `source.json` |
| Kept completed days | Seven; no unbounded upload retry queue in this process |
| Product service | Nice 19, idle I/O, CPU weight 5, I/O weight 10, 64 MiB memory maximum |

The reservation survives a crash or cancellation; restarting cannot replenish
it. An unfinished day is retried on the next eligible night while still within
the seven-day horizon. Already completed days are validated and never rewritten,
even if more journal history later becomes visible. Day boundaries use civil
dates, including 23/25-hour daylight-saving days. A malformed ledger, unsafe
file, read error, failed child, encoding/size limit or exhausted allowance
produces no partial day bundle and only a fixed diagnostic message.

Old counts are pruned once the trusted local day changes, checked at most once
a minute, even if privacy or sharing prevents collection. This bounded cleanup
reads no journal. Interrupted staging is removed before the next retention pass.
After a zone change, existing date slots remain immutable; new windows that
overlap a kept window are skipped, while other missing days can still run.

These limits are separate from memory's model-call allowance. There is no new
shared scheduler, model call or hidden claim that journal I/O spends model tokens.

## Backend boundary and privacy

Backend's pinned handoff is on
[#9115 c7276858977](https://github.com/autonomous-ai/lampOS/issues/9115#issuecomment-7276858977).
The hardware identity is `/var/lib/lampos-scorecard/identity.json`, with exactly
`{"schema":"lamp-scorecard-identity/1","lampId":"lamp-XXXX"}`. It has no
credential, account or cloud device ID. Cloud writes it atomically on startup
and sign-in and checks it against the signed-in lamp on upload. It is
`lampos:lampos`, mode `0644`, as corrected for the unprivileged Cloud service on
[c7277346935](https://github.com/autonomous-ai/lampOS/issues/9115#issuecomment-7277346935).
Missing or refused identity skips that night and logs one fixed line.

The collector alone owns `days/YYYY-MM-DD/` under that state directory.
It stages `measurements.json` and `source.json` in `.pending`, fsyncs them,
rechecks the live gates, then renames the complete directory without replacing
an existing day. Directories are 0700 and files 0600. A single-writer lock,
descriptor-relative operations, no-follow opens, bounded regular-file reads
and no-replace publication fence interrupted and competing writes.

Backend reads only `measurements.json`, sends those exact bytes, and never
modifies, moves or deletes a day bundle. Backend owns `uploads/YYYY-MM-DD.json`
and its acknowledgment/retry rules. Reading a file is not acknowledgment of
Backend storage. The collector never writes in `uploads/` or to `identity.json`.
The uploader must independently recheck the current report choice immediately
before sending. A previously read file grants no permission to send after a
stop. After off/on, it must refuse windows predating the new choice even if
the collector has not yet restarted or completed its durable cleanup.

An observed reports-off choice stops work, persists the refusal, and clears
collector-owned days. Re-enabling excludes days overlapping that stopped
period. A durable report-choice timestamp also excludes older history if the
collector was not running when the person stopped reports. Unknown consent
inhibits work and cannot create a new yes. Backend separately stops uploads,
clears its acknowledgment state and removes its stored nights. Factory reset
stops the service with `lampos.target`, verifies the writer has exited, and
clears the entire scorecard store, including identity and uploads, while
preserving the empty service directory and its mode.

A durable cleanup obligation survives a crash between recording consent and
removing days; startup finishes it before allowing collection. A no is effective
even without a trusted clock. Re-enabling waits for a trusted, supported time
boundary, so an unsynchronized clock cannot permit backfilling a stopped period.

Proposed product privacy-policy line for review:

> The lamp sends nightly diagnostic counts to its fleet scorecard. These reports
> contain no audio, images, speech, names or face prints. You can stop sharing
> reports in the app or by voice; stopped periods are not filled in later.

## Reuse and verification

The Rust reducer preserves the existing JS setup/presence grammar and diagnostic
semantics, checked by synthetic cross-language fixtures. It does not run Node
on the lamp. Scheduling reuses `lamp-local-time`, typed Bus observations and
the kernel clock check. Child ownership follows Cloud's bounded query reader;
private atomic storage follows existing descriptor-relative Records patterns.
The V1 voice-metrics design was inspected for bounded background work and honest
measurement boundaries; no V1 runtime, HAL, Go service or telemetry client is
required by this implementation.

From the standalone `lampOS` root, with Cargo output directed to the build SSD:

```sh
cargo fmt --all --check
cargo clippy -q -p lamp-scorecard --all-targets --locked -- -D warnings
cargo test -q -p lamp-scorecard --locked
node crates/scorecard/scripts/check-journal-parity.mjs
set -o pipefail
cargo run -q -p lamp-scorecard --example synthetic-scorecard --locked | node crates/scorecard/scripts/check-measurements.cjs
cargo run -q -p lamp-scorecard --example cancellation-probe --locked
```

The local macOS process fixture on 30 November 2026 measured 20 cancellations:
first 17.4 ms, median 9.8 ms, p95 28.2 ms, maximum 28.8 ms, from the scheduled
activity instant to return after child cleanup. It exercises slow process
output and repeated readers; it does not measure Bus detection or lamp I/O.

Installer, reset, service/switch/binary censuses and source-only portability
are additional gates. The default-off process must make no Bus/state/identity
access. Tests cover unknown/stale quiet state, privacy/consent/activity stops,
restart/clock rollback, DST catch-up, failed/slow child processes, immutable
publication, symlinks, malformed state and private-input canaries.

The authorized two-night ROW must record each night window and build, automatic
file creation and Backend acknowledgment, exact payload hashes, and the page's
automatic appearance of diagnostic rows. Check a cold start, repeated activity,
privacy closure, reports-off/on, unavailable journal, slow storage, no network,
and recovery. Compare voice and touch feedback latency with collection idle and
running on the same lamp. Keep raw journals and private evidence off GitHub;
publish only counts and conclusions. No install, SSH, restart or played round
is implied by the local test commands above.
