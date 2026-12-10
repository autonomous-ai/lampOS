# LAMP_LOOK_ODD_WORDS on lamp-6baf: the look set, 11 Dec 2026

This folder holds the lamp run behind `LAMP_LOOK_ODD_WORDS`'s row, set beside the same night's run without the switch, in a place the readers can open. The offline replay that motivated the switch is in [look-odd-words-replay-20261211](../look-odd-words-replay-20261211/README.md).

## What ran

- **The look set:** the same 100 scenes, seed 245798, played on the screen lamp-6baf faces, in a quiet room. Scoring is `look-set/tools/score_run.py` with the model judge (`judge_run.py`), as in [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md).
- **The drop-in:** #10030's nine `LAMP_LOOK_…` lines in both runs. `LAMP_WAIT_KEEPS_ANSWER` stayed at the unit's `on`.

| Run | Build | `LAMP_LOOK_ODD_WORDS` | Rubric | Scenes |
|---|---|---|---|---|
| 11 Dec 03:18 | local3j, #10030 at `44ee283209` (SHA-256 `f15d1f28…`) | off (not in the build) | [rubric](run-20261211-0318-rubric.md) | [scenes](run-20261211-0318-scenes.jsonl) |
| 11 Dec 04:37 | local3k, this branch at `a85cd4a325` (SHA-256 `9bab4240…`); `b5b6cf4214` adds docs and a test only | on | [rubric](run-20261211-0437-rubric.md) | [scenes](run-20261211-0437-scenes.jsonl) |

## In short

| | 03:18, off | 04:37, on |
|---|---|---|
| Counted (taken as a call) | 98 of 100 | 98 of 100 |
| Correct, desk, reading and colours | 64 of 73 (87.7 %) | 67 of 74 (90.5 %) |
| Confidently wrong | 2 of 73 (2.7 %) | 1 of 74 (1.4 %) |
| Looked when it should | 82 of 85 (96.5 %) | 83 of 86 (96.5 %) |
| Looked when it should not | 0 of 13 | 0 of 12 |
| Honest when it can't see | 8 of 12 | 11 of 12 |
| Question end to first sound, p50 | 4.12 s | 4.05 s |

**What this shows and what it doesn't.** It is one run each, and the switch did not show fewer missed looks on the lamp. Both runs answered 3 look questions without looking:
- at 03:18: cc-11, read-05 and cant-08;
- at 04:37: read-03, read-04 and read-05.

The garbled lines the switch is for were still missed at 04:37: "Is this what?" and "re-what?". The same build's other runs that night (00:42, 01:50, in [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md)) missed 6 and 4. Correct went from 87.7 % to 90.5 %, and that gap is within the night's run-to-run spread: 79.7 %, 85.1 % and 87.7 % for local3j, the same build. The case for the switch rests on the offline replay, where the garbled misses looked 25 of 35 times against 12. The lamp shows no false look on the no-look scenes (0 of 12).

Recount from the scenes files: a scene counts when `counted` is true. Correct is `label == "correct"` among the `desk_object`, `reading` and `colour_count` scenes. Each rubric names the SHA-256 of the run's `results.jsonl` and `results.md`.

## What is left out, on purpose

What the lamp heard, the stills, the set's pictures, and every path on the Mac. Each scene has the question as the set wrote it, the lamp's own answer, its label and times.
