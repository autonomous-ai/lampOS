# Offline checkpoints for #10454

Use this branch only for reading the paired phase and comparing reports.
The [live card](https://github.com/autonomous-ai/lampOS/pull/10474) has
its own reviewed commit. No scripts in this workflow access the lamp,
activate a profile, release a gate or read judge.jsonl.

Use Node 22, Git with the pinned reader objects, Python 3.12 and the
holder's MIND_SET. Run `node --test *.test.mjs` from this directory.
The holder supplies an immutable chat-only adapter.jsonl, including all
503s, next to collection.json, numeric-stages.json, voice.json and bus/.
Keep the run and output directories private.

1. At the first pause use `node checkpoint.mjs THROUGH_2 NEW_OUTPUT_DIR`
   once the holder has closed the adapter snapshot. Input is the through-2
   directory. Reuse no output path. The command writes requests.json and
   then counts.json under the input directory. Any failure means no release.
2. Give the PM counts.json and the per-play route counts. The integer claude
   counts measured replies on the Claude arm with a matching target request
   and confirmed Claude route. The holder writes decision.json separately
   under the lock, only on explicit PM release at eight or more. The scorer
   never writes that file.
3. Repeat with through-6 and the paired phase directory after the run, each
   with its own closed log and new output folder. For the two product
   controls use `node score.mjs DIRECT_INPUT NEW_OUTPUT_DIR`.
4. Run `node compare.mjs PAIRED_REPORT BEFORE_REPORT AFTER_REPORT` with
   the report.json files. At an early checkpoint omit AFTER_REPORT. All
   differences are per matched position, in milliseconds. Positive means
   the first named arm took longer. Compare only the first ten autonomous
   positions to each control. These are all facts. Do not extrapolate
   their difference to the full set.

The first column of routes.tsv identifies the speaker. Unknown means
insufficient or conflicting evidence. None means no timed answer. Use the
assigned rows for overall performance, verified rows to describe the agent,
and takeover_cases for requests answered by autonomous after Claude failed.
An attempted fallback without a matched reply is not a confirmed takeover.
The flag and both status sequences expose ambiguous joins and mismatches.
Report completion separately from timed playout. Neither replaces the blind
judges' quality score. Keep misses in the denominator. The published
summary must contain no raw lamp answers or heard words.

The [v5 examples](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7672303877)
are tested directly. Per [the adapter source check](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7672318923),
time is Unix seconds at handler entry. Multiply by 1000 only. done_ms is
elapsed time at append and may extend past the next request. Sort by entry
time. A call count indicates a tool round. The number of declared tools alone
does not. The adapter status, selection and reason never substitute for a
voice journal marker.

### Post-run task exclusions under #10454 c7672363929

The advance release applies to verified 8–10 at the first pair. Keep the
reviewed checkpoint pin. For both arms' credited, takeover, reason, no
timed answer and unresolved counts, run this separate command privately.

```sh
node split.mjs PAIRED_INPUT REPORT_JSON [ADMISSIONS_JSON]
```

Use the corresponding report.json for an even number of complete blocks.
The optional final input is a private JSON object with vid from child.json,
complete (boolean) and rows. Project every input_admitted in that invocation
to turn, at_us and origin or admission_basis only. Set complete true only
for verified continuous phase coverage. Never supply raw trace lines.
The turn ledger identifies schedule_reminder and offline_ring as tasks.
Missing origins with no positive task basis stay unknown. Without the
projection, every task flag is unknown and only the inclusive result is usable.

The reader converts monotonic admissions to lamp wall time with the
voice/turn header offset range and millisecond rounding. It uses the
same target start to clip end plus 25 seconds as report.mjs, capped at the
next target and block end. Widen possible and shrink certain intervals
on both edges using uncertainty_ms or half the sampled RTT rounded up
plus two milliseconds. Account for the next target’s own uncertainty
when it can cap the window. The task flag is null on uncertain boundaries,
missing coverage and skipped targets. The comparison drops both sides
of any pair with a task or unknown on either side. Keep marks local and
post aggregates only. This command never changes the gate or credit.

### Corrected timing receipt for #10454 c7673126229

Keep the live gate on its separate reviewed path. For latency use the
holder's closed timed-phase copy only, after checking phase coverage,
unchanged invocation, original collection bytes and the two clock samples
as specified in c7673121575. Supply the pinned MIND_SET. Run the direct
before phase first. Each invocation takes a new private output directory.

```sh
node score.mjs TIMED_PHASE NEW_OUTPUT_DIR --endpoint-join
```

The paired copy needs the closed adapter.jsonl. No requests.json is needed
in this mode. The command emits report.json and routes.tsv in the output
directory. It never publishes counts or a decision. Compare collection_sha256
with the original and keep the report separate from the initial score.

The speech endpoint and provider verdict use the same monotonic clock at
different events. Require one publisher boot, one target play, one verdict
and one stage for the request. Require an answered verdict, first answer
audio, a decision no later than the verdict, and both stamps inside the
target window after clock uncertainty. Retain every original timestamp.
The reader checks the SHA-256 of the temporary reply_time copy and removes
only its redundant 2 ms equality predicate after this independent selection.
The pinned source and native playout, identity, interruption and cue checks
are unchanged. Report first sound separately from the first answer packet.
Unmatched plays receive no answer latency or per-play agent credit.
