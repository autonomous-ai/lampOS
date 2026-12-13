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
