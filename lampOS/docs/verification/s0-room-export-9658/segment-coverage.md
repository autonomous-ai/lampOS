# Acoustic coverage in a retained s0 or c recording

Select `c` to read `plays-c.tsv`, the c bus and the c room microphone. Its playlist can include plays after 80. The existing two-argument command selects `s0`. Each result describes one segment. Use its actual build and switch receipt when reporting a percentile.

```sh
python3.12 -I room_marks.py SCORER_DIR KIT_DIR c --summary
```

Use the pinned `5657c4f81` scorer directory and the same local word decoder as for the s0 run. The summary contains counts, timing numbers and reason labels. Without `--summary` the output contains the per-verdict ledger. Both use the per-topic publisher checks and the previously reviewed full-window, continuous-prefix and complete-answer-prefix methods. An unavailable mic1 stays unresolved.

- `played` and `unplayed` count playlist entries for the selected segment. `eligible_questions` counts played question-cohort entries after the pinned scorer excludes greeting-only and stop/cancel prompts.
- `answered_verdicts` counts all answered verdicts, including any outside a played window. Each native turn publisher and sequence must identify one event across the whole segment. A duplicate stops the export before it emits a ledger or summary. `eligible_questions_answered` counts distinct eligible plays with at least one answered verdict. `eligible_verdict_reasons` counts verdicts on these plays. Multiple verdicts on a single play can make this sum larger than the number of answered plays.
- `word_verified` contains the elapsed milliseconds between two room sound marks. `complete_question` additionally requires receipt of the full question. `complete_direct` also requires the predeclared direct opening in both the room decode and the emitted text. Whether the complete answer was correct needs separate evidence.
- Each tier reports its own denominator, nearest-rank p50 and p90, count within 1,500 ms and count per acoustic basis. An empty tier has null percentiles.

For the independent segment control, pass an unchanged copy of the reviewed `53967c1f6a` room exporter. The test builds two native fixture directories, uses distinct play numbers and compares all marks with the original exporter.

```sh
python3.12 -IB verify_segments.py SCORER_DIR ORIGINAL_ROOM_MARKS.py
```
