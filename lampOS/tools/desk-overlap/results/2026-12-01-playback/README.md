# Playback admission results, 1 December

The common setting that passed the independent lamp-only check is `history-0.950-post45`. During guarded linear playback it requires a 0.95 name score plus eight above-threshold 10 ms final-AEC blocks (−45 dBFS RMS) in the preceding 800 ms. Other sound uses the uninterrupted final-AEC wake detector at 0.90. It recorded zero events on each head across the third set's 120 minutes, including 100.25 minutes of linear routing.

The selection records distinguish the two comparisons fixed before the third set was scored.

- `revision/strict-family-selection.json` picked `history-0.950-post45` from the two stricter combinations.
- `revision/selected.json` picked `post-or-linear-0.950-post45` when the corroborated current-path vote was added. It retained more current-path hits, but produced one installed self-wake on the third set. The `preselected` flag in the combined validation TSVs refers to this second comparison.

`initial/` contains the first threshold and reference-margin sweeps. `revision/` reports the frozen calls and controls for the continuous-detector variants. `diagnostic/` and `replication/` are the two previously examined playback sets. `independent/` is the third set, with disjoint text/voice pairs, new mixes and direct model replay on every file. Each negative set is 120 minutes. Per-scene inputs, event sound times, and the counts used to compute the summaries are included.
