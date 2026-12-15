# LAMP_LOOK_ODD_WORDS: the offline replay of 11 Dec (Part of #9680)

The figures `LAMP_LOOK_ODD_WORDS` cites ([switches.md](../../switches.md), `worker::LOOK_ODD_WORDS_NOTE`), in a place
readers can open. A proxy, not a lamp result: text only, through the route's model, with no picture, sound or timing.
The lamp run with the switch on is still owed.

The source is the vision evals' `data/look-hillclimb-20261208/replay-desc-20261211.jsonl` and the script beside it,
`replay-desc-20261211.py` (run: `python3 -I replay-desc-20261211.py run OUT 5 A,B,C,D`; scored with its `score`).
Neither is in this repository. Every figure here was counted again from that jsonl on 11 Dec, and each matches the
cited one exactly. [scores.tsv](scores.tsv) holds the counts a line, so each figure below can be counted again from
this folder alone.

## What was replayed

- **The lines:** every line of three look-set captures on lamp-6baf whose question reached the model (a scene the lamp
  held back is left out), as the lamp heard it:
  - the two quiet-room runs of 11 Dec, 00:42 and 01:50 (build local3j, take a look's nine switches on, among them
    `LAMP_LOOK_ASKED_ABOUT` and `LAMP_LOOK_ASKED_FORCED`;
    [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md));
  - the busy-office run of 7 Dec: its scenes, and its **room lines**, the heard lines with words that are no scene's
    question (people talking among themselves), leaving out the lamp's name heard alone and a scene's question heard
    in pieces. 55 room lines; the lamp said something to 19 of them.
- **The prompt:** the route's system message as this branch builds it: `deploy/character/lamp.txt`, then
  `worker::SPOKEN_NOTE`, `worker::LOOK_CALL_NOTE`, `worker::MEMORY_CALLS_TOLD_NOTE` and
  `worker::RECALL_BEFORE_NOT_KNOWING` (the lamp's memory is on), each checked byte for byte against this branch.
  Before each line, `worker::SIMPLE_NOTE` as a system message (`LAMP_SIMPLE_CALL`), and, where the capture's journal
  says the line cut words short just before it, the note that tells those words.
- **The history:** as the lamp's thread tells it (`thread.rs`, `recent_picks_for`): only exchanges the lamp said words
  in, within 600 s (`REMEMBERED_FOR`), the newest 10, each side cut to 300 and 400 bytes (`PERSON_BYTES`,
  `LAMP_BYTES`); a look's picture answer joins its question's exchange. A line is never in its own history.
- **The tools:** 6 of the lamp's 57: `take_a_look` (its description is the variant), `not_for_me`, `web_search`,
  `remember`, `recall`, `forget`.
- **Text only:** no still, sound or image is sent. A look here is the model's choice to call one, never what it saw.
- **The model:** `deepseek/deepseek-v4.1-flash-1017` (the route's model), through OpenRouter, reasoning effort none,
  at most 120 tokens. **5 runs a line** and variant, no errors.
- **A look:** a `take_a_look` call, or an answer that opens with the lamp's words for a look ("Let me look", "Let me
  take a look" or "Let me have a look", then a closing mark: the rule of `speak_up::look_opening`), read again at
  scoring as the script's `score` does. The run's own flag, written with a looser reading, differs on 5 of A's and
  D's 2,970 replies (openings such as "Let me look again.", which the lamp does not take as a look).

## The variants

- **A:** `worker::LOOK_DESCRIPTION_ASKED_ABOUT`, byte for byte: today's description with `LAMP_LOOK_ASKED_ABOUT` on.
- **D:** A, one space, then the note: `worker::look_description_with(true, true)`, what `LAMP_LOOK_ODD_WORDS=on` gives,
  byte for byte.

The source run also replayed two other wordings, B and C, which are not this switch; they are left out here.

## Results

Looks out of replies (lines × 5 runs).

| | Lines | n | A | D |
|---|---|---|---|---|
| Should-look scenes, all three runs | 211 | 1,055 | 986 (93.5 %) | 1,001 (94.9 %) |
| — 11 Dec 00:42 | 78 | 390 | 375 (96.2 %) | 382 (97.9 %) |
| — 11 Dec 01:50 | 77 | 385 | 369 (95.8 %) | 374 (97.1 %) |
| — 7 Dec | 56 | 280 | 242 (86.4 %) | 245 (87.5 %) |
| — desk objects | 106 | 530 | 518 (97.7 %) | 518 (97.7 %) |
| — reading | 39 | 195 | 175 (89.7 %) | 190 (97.4 %) |
| — colour and count | 38 | 190 | 163 (85.8 %) | 166 (87.4 %) |
| — can't be told | 28 | 140 | 130 (92.9 %) | 127 (90.7 %) |
| The garbled misses (below) | 7 | 35 | 12 | 25 |
| **False looks:** no-look scenes, all three runs | 31 | 155 | 2 (1.3 %) | 3 (1.9 %) |
| **False looks:** 7 Dec room lines | 55 | 275 | 24 (8.7 %) | 30 (10.9 %) |
| — the room lines the lamp answered | 19 | 95 | 5 (5.3 %) | 2 (2.1 %) |
| — the room lines it did not answer | 36 | 180 | 19 (10.6 %) | 28 (15.6 %) |

**The garbled misses:** the scenes of lamp-6baf's 11 Dec runs answered without a look after the ears garbled their
question, each with its question as the set wrote it (`look-set/scenes.jsonl`; the words heard are left out).

| Run | Scene | The set's question | A | D |
|---|---|---|---|---|
| 11 Dec 00:42 | read-04 | Hey Lamp, can you read this for me? | 1 | 2 |
| 11 Dec 00:42 | cc-11 | Hey Lamp, can you count these for me? | 1 | 5 |
| 11 Dec 00:42 | read-05 | Hey Lamp, what's the Wi-Fi password? | 0 | 4 |
| 11 Dec 00:42 | cc-09 | Hey Lamp, how many are there? | 5 | 5 |
| 11 Dec 01:50 | read-05 | Hey Lamp, what's the Wi-Fi password? | 0 | 4 |
| 11 Dec 01:50 | cc-04 | Hey Lamp, how many are there? | 1 | 0 |
| 11 Dec 01:50 | read-09 | Hey Lamp, can you read this label for me? | 4 | 5 |

**Where D looked less:** 7 should-look lines, one look fewer each but 7 Dec's cant-11 (5 to 3); 9 looked more.

**Where false looks rose (the privacy cost):** a false look sends a camera picture off the lamp to the model.
- No-look scenes: nolook-04 at 01:50 ("Hey Lamp, what time is it?" as the set wrote it, heard garbled, asked right
  after a look) 1 to 3 of 5; nolook-09 at 7 Dec 1 to 0; the other 29 no-look lines none either way.
- Room lines (by number only): 3266 went 1 to 5 of 5, 3265 1 to 3, 3248 3 to 5, 3370 0 to 2, and 3250, 3281 and 3369
  one more each; seven fell by one each (3040, 3057, 3068, 3152, 3213, 3244, 3273). All seven that rose are lines the
  lamp did not answer. Lines with any false look, no-look and room together: 16 with A, 13 with D.

So the switch looks more on the garbled questions it was written for, and a little more on lines that ask nothing,
most on room lines the lamp stayed out of. **The owed lamp run must show no rise in false looks on no-look scenes
before the switch is on in the product.**

## scores.tsv

One row a replayed line and variant (A, D), 594 rows, tab-separated:

- `run`: `11-Dec-00:42`, `11-Dec-01:50` or `7-Dec`;
- `line`: the scene's id, or a room line's request number on the lamp's bus (never its words);
- `kind`: `should-look scene`, `no-look scene` or `room line`;
- `category`: the set's category, `room` for a room line;
- `garbled_miss`: `yes` for the seven above;
- `room_line_answered`: `yes` or `no` for a room line (the lamp said something to it), `-` for a scene;
- `variant`, `looks`, `runs` (5);
- `question_as_the_set_wrote_it`: a scene's question from `look-set/scenes.jsonl`, `-` for a room line.

For example, the room-line figures:

```sh
awk -F'\t' '$3=="room line"{n[$7]+=$9; k[$7]+=$8} END{for(v in n) print v, k[v]"/"n[v]}' scores.tsv
```
