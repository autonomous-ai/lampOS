# LAMP_LOOK_SAYS_AT_ONCE on lamp-6baf: the look set, 11 Dec 2026, 06:11

This folder holds the lamp run behind `LAMP_LOOK_SAYS_AT_ONCE`'s row, in a place the readers can open. That run had `LAMP_LOOK_ODD_WORDS` on as well. The same night's runs without either switch are in [look-odd-words-lamp-20261211](../look-odd-words-lamp-20261211/README.md) (03:18) and [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md) (00:42, 01:50).

## What ran

- **The look set:** the same 100 scenes, seed 245798, on the screen lamp-6baf faces, in a quiet room, 06:11 to 07:12 GMT+7. A sound check at the lamp passed first. It was scored by `look-set/tools/score_run.py` with the model judge. Held-back scenes were not replayed; 99 of 100 were counted.
- **The drop-in:** #10030's nine `LAMP_LOOK_…` lines, plus `LAMP_LOOK_ODD_WORDS=on` and `LAMP_LOOK_SAYS_AT_ONCE=on`. `LAMP_WAIT_KEEPS_ANSWER` stayed at the unit's `on`.
- **The build:** local3m, an aarch64 release build of this branch at `9a725d26a2`, before its rebase onto #10150 (SHA-256 `985af2af5a0aa8eae5d148fa32bfa743a88627724541523a58e3fd1639592f47`).

## What the head has that the run's build did not

After this build, three more independent reviews were made and their findings fixed. The fixes are in the failure paths, plus one change on the common path:
- A refusal after the phrase always says a line.
- A look taken back sends no still.
- A still older than 10 s at the call is asked again.
- The phrase is skipped while a usage limit is known.
- **On the common path,** the coordinator now learns that a look was said at once from the route's own `LookAtOnce` output, in any language. Before, it read the English words.

A run of the final head (`34b3db6e2b`'s build, local3n) was set for 07:20 but never played. By then the office was awake: the guard's probe was not taken as a call three times. After that the owner stopped all played runs from this desk.

## In short

| | 06:11, both on | Bar |
|---|---|---|
| Counted (taken as a call) | 99 of 100 | |
| Correct, desk, reading and colours | 63 of 74 (85.1 %) | ≥ 85 % |
| Confidently wrong | 3 of 74 (4.1 %) | ≤ 5 % |
| Looked when it should | 84 of 86 (97.7 %) | ≥ 95 % |
| Looked when it should not | 0 of 13 | |
| Question end to first sound, p50 / p95 | **2.14 s** / 5.14 s (n=97) | p50 ≤ 3 s |
| "Let me look." as the first sound, p50 | 2.09 s (n=85) | |
| Question end to the real answer, p50 | 6.76 s (n=97) | |
| Honest when it can't see | 7 of 12 | |
| An answer that is only "Let me look." | 0 | 0 |

Without the switch, the night's runs on #10030's build had first sound p50 4.12 to 4.26 s and real answer p50 8.16 to 8.51 s.

**What this shows and what it doesn't.** It is one run. Correct passed its bar by 0.1 point; the night's runs without the switch scored 79.7 % to 90.5 %. Honest when it can't see was the night's lowest, 7 of 12; the others were 8 to 12 of 12. Two answers repeat the phrase ("Let me look. Oh! Let me look."), against 3 and 4 in the night's runs without the switch, so that habit is not new.

Recount from the scenes file: a scene counts when `counted` is true. Correct is `label == "correct"` among the `desk_object`, `reading` and `colour_count` scenes. The rubric names the SHA-256 of the run's `results.jsonl` and `results.md`.

## What is left out, on purpose

What the lamp heard, the stills, the set's pictures, and every path on the Mac.
