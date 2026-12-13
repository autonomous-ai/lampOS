# Offline overnight segments for #10454

Use a separate checkout from the live card. Never replace the live files.
Use the same MIND_SET and Git reader objects as the paired reader. For each
closed segment-N, after the holder adds the corrected numeric-stages.json,
run `node night-score.mjs SEGMENT NEW_DIRECTORY --timing-only`. Keep both
directories private. This reads no judge replies or agent session. It keeps
the native answer and sound times and refuses credit to an agent without
route evidence. The direct control uses the unchanged-product assignment.

Omit the last flag only after confirming that the new adapter preserves the
paired receipt contract, including the meaning of time, first_ms, calls and
resume. An unrecognized contract needs a separate read. The segment needs
its own adapter.jsonl snapshot. Posts are restricted to the current blocks.
An accepted route and request match are required for verified agent rows.
Unmatched, missing and ambiguous rows stay in the assigned denominator.

Use report.json rows by position within one invocation. A repeated sealed
clip ID is not a unique turn. Check the root completion and closed block
count before combining segments. Report the restart epochs separately.
Compare only observed positions and use the silence event's quiet flag.
wake_to_speaking_ms measures a state transition observed on the Mac. Use
answer_ms for the first audible answer relative to the last voiced sample.
cut_attempt records the injection attempt. It does not establish that the
agent stopped, resumed or remembered. Those require separate evidence.

For v7.2 (#10454 c7675955341), the synthetic success and warming refusal
match the existing receipt contract. Entry time is Unix seconds. The first
piece delay includes call-only output and cannot establish audible speech.
The reviewed offline reader may omit `--timing-only` for this contract.
Inspect `snapshot_session_lost_ms` before attributing memory across restarts.
It contains startup losses in the entire snapshot, including before block
one. Deduplicate overlapping snapshots by timestamp. A loss breaks session
continuity. An empty array alone does not prove recall. Null means the
adapter log was not read. A startup loss never counts as a chat request.

## Closed segment counts

From the separate offline reader checkout, give the long card directory,
the holder's wake-by-position JSONL and a contiguous prefix of report
files in segment order. Add --final only after a successful root close.
Use the same invocation throughout. No agent session or judge data is read.

```
node night-tables.mjs LONG WAKE_JSONL REPORT_1 REPORT_2
node night-tables.mjs LONG WAKE_JSONL REPORT_1 REPORT_2 REPORT_3 --final
```

Each slash-separated row gives target plays, matched target hearings,
completed replies, skips, observed first sounds, median and nearest-rank
p90 in ms, verified Claude answers and attempted cuts. A matched hearing
uses the player's final transcript overlap. It alone cannot establish
admission to a brain. Completion uses the matching finished reply. First
sound from the last voiced sample can include a cue. A cut attempt alone
cannot prove an interruption. The 499 count covers adapter interruptions
in closed block windows, including context and name calls. Timing-only
segments lack adapter evidence, so 499 and loss counts are partial when
their timing-only segment count is positive.

E1 and E2 split the restart. Tell and ask masks in index order give C for
complete, T for taken without completion, M for no match, S for skip and
a dash for absent. They cannot grade recall. A restart event cannot prove
session identity. Report the holder's independent evidence for each.
The wake rows separate sealed questions from the additional prompts.
The silent subset uses the player's onset timeout. Cut-ins share a prior
wake and are excluded. Historical misses are plays minus completed replies.
The earlier 150 plays had a different question mix, so these rates alone
cannot isolate the effect of changing the wait.
