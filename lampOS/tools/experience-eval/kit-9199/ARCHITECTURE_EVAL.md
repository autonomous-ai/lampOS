# Architecture evaluation report (#9267)

The report extends #9199's interleaved experiment. It reads retained evidence
offline; it does not play audio, open a microphone, or connect to a lamp.

```sh
python3 -B architecture_report.py --interleaved results/interleaved-SESSION.json \
  --out repairs/architecture-SESSION
python3 -B architecture_report.py --recorded-results results \
  --out repairs/architecture-historical-NEW
```

Output directories must be new. `report.json` contains numeric evidence,
measurement and interval status; `table.txt` is the readable report. Exit zero
means report generation succeeded, not that the architecture passed. Original
recordings, journals, and result files are preserved.

The interleaved runner also appends this report automatically and retains the
per-block evidence needed to reproduce it. Its old five-percentage-point /
200 ms comparator remains explicitly labeled **legacy diagnostic only**; it is
not the architecture acceptance rule.
Its machine-readable point estimates live under `legacy_comparison`.
Top-level `comparison.keep` and `hundredfold` are null when the architecture
gate is not PASS, so older consumers cannot accidentally approve the pilot.

Tonight's explicit R0/R experiment uses the same instrumented integration
binaries in both arms:

```sh
python3 -B interleave.py --pairs 2 --core-loop-pair --diagnostic-blocks
python3 -B interleave.py --pairs 2 --core-loop-pair --diagnostic-blocks \
  --execute --empty-room --mic-device INPUT_INDEX
```

The first command is plan-only. The second is for the authorized operator at
night with the room kept empty; it has not been run during development.
`--core-loop-pair` is mutually exclusive with the separate PR voice experiment.
The old installed-versus-integration mode remains available without this flag.
The exact same integration receipt and four staged hashes must hold throughout.
R0 and R both require running integration voice/policy/skills; R0 requires world
stopped, and R requires the integration world binary. Verified kit `show` switch
evidence supplies the off/on labels; an arm name alone does not. Missing values
or ambiguous defaults refuse the run. Restoration returns to installed programs
and verifies that state without deleting integration binaries or evidence.
Both arms also require explicit `LAMP_SIMPLE_CALL=on`, `LAMP_SECOND_PREPARED=off`
and Policy `gate-by-rule=off`. At `77ca969ffb`, HEARD_CALL_TAKES_NEXT_LINE is read
directly and works **with** SIMPLE_CALL; it is not disabled through
`unless_simple`. Actual switches are recorded, and effective semantics still
belong to the pinned source build.

## Measurements

- Bad moments/hour uses the existing deduplicated categorical burden plus full
  latency penalty seconds. It is a weighted burden, not independent Poisson
  events. Its denominator is recorded A–E phase exposure, never inferred from
  first/last prompts. Incomplete coverage leaves the full rate unknown and
  preserves the known burden lower bound. Separate diagnostics do not fill
  missing coverage in the A–E phase.
- Answered right means a correct direct first-verdict answer / all recorded
  A/B/C/E opportunities. Wrong answers use that same denominator; unknown and
  late unjudged answers stay unresolved. Correctness qualification is separate
  from the label. The current capture emits `first_night_required`; a string
  change is not a qualification procedure.
- Missed calls counts held or not-heard A/B opportunities. A no-hearing claim
  requires complete journal capture; missing continuity does not prove a miss.
  C/E follow-up/question outcomes remain in the per-scene quality guards.
  Later recoveries are not counted as never-answered calls; direct-answer
  quality still distinguishes them.
- False wakes uses the separate complete synthetic no-call diagnostic, its
  own exposure and raw detector-event count. It is not the rate of unprompted
  audible answers and is not a general everyday-room false-wake rate.
- First-answer p50/p90 uses direct A/C/E answers: Mac playback-process end to
  first journal speaker handoff, **a proxy**, not acoustic onset. Quantiles use
  linear interpolation over pooled samples, not averages of block medians.
  Missing, late and excluded outcomes are retained. Old logs have no measured
  clock-error bound; millisecond formatting does not establish accuracy.
- Lamp CPU is whole-machine busy percentage, normalized across all cores.
  The interleave adds `--measure-cpu` to its scene child. Two read-only,
  eight-second-bounded `/proc/stat` probes bracket the playback phase; there
  is no polling or inference on the interaction path. Busy excludes idle and
  I/O wait; guest counters are not double-counted. Results retain both
  snapshots, boot/topology, uptime interval and the extra bracket duration.
  Reboot, topology change, decreasing/zero counters, missing probes or an
  invalid phase bracket leaves CPU unknown. Aggregate CPU is weighted by
  counter deltas. One phase is one CPU observation, not two independent probes.
  No CPU acceptance threshold has been specified.

No words, transcripts, voice names, PCM or arbitrary journal reasons are copied
into the architecture report. Synthetic scene/index keys support pairing.

## Timing and acceptance rules

The First builder clarified the rule at 15:51 on 1 December:

1. The small latency gate is on same-lamp monotonic segments: final transcript
   to outgoing chat request, and Policy ask to grant. For **each** segment the
   upper 95% bound of new-minus-baseline p50 must be <=10 ms and p90 <=20 ms.
   Differences of arm quantiles are not quantiles of per-turn differences.
2. End-to-end first-answer proxy is a guardrail, failing only for a regression
   beyond sampling and clock uncertainty. The local 10/20 ms limits do not
   apply to this network-dependent proxy.
3. Single-person quality permits zero loss, by scene, in correct direct
   answers, wrong answers and missed answers. Improvement in one scene cannot
   offset another's loss. Bad-moment burden must strictly improve.

Missing measurements never pass. The new turn-clock/grant-clock producer
contract is being added to the integration build; older journals have neither
validated boundaries nor a reliable join. Chat byte-count diagnostics and
Policy decision logs are not substituted. Instrumentation must be present on
both arms, and build/switch evidence must establish which arm is on or off.

### Monotonic v1 parser

`turn_clock.py` implements First's final 16:23 contract. Voice records include
UUID boot, PID, request/turn, attempt starting at 1, loop state, ask ID, final,
ask, grant, request and first-write CLOCK_MONOTONIC nanoseconds and one of five
closed outcomes. Policy records include the same boot and ask ID, its PID,
optional turn, receive/send ns, grant/hold and rule/jev/fallback. The payload's
boot/PID must match journal metadata. Overflow, negative/out-of-order intervals,
wrong versions and malformed records become fixed invalid markers, not content.

Exact duplicates deduplicate; conflicting records remain unresolved. Policy
joins use boot and ask, with turn consistency and collision checks across voice
processes/requests. An ask reused ambiguously after a process restart never
joins by proximity. Each request owned by a synthetic utterance remains a
distinct turn; retries retain their attempt ordinal. Cross-arm matching uses
pair, scene/index/role, within-utterance turn ordinal and attempt, never device
request IDs. Unmatched attempts are disclosed rather than dropped silently.

`request_ns` is handoff to the HTTP client's send. `first_write_ns` is the first
answer audio block handed to the speaker, **not** an outgoing network write.
Only request minus final and grant minus ask are local gate segments. Network
and speech work between request and first audio are not included in these gates.

In loop off, `ask=na ask_ns=na grant_ns=na` explicitly establishes an absent
Policy path. Its per-arm Policy duration is **N/A**, not a measured zero. The
added Policy cost is the on-arm wait relative to that absent path; JSON keeps
the off value null and identifies the structural comparison. `none` is missing
applicable activity, never a substitute for `na`. Any validated grant-clock in
R0, or voice loop state contradicting the verified arm, fails the session and
restores installed programs. Held/ended turns without an HTTP request are
not applicable to that segment; failed/cancelled missing boundaries remain
unresolved. Count-only records from older uninstrumented builds do not qualify.

## What two pairs can establish

Tonight is two block pairs in one night, with fixed baseline/new order. The
report shows pooled estimates and both matched pair contrasts. It does not
pretend that the individual turns, CPU ticks or penalty seconds are independent
experimental replications. Arm order is confounded with within-pair order.

For this design, population **95% intervals are unavailable**, with explicit
`insufficient_independent_clusters` status. A two-point bootstrap, per-turn
Wilson interval, or Poisson interval on burden would create unjustified
precision. The verdict is **INCONCLUSIVE**, not PASS through missing evidence.
Known benchmark regressions remain visible separately.

Missingness ranges `[known/N, (known+unresolved)/N]` are identification bounds,
not 95% confidence intervals. Unknown coverage obligations are not counts of
additional bad events and cannot supply a finite burden upper bound.

Population acceptance needs a prospectively specified replicated design,
counterbalanced/randomized order and enough independent sessions/nights for
validated cluster inference. Resampling must preserve matched turns inside
their entire independent clusters. A hardcoded minimum count alone would not
guarantee confidence-interval coverage. The pilot does not implement or claim
that future design.

Historical runs are a separate descriptive table. They cannot be paired by
row order, renamed controls, or used to manufacture missing correctness, CPU,
exposure or timing instrumentation. Today's dbda activity is not an off-arm
control merely because a filename says baseline.

## Local verification

```sh
python3 -B -m unittest -v test_architecture_report test_cpu_metrics \
  test_cpu_recording test_turn_clock test_core_loop_pair \
  test_core_loop_interleave test_interleave test_recording
```

Tests use synthetic counts, mocked device calls and local result fixtures.
No live lamp, playback or microphone was used to develop or validate the report.

Uncertain request ownership prevents pairing every local timing row of the affected
utterance across arms; observed within-arm durations remain descriptive. Unknown
ownership obligations are counted separately. Missing earlier/interior retry
attempts also count as unknown coverage, using bounded arithmetic rather than
expanding an attempt range. Paired reports expose unresolved coverage obligations
separately from unmatched observed rows, including gaps present in both arms.
