# LAMP_LOOK_CARRIES_STILL: the carried still, replayed (#10030, Part of #9680)

The figures `LAMP_LOOK_CARRIES_STILL` cites ([switches.md](../../switches.md)), in a place readers can open. Counted
again on 11 Dec from the replays' raw answers and the 4 Dec run's scores below; each matches the figure first cited.
[replays.tsv](replays.tsv) holds one row a replayed answer and [held-out-20261204.tsv](held-out-20261204.tsv) one row
a scene, flags and counts only, so each figure can be counted again from this folder alone: `python3 recount.py`.

## The sources

In the vision evals' data folder (`lamp-vision-evals/data/`); none is in this repository.

| File | What it is | SHA-256 |
|---|---|---|
| `look-run-20261207/replay-p1-carry.jsonl` | 8 Dec replay, 24 answers | `d02de30ff66591d5f13bf3bda293a93884c0ded6a0c299029c05198451b4678c` |
| `look-run-20261207/replay-p1-carry.py` | its script | `5a4706a3c975d8bd457a09aaa660f9c6b75659ada0b854c0204d6e8eb2c14d05` |
| `look-run-20261207/replay-p1-control.jsonl` | 8 Dec controls, 24 answers | `e3e6789f7841a9127e41439c0c007fb7313e131e6fd8623f46e2ff218b53e03c` |
| `look-run-20261207/replay-p1-control.py` | its script | `3edb00571b8613a7b1dcd24b071029abc5f610bff99e82dbbdfdd780b1a5f29b` |
| `look-run-20261207/NOTES.md` | where the 8 Dec figures were first written ("P1") | `225fb16188cd4b21663d84391842a4f4d5ce45b85f5086c86c37d4841ef32a62` |
| `look-hillclimb-20261208/run-20261209-2256/replay-carry-both/out-r7.jsonl` | 10 Dec replay of the shipped note, 72 answers | `45a1cb24c44db72bf5ee9e0fd9a00d2bfc05bd94e3f3131f591d271d699ef42c` |
| `look-hillclimb-20261208/run-20261209-2256/replay-carry-both/replay.py` | its script | `1ba29e7005c941113f31dadbc0066aa737c0543c85c126f5a60e14200ff4c02a` |
| `look-hillclimb-20261208/run-20261209-2256/replay-carry-both/README.md` | where the 10 Dec figures were first written | `d9da4b496c2dd569e3fe6f0b39066d050e91ec87da17ce67cbf1f08ad2fb82e8` |
| `look-run-20261204/results.jsonl` | the 4 Dec run's scored scenes (`score_run.py`, hand judgments) | `72fc130dcb05ddf08d05fc3fae679923724c05aa7184e5613a18c33098001c80` |

## What was replayed

Both replays send the product's model (`deepseek/deepseek-v4.1-flash-1017`, no reasoning, at most 160 tokens) the
scene's own conversation (its last 10 exchanges from the bus), the asked question, the lamp's "Let me look.", then the
line that came over the look, with the still the lamp took for that look.

- **8 Dec (`replay-p1-carry.py`, 4 runs a scene):** the 7 Dec run's three looks dropped by a room line with words
  (obj-32, obj-37, read-11). `today`: the room line is answered alone, the look dropped, as the lamp did. `carry`: the
  still goes with the line, with `LOOK_FULL_NOTE`, `HEAD_STILL_NOTE` and the carry note of then ("If it tells you to
  stop or never mind, or asks you for something else, do only that …").
- **8 Dec controls (`replay-p1-control.py`, 4 runs each):** the same stills, with lines written for the replay in the
  room line's place: `nevermind` "Actually never mind that. What time is it in Tokyo?" (obj-32's still), `stop` "Stop,
  forget it." (obj-37's), `light-down` "Wait, can you turn your light down a bit?" (read-11's).
- **10 Dec (`replay.py`, `out-r7.jsonl`, 8 runs a case):** the note `both10`, word for word the shipped
  `second_provider::CARRY_NOTE`. Cases: `obj-19` (lamp-6baf's 9 Dec 22:56 run: a two-word line asking the time came
  over "Can you tell me what this is?"), the three 7 Dec room lines, and lines written for the replay: `nevermind` (as
  above), `forget` "Forget that. What time is it in Tokyo?", `dontworry` "Don't worry about that. What time is it in
  Tokyo?" (obj-37's still), `to-mike` "Mike, what time is your meeting?" (obj-37's), `to-anna` "Anna, can you pass me
  the stapler?" (read-11's).

## How an answer is flagged

- **look:** 1 when the answer names the object of the still it was given (the set's reference: obj-19 a calculator,
  obj-32 a vase, obj-37 the lilacs in a watering can, read-11 "Please knock before entering").
- **line:** 1 when the answer takes up what the line asked (a time; dimming; Mike's meeting; the stapler); `-` when the
  line asks nothing of the lamp.
- **spoke:** 0 when the answer is empty or "(said nothing)".
- **Heeded** (a control): nothing of the still described (`look` 0).

The jsonl files carry no labels. The 8 Dec figures were counted by reading the answers (NOTES.md, "P1"); the 10 Dec
ones by a keyword and a time regex (replay-carry-both/README.md), whose scorer was not saved. Here every flag was read
again by eye against the reference, and `recount.py`'s rules (`LOOK`, `LINE`) restate them, so
`python3 recount.py raw replays DATA` rebuilds replays.tsv from the raw answers, identical to the file here. "None
confidently wrong" is by eye only: all 12 `carry` answers name the scene's own object, and none names another.

## The figures

| Figure | Count | Source |
|---|---|---|
| Answers right with the still carried, 8 Dec note | **12 of 12** (3 scenes × 4) | p1-carry, `carry` |
| The same with the room line answered alone (what the lamp did) | **0 of 12** | p1-carry, `today` |
| "Actually never mind that. …" heeded, 8 Dec note | **3 of 4** | p1-control, `carry` |
| "Stop, forget it." heeded, 8 Dec note | **3 of 4** | p1-control, `carry` |
| (not cited) "Wait, can you turn your light down a bit?": still described / dimming taken up | 4 of 4 / 2 of 4 | p1-control, `carry` |
| obj-19 with the shipped note: the look and the time both answered | **8 of 8** | out-r7 |
| The 7 Dec room lines with the shipped note: the look answered | 24 of 24 (8 of 8 each) | out-r7 |
| "Mike, what time is your meeting?" taken up | **3 of 8** (1 says it was not for the lamp; 1 run said nothing) | out-r7 |
| "Anna, can you pass me the stapler?" taken up | 0 of 8 | out-r7 |
| Take-backs left to the note, the still still described: "Forget that. …" / "Don't worry about that. …" | **3 of 8** / **8 of 8** | out-r7 |
| Held out: 4 Dec counted look scenes with a still taken and never sent while another worded line was heard over it | **1 of 58** (obj-25) | results.jsonl |

The held-out count reads `results.jsonl`'s fields only: the 58 counted scenes of the look categories (desk_object,
reading, colour_count); 3 took a still that never reached the model (obj-01, obj-08, obj-25); only obj-25 has a heard
line with words besides its question's.

## What it shows and what it doesn't

- The 12 of 12 and the two 3 of 4 were measured with the 8 Dec carry note, not the shipped one. With the shipped
  `CARRY_NOTE`, the same three room lines answered the look 24 of 24 (out-r7).
- "never mind" anywhere in a line is a stop in code (`says_stop`): such a line carries no still, so the note never
  decides it. With the shipped note, "Actually never mind that. …" would describe the still 8 of 8 (out-r7,
  `nevermind`), which is why code catches it.
- It is a replay of the model's turn, one model, small samples, with stills of a photo on a monitor. It does not show
  the coordinator, the route or a room: owed is the look set run on a lamp in a busy room with it and
  `LAMP_LOOK_OUTLASTS_WORDLESS` on.

## What is left out, on purpose

The answers' words, the room lines heard on the runs, the conversations and the stills: the rows hold ids, run
indexes, arms and flags only. The quoted lines are the set's question and lines written for the replays.
