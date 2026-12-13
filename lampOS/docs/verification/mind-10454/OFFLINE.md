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
