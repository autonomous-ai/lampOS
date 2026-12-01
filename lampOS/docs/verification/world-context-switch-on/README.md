# World and voice room context: conditional product candidate

Prepared 1 December 2026 for #9154 / #9152. **Draft, no reads requested.**
This is not permission to install, activate or merge. Open for reads only if
both the owner's blind room-context test and the matched interleaved run
support it. First's 09:47 schedule puts the isolated arms after tonight's run.
The planned 10:00 session is a gate, not a result recorded by this document.

## Scope and stack

Two product-unit settings change: `LAMP_WORLD=on` in lamp-world and
`LAMP_VOICE_WORLD_CONTEXT=on` in lamp-voice. Runtime source is unchanged.
The binary defaults remain off unless explicitly set to `on`. Policy shadow,
voice goals, world attention and attention-window switches remain as before;
this candidate does not enable them. It does not change who gets answered.

Base: `90982870fca178c5087aecc21fa6d7c861107b9c`.
The branch carries all 11 commits of [#9161](https://github.com/autonomous-ai/lampOS/pull/9161)
at `799deda6e2b2b4dc89041de6427c3dd21cb96ddd`, then all 10 commits of
[#9164](https://github.com/autonomous-ai/lampOS/pull/9164) at
`cdb4768758d44d0d184cdde7ae36c376ccebd482`. All 21 stable patch IDs match.
The carried-parent tip is `05923bfab9d1221d33bcf6e5474e6661665fb30c`;
review the candidate's own changes after that tip. Parent reads do not
constitute reads of these changed product defaults. Both parents must land
before this candidate can ship; rebase away the unchanged carries then.

## Exactly what the voice gets

On each second-route turn, `world_told::fact` reads the bus's kept latest
`world/state` while assembling the system message, after the light facts.
There is no wait for a new snapshot, inference or extra network request.
The local file read is synchronous and has not been timed on this candidate.
At most 120 words are added, made from these counts and finite states:

- People in view, including observed zero; known count capped at people;
  positive facing count capped at people.
- If someone is talking: to the lamp, to each other, or unspecified.
  Multiple recent voices are mentioned only at a count of two or more.
- Time since the lamp spoke and a recognized kind: answer, reminder,
  greeting or other. An unknown kind is omitted.
- Positive active-task count; privacy closed or unknown (open is omitted);
  quiet hours when true; room busy when true.

No input string is copied into the line. No names, person identifiers,
embeddings, pictures or anyone's words are added. `conversation_open`,
`window_left_ms`, `muted`, `seq` and `at_ms` are not rendered. Unknown fields
are omitted; unknown privacy is never described as open. This claim is about
this added line: the existing independently gated known-name line is unchanged.

A bus-expired snapshot is rejected. Without a declared lifetime, freshness is
at most 3 seconds, with the existing 1-second future-clock tolerance. Missing,
unusable or expired data adds nothing. Off, or with no bus, the preexisting
message is unchanged. Example fixtures add 31 words / 142 bytes for one known
person, or 44 words / 211 bytes for two people; the parent's 40–60 token figure
is an estimate, not a measured latency or billing result.

## Saved lamp-dbda evidence, with boundaries

The A/B evaluator journals do **not** collect lamp-world. Their record counts
cannot measure its bus rate. B3 has one service-lifetime CPU total, 29.100 CPU
seconds at the 04:30:40 stop, but no saved exact process start, isolated RSS
series or successful B3 bus capture. An exact B3 CPU percentage is unavailable.

Separate later saved ROW outputs supply the following historical costs,
**measured with other trial switches on**. The isolated arm's measurements
will replace these figures for the switch-on decision (First, 09:47):

| Local nominal window, 1 Dec | World CPU mean / highest sampled interval, one core | Maximum sampled RSS | Outgoing world/state |
|---|---|---|---|
| 05:12:42–06:12:42, integration artifact | 1.3% / 1.7%, 361 samples | 2.9 MiB | 3,665 snapshots; 1.02/s; longest observed gap 1,031 ms |
| 06:21:36–06:36:36, own artifact, quiet empty room | 1.2% / 1.5%, 91 samples | 2.9 MiB | 888 snapshots; 0.99/s; longest observed gap 1,025 ms |

Both rows have zero recorded gaps, bus misses, foreign publishers, schema
failures and restarts. Three sense checks agreed 12/12 each in the hour and
4/4 each in the quiet row. These are later than B3; the hour overlaps R5.
The earlier 03:53:58 hour crossed two PID changes and captured zero snapshots;
its ROW failed. It is not evidence of zero publications.

CPU is user+system /proc time sampled about every 10 seconds, weighted by
included elapsed intervals; 100% is one core. The peak is a sampled interval,
not an instantaneous peak. RSS is sampled VmRSS, rounded to 0.1 MiB, not PSS,
cgroup memory or incremental voice cost. Rate is (count−1)/(last−first bus
header timestamp), rounded to two decimals, not count/nominal duration.
Only outgoing `world/state` is counted: not inputs, diagnostics, all bus
traffic or bytes/s. Raw CPU samples and first/last bus timestamps were not
retained, so independent recalculation is unavailable; ends above are nominal.

The saved headers print running-executable SHA `?`; the old collector lacked
permission. Installed-file hashes and the parent's
[ROW account](https://github.com/autonomous-ai/lampOS/pull/9161#issuecomment-7295579887)
provide supporting provenance, not a contemporaneous running-inode pin.
The integration installed world SHA was
`7a5e2b6dfeb77fe6f653023bb7362f847fa98d350e5c70e24b2d7a5fc9bf442b`.
The own-artifact row is attributed there to run 46479830498. These do not
measure this candidate's binaries. The later build manifest describes a
different integration and must not be substituted for the whole B3 build.

Saved aggregate A/B answer counts, not independent semantic scoring:

| Arm | Calls answered | Follow-ups | Room questions | Saved latency samples; p50 / p90 seconds |
|---|---|---|---|---|
| A | 18/20 | 10/10 | 6/6 | 38; 3.353 / 4.548 |
| B2 | 19/20 | 10/10 | 6/6 | 42; 3.005 / 6.620 |
| B3 | 19/20 | 10/10 | 6/6 | 41; 2.913 / 6.230 |

Call-then-pause was 10/10 in each. The evaluator's acoustic latency boundary
has not been re-audited here. B3 was B1 plus world, world context, voice policy
and voice goals; it removed B2's policy gate and skills policy setting.
Workloads also differed (167 / 149 / 163 scored lines). This is descriptive
support only: no world-only speed-cost claim, no blinded room-accuracy result,
and no matched bad-moments/hour result follows from these counts.

Local source hashes, retained without copying personal journal contents:

| File under ~/lamp-tools | SHA-256 |
|---|---|
| core-loop-ab-1201/world-row-0513.out | `4ffc485633b1131384bc0c7c9ebaa7d9669aa9cd1b05535a742d17be60ee89be` |
| core-loop-ab-1201/world-row-own-0622.out | `086e49397b81e6a8907b720ff07c03747442431466a521286cdd842c672ebc99` |
| core-loop-ab-1201/world-row-first-0354.out | `ee9eb805785dbc19ceddc81091a45f46a1a3c5c8994b4560963d6490da5040ed` |
| core-loop-ab-1201/arm-B3-0356.txt | `ea48c8e4a50f6a5bb0010c22a51bbf4ad8a6922746fd74dfab570f7f9af196ab` |
| experience-eval/results/17042-B3-world-context-20261201-0354.json | `042cea436be26099fddd59a47852ef859aa533cb69b626e3d5e57225bfcfcd0c` |
| experience-eval/results/17042-B3-world-context-20261201-0354.journal | `96d75941d159635899b40ca02372bf51d739c10358c820dbe6890d2f72030bf0` |

## Required ROW and put-back

Not executed by this change. An authorized operator must pin the exact tested
commit, archive SHA-256, world/voice running-executable SHA-256, unit/drop-in
hashes, scene list and collector hash before starting. A missing pin is a
missing row, never filled from the old B3 manifest. Keep counts, durations
and closed verdicts; save no recordings, identities or quoted room talk.

1. First's 09:47 arm definition is current product (A) against current
   product plus only `LAMP_WORLD=on` and `LAMP_VOICE_WORLD_CONTEXT=on` (B).
   Freeze all other settings at the current product values: no voice policy,
   no goals and no skills ask. Pin that product baseline and test the same
   binaries, services, model, room positions and tasks in both arms. Inventory
   inherited drop-ins and remove trial overrides that differ from those
   product values. Attention and window admission candidates are excluded.
2. For the owner's blind room-context session, conceal the arm labels from
   the scorer and counterbalance A/B order. Repeat fixed scenes: empty room,
   one consenting person at the desk looking toward and away, two consenting
   people, known/unknown counts when independently established, active and
   completed task, closed privacy and missing/stale world source. Ask the
   same room questions. Record only expected closed state, answer correct /
   incorrect / unsupported / missing and latency, not utterances or names.
   Unknown must not be scored as observed empty; do not infer a room state
   the parent producer cannot observe. No one-person window admission changes.
3. After tonight's run, use the interleaved product-versus-two-switch arms
   First specified at 09:47, with equal exposure (proposed at least one hour
   each), identical scene repetitions and actual exposure duration.
   Count missed directed requests, replies to room talk, incorrect room
   claims and unsolicited interruptions separately, then bad moments/hour.
   Include first use, repeated turns, quiet and two-person room talk, plus a
   world source stop/restart. Its facts must disappear after expiration and
   resume only from usable state. No stale personal claim is acceptable.
4. Measure end-of-person-speech to first audible reply with the same method
   both arms; report cold first turn separately and repeated p50/p90 with
   sample counts. Proposed no-regression bound: no more than 100 ms p50 or
   p90 increase, no extra missed one-person requests, and fewer bad moments
   per hour. Treat sparse or inconsistent trials as inconclusive, not pass.
   Also require the existing world ROW bounds: mean CPU <=5% one core,
   sampled RSS <=64 MiB, outgoing state >=0.95/s, no gap >3 s, no schema,
   publisher or sequence failures. Verify a working bus tool first; abort
   at 10 seconds with no snapshot. Pin the running executable using sudo.
5. End both sessions by restoring the saved pre-session unit/drop-in bytes,
   reloading systemd and restarting the two affected services in a quiet
   moment. For a direct off rollback, override `LAMP_WORLD=off` and
   `LAMP_VOICE_WORLD_CONTEXT=off`; verify effective environments, world
   inactive, and no new world facts in voice. A stale kept state cannot
   reach voice when context is off. Remove only trial-owned overrides;
   restore prior values rather than deleting somebody else's settings.
6. Post aggregate ROW receipts with pins, arm exposure, scene denominators,
   bad moments by category, room accuracy, cold/repeated latency, resources,
   stale-source outcome and put-back verified. Owner's blind verdict and
   the matched isolated result both must support opening reads. Until then
   keep the PR draft; no merge, deployment or default activation.

Receipt shape (fill measurements, never infer a PASS):

```text
ROW world-context-switch-on
commit=... archive_sha256=... world_exe_sha256=... voice_exe_sha256=...
units_sha256=... collector_sha256=... scenes_sha256=...
arm=A|B seconds=... scenes=... room_correct=... unsupported=...
one_person_missed=... room_talk_answered=... other_bad=... bad_per_hour=...
latency_boundary=end_speech_to_first_audio cold_ms=... n=... p50_ms=... p90_ms=...
world_cpu_mean_pct=... rss_max_mib=... world_state_per_s=... longest_gap_ms=...
stale_source=PASS|FAIL|INCOMPLETE put_back=PASS|FAIL
owner_blind=PASS|FAIL|PENDING matched_isolated=PASS|FAIL|PENDING verdict=...
```

Host validation: formatting and strict all-target workspace Clippy passed on
Mac Intel / Rust 1.96.0; 16 world tests, 11 world-context tests, 111 product
install tests and one environment-forwarding census test passed. The initial
forwarding selector matched zero tests; its corrected selector ran one.
[Exact commands and outcomes](host-gates.json) retain both attempts. Documentation
links: 204 documents, 2,330 links, zero broken. Full native workspace tests and
candidate hardware trials were not run. Linux/ARM64 checks follow on the draft.
Historical lamp rows above are not host checks or authorization for this candidate.
